//! Prototipe tampilan lalin dengan Slint (software renderer). Data di sini PALSU
//! (simulasi) supaya yang diukur hanya biaya tampilannya.
slint::include_modules!();

use slint::{ModelRc, SharedString, VecModel};
use std::collections::VecDeque;

pub const VERSION: &str = "0.1.0";
const N: usize = 44;

pub struct Sim {
    seed: u64,
    tick: u64,
    hist: VecDeque<(f64, f64)>, // byte per detik: unduh, unggah
    day: (f64, f64),
    month: (f64, f64),
}

impl Sim {
    pub fn new() -> Self {
        let mut s = Sim { seed: 7, tick: 0, hist: VecDeque::new(), day: (6.19e7, 5.6e6), month: (6.914e8, 5.36e7) };
        for _ in 0..N { s.step(); }
        s
    }
    fn rnd(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.seed >> 33) as f64 / (1u64 << 31) as f64
    }
    pub fn step(&mut self) {
        self.tick += 1;
        let mut down = (18.0 + self.rnd() * 24.0) * 1024.0;
        let up = (3.0 + self.rnd() * 7.0) * 1024.0;
        if self.tick % 13 == 0 { down = (150.0 + self.rnd() * 400.0) * 1024.0; }
        self.hist.push_back((down, up));
        if self.hist.len() > N { self.hist.pop_front(); }
        self.day = (self.day.0 + down, self.day.1 + up);
        self.month = (self.month.0 + down, self.month.1 + up);
    }
}

fn human(n: f64) -> String {
    let (mut v, mut i) = (n, 0);
    while v >= 1024.0 && i < 3 { v /= 1024.0; i += 1; }
    format!("{v:.1} {}", ["B", "KB", "MB", "GB"][i])
}

fn triple(t: (f64, f64)) -> ModelRc<SharedString> {
    let v: Vec<SharedString> = vec![human(t.0).into(), human(t.1).into(), human(t.0 + t.1).into()];
    ModelRc::new(VecModel::from(v))
}

pub fn apply(ui: &MainWindow, sim: &Sim) {
    let peak = sim.hist.iter().map(|&(d, u)| d + u).fold(0.0, f64::max);
    let (unit, unit_name, mut step, mut i) = if peak >= 1_048_576.0 { (1_048_576.0, "MB/s", 0.2, 1) } else { (1024.0, "kB/s", 1.0, 0) };
    while step * 6.0 < peak / unit {
        step *= if i % 3 == 1 { 2.5 } else { 2.0 };
        i += 1;
    }
    let bars: Vec<Bar> = sim.hist.iter().map(|&(d, u)| Bar { down: (d / unit) as f32, up: (u / unit) as f32 }).collect();
    let labels: Vec<SharedString> = (1..=6)
        .map(|k| if step < 1.0 { format!("{:.1}", step * k as f64) } else { format!("{:.0}", step * k as f64) }.into())
        .collect();
    let (d, u) = sim.hist.back().copied().unwrap_or_default();
    ui.set_version(format!("v{VERSION}").into());
    ui.set_bars(ModelRc::new(VecModel::from(bars)));
    ui.set_scale_max((step * 6.0) as f32);
    ui.set_unit(unit_name.into());
    ui.set_grid_labels(ModelRc::new(VecModel::from(labels)));
    ui.set_up_now(format!("{}/s", human(u)).into());
    ui.set_down_now(format!("{}/s", human(d)).into());
    ui.set_total_now(format!("{}/s", human(d + u)).into());
    ui.set_day(triple(sim.day));
    ui.set_month(triple(sim.month));
}
