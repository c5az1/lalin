use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

use etherparse::{NetSlice, SlicedPacket, TransportSlice};
use pcap::{Capture, Device};

const FILTER: &str = "not (host 192.168.1.1 and port 5555)";
const WIDTH: usize = 60;
const HEIGHT: usize = 12;

type Key = (&'static str, String, String); // protokol, lokal, remote

fn usable(d: &Device) -> bool {
    d.addresses.iter().any(|a| matches!(a.addr, IpAddr::V4(ip) if ip.is_private()))
}

fn parse(data: &[u8], local: &[IpAddr]) -> Option<(Key, bool)> {
    let p = SlicedPacket::from_ethernet(data).ok()?;
    let (src, dst): (IpAddr, IpAddr) = match p.net? {
        NetSlice::Ipv4(s) => (s.header().source_addr().into(), s.header().destination_addr().into()),
        NetSlice::Ipv6(s) => (s.header().source_addr().into(), s.header().destination_addr().into()),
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

fn draw(history: &VecDeque<(u64, u64)>, conns: &HashMap<Key, (u64, u64)>, filter: &str) {
    let peak = history.iter().map(|&(d, u)| d + u).max().unwrap_or(0) as f64 / 1024.0;
    let (mut step, mut i) = (1.0_f64, 0);
    while step * 6.0 < peak {
        step *= if i % 3 == 1 { 2.5 } else { 2.0 };
        i += 1;
    }
    let cells = |b: u64| (b as f64 / 1024.0 / (step * 6.0) * HEIGHT as f64).round() as usize;

    let mut out = format!("\x1b[H\x1b[2JNETMON  (Ctrl+C untuk keluar)\nFilter: {filter}\n  kB/s\n");
    for row in (1..=HEIGHT).rev() {
        let grid = row % 2 == 0;
        if grid {
            out += &format!("{:>6.0} |", step * row as f64 / 2.0);
        } else {
            out += "       |";
        }
        out += &" ".repeat(WIDTH - history.len());
        for &(down, up) in history {
            let mut total = cells(down + up);
            if down + up >= 512 {
                total = total.max(1);
            }
            out += if row > total {
                if grid { "\x1b[90m-" } else { " " }
            } else if row == total {
                "\x1b[93m▀"
            } else if row <= cells(up) {
                "\x1b[31m█"
            } else {
                "\x1b[32m█"
            };
        }
        out += "\x1b[0m|\n";
    }
    out += &format!("       +{}\n", "-".repeat(WIDTH));
    let (down, up) = history.back().copied().unwrap_or_default();
    out += &format!(
        "       \x1b[41m  \x1b[0m {}/s   \x1b[42m  \x1b[0m {}/s   \x1b[43m  \x1b[0m {}/s\n\n",
        human(up), human(down), human(up + down)
    );

    let mut rows: Vec<_> = conns.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.0 + v.1));
    out += &format!("{:<6}{:<24}{:<24}{:>11}{:>11}\n", "PROTO", "LOKAL", "REMOTE", "UNDUH", "UNGGAH");
    for ((proto, local, remote), &(d, u)) in rows.into_iter().take(10) {
        out += &format!("{proto:<6}{local:<23.23} {remote:<23.23} {:>11}{:>11}\n", human(d), human(u));
    }
    print!("{out}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
    .ok_or("Adapter tidak ditemukan. Jalankan: netmon.exe -l")?;
    let filter = args.get(1).map(String::as_str).unwrap_or(FILTER);
    let local: Vec<IpAddr> = device.addresses.iter().map(|a| a.addr).collect();

    let mut cap = Capture::from_device(device)?.snaplen(128).timeout(200).immediate_mode(true).open()?;
    cap.filter(filter, true)?;
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi(); // aktifkan warna di cmd

    let mut conns: HashMap<Key, (u64, u64)> = HashMap::new();
    let mut history = VecDeque::new();
    let mut second = (0u64, 0u64);
    let mut tick = Instant::now();
    loop {
        match cap.next_packet() {
            Ok(packet) => {
                if let Some((key, upload)) = parse(packet.data, &local) {
                    let len = packet.header.len as u64;
                    let c = conns.entry(key).or_default();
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
            history.push_back(std::mem::take(&mut second));
            if history.len() > WIDTH {
                history.pop_front();
            }
            draw(&history, &conns, filter);
            tick = Instant::now();
        }
    }
}
