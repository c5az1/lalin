// Windows: jalankan sebagai aplikasi jendela, tanpa membuka terminal
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lalin_slint::*;
use slint::{ComponentHandle, LogicalSize, PhysicalPosition, Timer, TimerMode};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

struct State {
    settings: Settings,
    store: UsageStore,
    hist: VecDeque<(f64, f64)>,
    sniffer: Option<Sniffer>,
    down: Arc<AtomicU64>,
    up: Arc<AtomicU64>,
    error: Arc<Mutex<Option<String>>>,
    tick: u64,
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn refresh(ui: &MainWindow, st: &State) {
    let (day, month) = st.store.totals(&today());
    let f = |t: (u64, u64)| (t.0 as f64, t.1 as f64);
    let capture_error = st.error.lock().unwrap().clone();
    let (notice, notice_error) = if let Some(e) = capture_error {
        (format!("gagal: {e}"), true)
    } else if !st.store.writable() {
        (format!("gagal membaca {}", st.store.name()), true)
    } else if st.sniffer.is_none() {
        ("belum ada filter".to_string(), false)
    } else {
        (format!("data: {}", st.store.name()), false)
    };
    apply(ui, &View { hist: st.hist.clone(), day: f(day), month: f(month), notice, notice_error });
}

fn window_size(ui: &MainWindow) -> (f32, f32) {
    let win = ui.window();
    let (sf, sz) = (win.scale_factor(), win.size());
    (sz.width as f32 / sf, sz.height as f32 / sf)
}

fn main() -> Result<(), slint::PlatformError> {
    let settings = Settings::load();
    let history = settings.history.clone().unwrap_or_else(default_history_path);
    let st = Rc::new(RefCell::new(State {
        store: UsageStore::open(history),
        settings: settings.clone(),
        hist: VecDeque::new(),
        sniffer: None,
        down: Arc::new(AtomicU64::new(0)),
        up: Arc::new(AtomicU64::new(0)),
        error: Arc::new(Mutex::new(None)),
        tick: 0,
    }));

    let ui = MainWindow::new()?;
    ui.window().set_size(LogicalSize::new(settings.width, settings.height));
    ui.set_font_scale(settings.font_scale);
    ui.set_help_text(HELP.into());
    ui.set_filter_text(settings.filter.clone().into());
    ui.set_dialog_open(true); // filter ditanyakan saat program dibuka
    ui.set_first_run(true);
    refresh(&ui, &st.borrow());

    // geser jendela
    let w = ui.as_weak();
    ui.on_drag(move |dx, dy| {
        if let Some(ui) = w.upgrade() {
            let win = ui.window();
            let (s, p) = (win.scale_factor(), win.position());
            win.set_position(PhysicalPosition::new(p.x + (dx * s) as i32, p.y + (dy * s) as i32));
        }
    });

    // ubah ukuran dengan menarik pojok kanan bawah
    let w = ui.as_weak();
    ui.on_resize_by(move |dx, dy| {
        if let Some(ui) = w.upgrade() {
            let (cw, ch) = window_size(&ui);
            ui.window().set_size(LogicalSize::new((cw + dx).max(300.0), (ch + dy).max(230.0)));
        }
    });

    // Ctrl + scroll: ukuran huruf
    let (w, s2) = (ui.as_weak(), st.clone());
    ui.on_zoom(move |dir| {
        if let Some(ui) = w.upgrade() {
            let mut s = s2.borrow_mut();
            let next = ((s.settings.font_scale + dir as f32 * 0.1) * 10.0).round() / 10.0;
            s.settings.font_scale = next.clamp(0.6, 2.4);
            ui.set_font_scale(s.settings.font_scale);
            s.settings.save();
        }
    });

    // terapkan filter (dari kotak filter)
    let (w, s2) = (ui.as_weak(), st.clone());
    ui.on_apply_filter(move |text| {
        let Some(ui) = w.upgrade() else { return };
        let shown = match text.trim() {
            "" => DEFAULT_FILTER.to_string(),
            other => other.to_string(),
        };
        let bpf = if shown.eq_ignore_ascii_case("semua") { String::new() } else { expand(&shown) };
        match check_filter(&bpf) {
            Ok(()) => {
                let mut s = s2.borrow_mut();
                s.sniffer = None; // hentikan penangkap lama
                *s.error.lock().unwrap() = None;
                s.down.store(0, Ordering::Relaxed);
                s.up.store(0, Ordering::Relaxed);
                s.sniffer = Some(Sniffer::start(s.settings.adapter, bpf, s.down.clone(), s.up.clone(), s.error.clone()));
                s.settings.filter = shown.clone();
                s.settings.save();
                ui.set_filter_text(shown.into());
                ui.set_filter_error("".into());
                ui.set_dialog_open(false);
                ui.set_first_run(false);
                refresh(&ui, &s);
            }
            Err(e) => ui.set_filter_error(e.into()),
        }
    });

    // pilih data riwayat
    let (w, s2) = (ui.as_weak(), st.clone());
    ui.on_pick_history(move || {
        let Some(ui) = w.upgrade() else { return };
        let dir = s2.borrow().store.path.parent().map(|p| p.to_path_buf()).unwrap_or_else(exe_dir);
        let picked = rfd::FileDialog::new()
            .set_title("Pilih data riwayat (CSV)")
            .add_filter("CSV", &["csv"])
            .set_directory(dir)
            .pick_file();
        if let Some(path) = picked {
            let mut s = s2.borrow_mut();
            s.store.save_if_dirty();
            s.store = UsageStore::open(path.clone());
            s.settings.history = Some(path);
            s.settings.save();
            refresh(&ui, &s);
        }
    });

    // tutup
    let (w, s2) = (ui.as_weak(), st.clone());
    ui.on_quit(move || {
        if let Some(ui) = w.upgrade() {
            let mut s = s2.borrow_mut();
            s.store.save_if_dirty();
            let (cw, ch) = window_size(&ui);
            (s.settings.width, s.settings.height) = (cw, ch);
            s.settings.save();
        }
        let _ = slint::quit_event_loop();
    });

    // tiap detik: ambil hitungan paket, perbarui riwayat dan tampilan
    let (w, s2) = (ui.as_weak(), st.clone());
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(ui) = w.upgrade() else { return };
        let mut s = s2.borrow_mut();
        let d = s.down.swap(0, Ordering::Relaxed);
        let u = s.up.swap(0, Ordering::Relaxed);
        if s.sniffer.is_some() {
            s.hist.push_back((d as f64, u as f64));
            while s.hist.len() > HIST {
                s.hist.pop_front();
            }
            s.store.add(&today(), d, u);
        }
        s.tick += 1;
        if s.tick % 5 == 0 {
            s.store.save_if_dirty();
            let (cw, ch) = window_size(&ui);
            if (cw - s.settings.width).abs() > 1.0 || (ch - s.settings.height).abs() > 1.0 {
                (s.settings.width, s.settings.height) = (cw, ch);
                s.settings.save();
            }
        }
        refresh(&ui, &s);
    });

    ui.run()
}
