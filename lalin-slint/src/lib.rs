//! lalin-slint: widget pemantau jaringan (Slint, software renderer, tanpa GPU).
slint::include_modules!();

use etherparse::{LaxNetSlice, LaxSlicedPacket};
use pcap::{Capture, Device};
use slint::{ModelRc, SharedString, VecModel};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
};

/// NOMOR VERSI: ubah di sini saja.
pub const VERSION: &str = "0.2.0";
pub const HIST: usize = 60;
pub const DEFAULT_FILTER: &str = "not 192.168.1.1:5555";

pub const HELP: &str = "\
Enter           filter bawaan (not 192.168.1.1:5555)
semua           tanpa filter

CONTOH
not 192.168.1.1:5555   kecuali satu IP dan port
not 192.168.1.1        kecuali satu perangkat
host 8.8.8.8           hanya dari/ke IP itu
port 443               hanya port 443
tcp                    hanya TCP (atau udp, icmp)
net 192.168.1.0/24     hanya jaringan itu
not port 53 and not arp   gabungan

Gabungkan dengan: and, or, not, ( )";

// ---------------------------------------------------------------- filter

/// Ubah bentuk singkat "IP:port" dan "IP" menjadi sintaks BPF.
pub fn expand(input: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in input.replace('(', " ( ").replace(')', " ) ").split_whitespace() {
        let bare = matches!(out.last().map(String::as_str), None | Some("not" | "and" | "or" | "("));
        out.push(if let Ok(a) = word.parse::<std::net::SocketAddrV4>() {
            format!("(host {} and port {})", a.ip(), a.port())
        } else if bare && word.parse::<std::net::Ipv4Addr>().is_ok() {
            format!("host {word}")
        } else {
            word.to_string()
        });
    }
    out.join(" ")
}

/// Periksa sintaks filter tanpa membuka adapter.
pub fn check_filter(bpf: &str) -> Result<(), String> {
    let cap = Capture::dead(pcap::Linktype::ETHERNET).map_err(|e| e.to_string())?;
    cap.compile(bpf, true).map(|_| ()).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- berkas

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub font_scale: f32,
    pub width: f32,
    pub height: f32,
    pub history: Option<PathBuf>,
    pub filter: String,
    pub adapter: Option<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { font_scale: 1.0, width: 360.0, height: 280.0, history: None, filter: DEFAULT_FILTER.into(), adapter: None }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        exe_dir().join("lalin_settings.ini")
    }
    pub fn parse(text: &str) -> Self {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "font_scale" => if let Ok(x) = v.parse::<f32>() { s.font_scale = x.clamp(0.6, 2.4) },
                "width" => if let Ok(x) = v.parse::<f32>() { s.width = x.clamp(300.0, 4000.0) },
                "height" => if let Ok(x) = v.parse::<f32>() { s.height = x.clamp(230.0, 4000.0) },
                "history" => if !v.is_empty() { s.history = Some(PathBuf::from(v)) },
                "filter" => if !v.is_empty() { s.filter = v.to_string() },
                "adapter" => s.adapter = v.parse().ok(),
                _ => {}
            }
        }
        s
    }
    pub fn load() -> Self {
        fs::read_to_string(Self::path()).map(|t| Self::parse(&t)).unwrap_or_default()
    }
    pub fn save(&self) {
        let text = format!(
            "font_scale={:.1}\nwidth={:.0}\nheight={:.0}\nhistory={}\nfilter={}\nadapter={}\n",
            self.font_scale,
            self.width,
            self.height,
            self.history.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            self.filter,
            self.adapter.map(|a| a.to_string()).unwrap_or_default(),
        );
        let _ = fs::write(Self::path(), text);
    }
}

pub type Days = BTreeMap<String, (u64, u64)>; // "2026-12-21" -> (unduh, unggah) dalam byte

pub fn parse_csv(text: &str) -> Days {
    text.lines()
        .filter_map(|line| {
            let mut f = line.trim().split(',');
            let date = f.next()?.trim();
            let d: f64 = f.next()?.trim().parse().ok()?;
            let u: f64 = f.next()?.trim().parse().ok()?;
            (date.len() == 10).then(|| (date.to_string(), (d as u64, u as u64)))
        })
        .collect()
}

/// Riwayat pemakaian harian. Format sama dengan lalin_usage.csv / netmon_usage.csv.
pub struct UsageStore {
    pub path: PathBuf,
    days: Days,
    writable: bool,
    dirty: bool,
}

impl UsageStore {
    pub fn open(path: PathBuf) -> Self {
        let (days, writable) = match fs::read_to_string(&path) {
            Ok(t) => (parse_csv(&t), true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Days::new(), true),
            Err(_) => (Days::new(), false), // ada tapi tidak terbaca: jangan ditimpa
        };
        UsageStore { path, days, writable, dirty: false }
    }
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    pub fn writable(&self) -> bool {
        self.writable
    }
    pub fn add(&mut self, today: &str, down: u64, up: u64) {
        if down + up == 0 {
            return;
        }
        let e = self.days.entry(today.to_string()).or_default();
        e.0 += down;
        e.1 += up;
        self.dirty = true;
    }
    /// (hari ini, bulan ini), masing-masing (unduh, unggah) dalam byte.
    pub fn totals(&self, today: &str) -> ((u64, u64), (u64, u64)) {
        let prefix = &today[..7.min(today.len())];
        let day = self.days.get(today).copied().unwrap_or_default();
        let month = self
            .days
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .fold((0, 0), |t, (_, v)| (t.0 + v.0, t.1 + v.1));
        (day, month)
    }
    pub fn save_if_dirty(&mut self) {
        if !self.dirty || !self.writable {
            return;
        }
        let text: String = self.days.iter().map(|(d, (a, b))| format!("{d},{a},{b}\n")).collect();
        let tmp = self.path.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() && fs::rename(&tmp, &self.path).is_ok() {
            self.dirty = false;
        }
    }
}

/// lalin_usage.csv bila ada, kalau tidak netmon_usage.csv, kalau tidak buat lalin_usage.csv.
pub fn default_history_path() -> PathBuf {
    let dir = exe_dir();
    let (new, old) = (dir.join("lalin_usage.csv"), dir.join("netmon_usage.csv"));
    if !new.exists() && old.exists() { old } else { new }
}

// ---------------------------------------------------------------- penangkap paket

fn usable(d: &Device) -> bool {
    d.addresses.iter().any(|a| matches!(a.addr, IpAddr::V4(ip) if ip.is_private()))
}

/// true = unggah (asal paket dari komputer ini), false = unduh.
fn direction(data: &[u8], local: &[IpAddr]) -> Option<bool> {
    let p = LaxSlicedPacket::from_ethernet(data).ok()?;
    let src: IpAddr = match p.net? {
        LaxNetSlice::Ipv4(s) => s.header().source_addr().into(),
        LaxNetSlice::Ipv6(s) => s.header().source_addr().into(),
    };
    Some(local.contains(&src))
}

/// Penangkap paket di thread sendiri; berhenti otomatis saat dibuang.
pub struct Sniffer {
    stop: Arc<AtomicBool>,
}

impl Sniffer {
    pub fn start(
        adapter: Option<usize>,
        bpf: String,
        down: Arc<AtomicU64>,
        up: Arc<AtomicU64>,
        error: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        thread::spawn(move || {
            if let Err(e) = run(adapter, &bpf, &flag, &down, &up) {
                *error.lock().unwrap() = Some(e);
            }
        });
        Sniffer { stop }
    }
}

impl Drop for Sniffer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(adapter: Option<usize>, bpf: &str, stop: &AtomicBool, down: &AtomicU64, up: &AtomicU64) -> Result<(), String> {
    let devices = Device::list().map_err(|e| format!("Npcap: {e}"))?;
    let device = match adapter {
        Some(i) => devices.get(i).cloned(),
        None => devices.iter().find(|d| usable(d)).cloned(),
    }
    .ok_or("adapter tidak ditemukan")?;
    let local: Vec<IpAddr> = device.addresses.iter().map(|a| a.addr).collect();
    let mut cap = Capture::from_device(device)
        .map_err(|e| e.to_string())?
        .snaplen(128)
        .timeout(200)
        .immediate_mode(true)
        .open()
        .map_err(|e| e.to_string())?;
    cap.filter(bpf, true).map_err(|e| e.to_string())?;
    while !stop.load(Ordering::Relaxed) {
        match cap.next_packet() {
            Ok(p) => {
                if let Some(upload) = direction(p.data, &local) {
                    let n = p.header.len as u64;
                    if upload { up.fetch_add(n, Ordering::Relaxed); } else { down.fetch_add(n, Ordering::Relaxed); }
                }
            }
            Err(pcap::Error::TimeoutExpired) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- tampilan

pub fn human(n: f64) -> String {
    let (mut v, mut i) = (n, 0);
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", ["B", "KB", "MB", "GB"][i])
}

/// Semua yang ditampilkan di jendela.
pub struct View {
    pub hist: VecDeque<(f64, f64)>, // byte per detik: unduh, unggah
    pub day: (f64, f64),
    pub month: (f64, f64),
    pub notice: String,
    pub notice_error: bool,
}

fn triple(t: (f64, f64)) -> ModelRc<SharedString> {
    let v: Vec<SharedString> = vec![human(t.0).into(), human(t.1).into(), human(t.0 + t.1).into()];
    ModelRc::new(VecModel::from(v))
}

pub fn apply(ui: &MainWindow, v: &View) {
    let peak = v.hist.iter().map(|&(d, u)| d + u).fold(0.0, f64::max);
    let (unit, unit_name, mut step, mut i) =
        if peak >= 1_048_576.0 { (1_048_576.0, "MB/s", 0.2, 1) } else { (1024.0, "KB/s", 1.0, 0) };
    while step * 6.0 < peak / unit {
        step *= if i % 3 == 1 { 2.5 } else { 2.0 };
        i += 1;
    }
    let mut bars: Vec<Bar> = vec![Bar { down: 0.0, up: 0.0 }; HIST.saturating_sub(v.hist.len())];
    bars.extend(v.hist.iter().map(|&(d, u)| Bar { down: (d / unit) as f32, up: (u / unit) as f32 }));
    let labels: Vec<SharedString> = (1..=6)
        .map(|k| if step < 1.0 { format!("{:.1}", step * k as f64) } else { format!("{:.0}", step * k as f64) }.into())
        .collect();
    let (d, u) = v.hist.back().copied().unwrap_or_default();
    ui.set_version(format!("v{VERSION}").into());
    ui.set_bars(ModelRc::new(VecModel::from(bars)));
    ui.set_scale_max((step * 6.0) as f32);
    ui.set_unit(unit_name.into());
    ui.set_grid_labels(ModelRc::new(VecModel::from(labels)));
    ui.set_up_now(format!("{}/s", human(u)).into());
    ui.set_down_now(format!("{}/s", human(d)).into());
    ui.set_total_now(format!("{}/s", human(d + u)).into());
    ui.set_day(triple(v.day));
    ui.set_month(triple(v.month));
    ui.set_notice(v.notice.clone().into());
    ui.set_notice_error(v.notice_error);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_singkat() {
        assert_eq!(expand("not 192.168.1.1:5555"), "not (host 192.168.1.1 and port 5555)");
        assert!(check_filter(&expand("not 192.168.1.1:5555")).is_ok());
        assert!(check_filter(&expand("tcp and not(10.0.0.1:80 or port 53)")).is_ok());
        assert!(check_filter("bukan filter ((").is_err());
    }

    #[test]
    fn riwayat_dihitung_per_hari_dan_bulan() {
        let days = parse_csv("2026-12-01,300,20\n2026-12-22,100,5\n2026-11-30,999,9\nrusak,1,2\n");
        let mut st = UsageStore { path: PathBuf::new(), days, writable: true, dirty: false };
        st.add("2026-12-22", 10, 1);
        assert_eq!(st.totals("2026-12-22"), ((110, 6), (410, 26)));
    }

    #[test]
    fn pengaturan_dibaca_dan_dibatasi() {
        let s = Settings::parse("font_scale=9\nwidth=100\nhistory=C:\\data\\x.csv\nfilter=port 443\nadapter=2\n");
        assert_eq!((s.font_scale, s.width), (2.4, 300.0));
        assert_eq!((s.filter.as_str(), s.adapter), ("port 443", Some(2)));
        assert_eq!(s.history, Some(PathBuf::from("C:\\data\\x.csv")));
    }
}
