use std::io::Write;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use etherparse::{LaxNetSlice, LaxSlicedPacket, TransportSlice};
use pcap::{Capture, Device};

const FILTER: &str = "not (host 192.168.1.1 and port 5555)";
// warna aksen blip: biru muda #00afff, hijau mint #00d787, ungu #af87ff
const CYAN: &str = "\x1b[38;5;39m";
const MINT: &str = "\x1b[38;5;42m";
const PURPLE: &str = "\x1b[38;5;141m";
const RED: &str = "\x1b[91m";
const YELLOW: &str = "\x1b[93m";
const GRAY: &str = "\x1b[38;5;245m";
const BOLD: &str = "\x1b[1m";
const OFF: &str = "\x1b[0m";

/// NOMOR VERSI: cukup ubah baris ini. Nama berkas .exe dan .zip di GitHub Actions ikut berubah.
const VERSION: &str = "0.4.0";

/// Versi + kode commit (hanya ada pada hasil kompilasi GitHub Actions).
fn version() -> String {
    match option_env!("GITHUB_SHA") {
        Some(sha) if sha.len() >= 7 => format!("v{VERSION} ({})", &sha[..7]),
        _ => format!("v{VERSION}"),
    }
}

const WIDTH: usize = 60;
const HEIGHT: usize = 12;

type Key = (&'static str, String, String); // protokol, lokal, remote
type Conns = HashMap<Key, (u64, u64, Instant)>; // unduh, unggah, terakhir aktif
const IDLE: Duration = Duration::from_secs(600); // koneksi diam selama ini dihapus

fn usable(d: &Device) -> bool {
    d.addresses.iter().any(|a| matches!(a.addr, IpAddr::V4(ip) if ip.is_private()))
}

fn parse(data: &[u8], local: &[IpAddr]) -> Option<(Key, bool)> {
    let p = LaxSlicedPacket::from_ethernet(data).ok()?;
    let (src, dst): (IpAddr, IpAddr) = match p.net? {
        LaxNetSlice::Ipv4(s) => (s.header().source_addr().into(), s.header().destination_addr().into()),
        LaxNetSlice::Ipv6(s) => (s.header().source_addr().into(), s.header().destination_addr().into()),
    };
    let (proto, ports) = match p.transport {
        Some(TransportSlice::Tcp(t)) => ("TCP", Some((t.source_port(), t.destination_port()))),
        Some(TransportSlice::Udp(u)) => ("UDP", Some((u.source_port(), u.destination_port()))),
        _ => ("LAIN", None),
    };
    let (a, b) = match ports {
        Some((s, d)) => (format!("{src}:{s}"), format!("{dst}:{d}")),
        None => (src.to_string(), dst.to_string()),
    };
    let upload = local.contains(&src);
    Some(if upload { ((proto, a, b), true) } else { ((proto, b, a), false) })
}

fn human(n: u64) -> String {
    let (mut v, mut i) = (n as f64, 0);
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", ["B", "KB", "MB", "GB"][i])
}

type Usage = BTreeMap<String, (u64, u64)>; // "2026-12-21" -> (unduh, unggah)

/// Pindahkan riwayat dari nama lama (netmon_usage.csv) bila ada dan yang baru belum ada.
fn migrate_old_history(path: &Path) {
    let old = path.with_file_name("netmon_usage.csv");
    if !path.exists() && old.exists() {
        let _ = std::fs::rename(&old, path);
    }
}

fn load(path: &Path) -> std::io::Result<Usage> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut f = line.split(',');
            Some((f.next()?.to_string(), (f.next()?.parse().ok()?, f.next()?.parse().ok()?)))
        })
        .collect())
}

fn save(path: &Path, usage: &Usage) -> std::io::Result<()> {
    let text: String = usage.iter().map(|(day, (d, u))| format!("{day},{d},{u}\n")).collect();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

/// Ubah bentuk singkat "IP:port" menjadi sintaks BPF.
fn expand(input: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in input.replace('(', " ( ").replace(')', " ) ").split_whitespace() {
        // IP tanpa kata kunci (di awal, atau setelah not/and/or/kurung) berarti "host IP"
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

const HELP: &str = r#"
BANTUAN FILTER
  Enter                     filter bawaan (not 192.168.1.1:5555)
  semua                     tanpa filter
  help                      tampilkan bantuan ini

CONTOH
  not 192.168.1.1:5555      kecuali satu IP dan port
  not 192.168.1.1           kecuali satu perangkat
  host 8.8.8.8              hanya dari/ke IP itu
  port 443                  hanya port 443
  tcp                       hanya TCP (atau: udp, icmp)
  net 192.168.1.0/24        hanya jaringan itu
  not port 53 and not arp   gabungan pengecualian

  Gabungkan dengan: and, or, not, ( )
"#;

/// Tanyakan filter sampai sintaksnya diterima.
fn ask_filter<T: pcap::Activated>(cap: &mut Capture<T>) -> std::io::Result<String> {
    println!("Tambahkan filter, contoh: not 192.168.1.1:5555");
    println!("Enter = bawaan (not 192.168.1.1:5555), ketik 'semua' = tanpa filter, 'help' = bantuan");
    loop {
        print!("Filter> ");
        std::io::stdout().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        if line.trim().eq_ignore_ascii_case("help") {
            println!("{HELP}");
            continue;
        }
        let filter = match line.trim() {
            "" => FILTER.to_string(),
            "semua" => String::new(),
            other => expand(other),
        };
        match cap.filter(&filter, true) {
            Ok(()) => return Ok(filter),
            Err(e) => println!("Filter tidak valid: {e}"),
        }
    }
}

fn draw(history: &VecDeque<(u64, u64)>, conns: &Conns, filter: &str, usage: &Usage) {
    let peak = history.iter().map(|&(d, u)| d + u).max().unwrap_or(0) as f64;
    // puncak 1 MB/s ke atas: sumbu memakai MB/s
    let (unit, unit_name, mut step, mut i) = if peak >= 1_048_576.0 {
        (1_048_576.0, "MB/s", 0.2_f64, 1)
    } else {
        (1024.0, "kB/s", 1.0_f64, 0)
    };
    while step * 6.0 < peak / unit {
        step *= if i % 3 == 1 { 2.5 } else { 2.0 };
        i += 1;
    }
    let cells = |b: u64| (b as f64 / unit / (step * 6.0) * (HEIGHT * 8) as f64).ceil() as usize;

    let mut out = format!("{BOLD}{CYAN}LALIN{OFF} {PURPLE}{}{OFF}  {GRAY}(Ctrl+C untuk keluar){OFF}\n{GRAY}Filter:{OFF} {PURPLE}{filter}{OFF}\n  {CYAN}{unit_name}{OFF}\n", version());
    for row in (1..=HEIGHT).rev() {
        let grid = row % 2 == 0;
        if grid {
            out += &format!("{:>6.*} |", if step < 1.0 { 1 } else { 0 }, step * row as f64 / 2.0);
        } else {
            out += "       |";
        }
        out += &" ".repeat(WIDTH - history.len());
        for &(down, up) in history {
            let total = cells(down + up); // dalam 1/8 baris
            let floor = (row - 1) * 8;
            if total <= floor {
                out += if grid { "\x1b[90m-" } else { " " };
                continue;
            }
            let part = (total - floor).min(8);
            let top = total <= row * 8;
            out += if top && row > 1 {
                "\x1b[93m" // puncak batang: kuning
            } else if (top && up > down) || (!top && floor < cells(up)) {
                "\x1b[31m"
            } else {
                "\x1b[32m"
            };
            out.push(['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][part - 1]);
        }
        out += "\x1b[0m|\n";
    }
    out += &format!("       +{}\n", "-".repeat(WIDTH));
    let (down, up) = history.back().copied().unwrap_or_default();
    out += &format!(
        "       \x1b[41m  {OFF} {RED}{}/s{OFF}   \x1b[42m  {OFF} {MINT}{}/s{OFF}   \x1b[43m  {OFF} {YELLOW}{}/s{OFF}\n\n",
        human(up), human(down), human(up + down)
    );

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (day_down, day_up) = usage.get(&today).copied().unwrap_or_default();
    let (month_down, month_up) = usage
        .iter()
        .filter(|(day, _)| day.starts_with(&today[..7]))
        .fold((0, 0), |t, (_, v)| (t.0 + v.0, t.1 + v.1));
    out += &format!("{GRAY}{:<11}{:>12}{:>12}{:>12}{OFF}\n", "PEMAKAIAN", "UNDUH", "UNGGAH", "JUMLAH");
    for (name, d, u) in [("Hari ini", day_down, day_up), ("Bulan ini", month_down, month_up)] {
        out += &format!(
            "{BOLD}{CYAN}{name:<11}{OFF}{MINT}{:>12}{RED}{:>12}{YELLOW}{:>12}{OFF}\n",
            human(d), human(u), human(d + u)
        );
    }
    out += "\n";

    let mut rows: Vec<_> = conns.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.0 + v.1));
    out += &format!("{BOLD}{CYAN}{:<6}{:<24}{:<24}{:>11}{:>11}{OFF}\n", "PROTO", "LOKAL", "REMOTE", "UNDUH", "UNGGAH");
    for ((proto, local, remote), &(d, u, _)) in rows.into_iter().take(10) {
        let tag = if *proto == "UDP" { PURPLE } else { CYAN };
        out += &format!(
            "{tag}{proto:<6}{OFF}{GRAY}{local:<23.23} {OFF}{remote:<23.23} {MINT}{:>11}{RED}{:>11}{OFF}\n",
            human(d), human(u)
        );
    }
    print!("\x1b[H{}\x1b[J\x1b[3J", out.replace('\n', "\x1b[K\n"));
    let _ = std::io::stdout().flush();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("-V" | "--version")) {
        println!("lalin {}", version());
        return Ok(());
    }
    println!("lalin {}", version());
    let devices = Device::list()?;
    if args.first().map(String::as_str) == Some("-l") {
        for (i, d) in devices.iter().enumerate() {
            let ips: Vec<String> = d.addresses.iter().map(|a| a.addr.to_string()).collect();
            println!("{i}: {} [{}]", d.desc.as_deref().unwrap_or(&d.name), ips.join(", "));
        }
        return Ok(());
    }
    // argumen 1: nomor adapter (opsional), argumen 2: filter BPF (opsional)
    let device = match args.first() {
        Some(n) => devices.get(n.parse::<usize>()?).cloned(),
        None => devices.iter().find(|d| usable(d)).cloned(),
    }
    .ok_or_else(|| {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "lalin.exe".into());
        format!("Adapter tidak ditemukan. Jalankan: {exe} -l")
    })?;
    let local: Vec<IpAddr> = device.addresses.iter().map(|a| a.addr).collect();

    let mut cap = Capture::from_device(device)?.snaplen(128).timeout(200).immediate_mode(true).open()?;
    let filter = match args.get(1) {
        Some(f) => {
            let f = expand(f);
            cap.filter(&f, true)?;
            f
        }
        None => ask_filter(&mut cap)?,
    };
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi(); // aktifkan warna di cmd

    // riwayat harian disimpan di folder yang sama dengan programnya
    let path: PathBuf = std::env::current_exe()?.with_file_name("lalin_usage.csv");
    migrate_old_history(&path);
    let mut usage = load(&path)?;
    let mut saved = Instant::now();

    let mut conns = Conns::new();
    let mut history = VecDeque::new();
    let mut second = (0u64, 0u64);
    print!("\x1b[2J"); // bersihkan layar sekali saja
    let mut tick = Instant::now();
    loop {
        match cap.next_packet() {
            Ok(packet) => {
                if let Some((key, upload)) = parse(packet.data, &local) {
                    let len = packet.header.len as u64;
                    let c = conns.entry(key).or_insert((0, 0, Instant::now()));
                    c.2 = Instant::now();
                    if upload {
                        c.1 += len;
                        second.1 += len;
                    } else {
                        c.0 += len;
                        second.0 += len;
                    }
                }
            }
            Err(pcap::Error::TimeoutExpired) => {}
            Err(e) => return Err(e.into()),
        }
        if tick.elapsed() >= Duration::from_secs(1) {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let entry = usage.entry(today).or_default();
            entry.0 += second.0;
            entry.1 += second.1;
            if saved.elapsed() >= Duration::from_secs(5) {
                if let Err(e) = save(&path, &usage) {
                    eprintln!("Gagal menyimpan riwayat: {e}");
                }
                saved = Instant::now();
            }
            conns.retain(|_, c| c.2.elapsed() < IDLE);
            if conns.capacity() > 1024 && conns.len() < conns.capacity() / 4 {
                conns.shrink_to_fit(); // kembalikan memori setelah lonjakan koneksi
            }
            history.push_back(std::mem::take(&mut second));
            if history.len() > WIDTH {
                history.pop_front();
            }
            draw(&history, &conns, &filter, &usage);
            tick = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riwayat_lama_dipindahkan() {
        let dir = std::env::temp_dir().join(format!("lalin_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("netmon_usage.csv"), "2026-12-20,1000,500\n").unwrap();
        let new = dir.join("lalin_usage.csv");
        migrate_old_history(&new);
        assert_eq!(load(&new).unwrap()["2026-12-20"], (1000, 500));
        assert!(!dir.join("netmon_usage.csv").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn paket_besar_yang_terpotong_tetap_terbaca() {
        let builder = etherparse::PacketBuilder::ethernet2([1; 6], [2; 6])
            .ipv4([1, 1, 1, 1], [10, 0, 0, 2], 64)
            .tcp(443, 5000, 1, 1000);
        let mut data = Vec::new();
        builder.write(&mut data, &[0u8; 1400]).unwrap();
        assert!(parse(&data[..128], &[]).is_some());
    }

    #[test]
    fn filter_singkat_dapat_dikompilasi() {
        assert_eq!(expand("not 192.168.1.1:5555"), FILTER);
        let cap = Capture::dead(pcap::Linktype::ETHERNET).unwrap();
        for f in ["not 192.168.1.1:5555", "tcp and not(10.0.0.1:80 or port 53)", "not 192.168.1.1"] {
            assert!(cap.compile(&expand(f), true).is_ok(), "{f}");
        }
    }
}
