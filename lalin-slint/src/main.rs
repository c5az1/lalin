// Windows: jalankan sebagai aplikasi jendela, tanpa membuka terminal
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lalin_slint::{apply, MainWindow, Sim};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let sim = Rc::new(RefCell::new(Sim::new()));
    apply(&ui, &sim.borrow());

    let w = ui.as_weak();
    ui.on_drag(move |dx, dy| {
        if let Some(ui) = w.upgrade() {
            let win = ui.window();
            let (s, p) = (win.scale_factor(), win.position());
            win.set_position(slint::PhysicalPosition::new(p.x + (dx * s) as i32, p.y + (dy * s) as i32));
        }
    });
    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        sim.borrow_mut().step();
        if let Some(ui) = weak.upgrade() {
            apply(&ui, &sim.borrow());
        }
    });
    ui.run()
}
