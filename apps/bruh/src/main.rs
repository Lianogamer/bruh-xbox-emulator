use std::env;
use std::path::Path;

use bruh_compat::load_tsv;
use bruh_core::ConsoleProfile;
use bruh_loader::inspect;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!("Bruh {VERSION} — Phase 0 Skeleton");
    eprintln!("  bruh profiles            Hardware-Profile anzeigen");
    eprintln!("  bruh inspect <datei>     Package-Endung erkennen");
    eprintln!("  bruh titles              Kompatibilitätsliste anzeigen");
    eprintln!("  bruh smoke               WHPX-Phase-1-Smoketest");
    eprintln!("  bruh trace               WHPX-Trace als JSONL");
    eprintln!("  bruh version             Version anzeigen");
}

#[cfg(windows)]
fn run_smoke() {
    use bruh_cpu::{
        whpx::{WhpxBackend, WhpxGuestMode},
        Backend,
    };

    let cases = [
        ("flat32-mmio", WhpxGuestMode::Flat32Mmio),
        ("long64-mmio", WhpxGuestMode::Long64Mmio),
        ("flat32-io", WhpxGuestMode::Flat32Io),
        ("flat32-debugcall", WhpxGuestMode::Flat32DebugCall),
        ("flat32-framebuffer", WhpxGuestMode::Flat32Framebuffer),
    ];

    for (name, mode) in cases {
        println!("== {name} ==");
        let mut cpu = match WhpxBackend::new_with_mode(mode) {
            Ok(cpu) => cpu,
            Err(err) => {
                eprintln!("WHPX nicht verfügbar: {err}");
                return;
            }
        };
        match cpu.run(64) {
            Ok(reason) => println!("Exit: {reason:?}"),
            Err(err) => {
                eprintln!("Lauf fehlgeschlagen: {err}");
                continue;
            }
        }
        for (gpa, value) in cpu.mmio_writes() {
            println!("MMIO-Write: GPA=0x{gpa:x} Wert=0x{value:08x}");
        }
        for (port, value, size) in cpu.io_writes() {
            println!("IO-Write: Port=0x{port:x} Wert=0x{value:x} Size={size}");
        }
        for id in cpu.hypercalls() {
            println!("Hypercall: id=0x{id:x}");
        }
        println!("RIP=0x{:x}", cpu.instruction_pointer().0);
    }
}

#[cfg(not(windows))]
fn run_smoke() {
    println!("WHPX-Smoke nur unter Windows verfügbar.");
}

#[cfg(windows)]
fn run_trace() {
    use bruh_cpu::{
        trace::{self, TraceEvent},
        whpx::{WhpxBackend, WhpxGuestMode},
        Backend,
    };

    let cases = [
        ("flat32-mmio", WhpxGuestMode::Flat32Mmio),
        ("long64-mmio", WhpxGuestMode::Long64Mmio),
        ("flat32-io", WhpxGuestMode::Flat32Io),
        ("flat32-debugcall", WhpxGuestMode::Flat32DebugCall),
        ("flat32-framebuffer", WhpxGuestMode::Flat32Framebuffer),
    ];

    for (name, mode) in cases {
        let mut cpu = match WhpxBackend::new_with_mode(mode) {
            Ok(cpu) => cpu,
            Err(err) => {
                eprintln!("WHPX nicht verfügbar: {err}");
                return;
            }
        };
        let mut events = Vec::new();
        for step in 0..256u64 {
            let reason = match cpu.step() {
                Ok(reason) => reason,
                Err(err) => {
                    eprintln!("{name}: Schrittfehler: {err}");
                    break;
                }
            };
            let snapshot = cpu.snapshot().ok();
            let done = matches!(reason, bruh_cpu::ExitReason::Halted);
            events.push(TraceEvent {
                step,
                reason,
                snapshot: Some(snapshot.unwrap_or(bruh_cpu::CpuSnapshot {
                    rip: cpu.instruction_pointer().0,
                    rsp: 0,
                    rax: 0,
                    rflags: 0,
                    cr0: 0,
                    cr3: 0,
                    cr4: 0,
                    efer: 0,
                })),
            });
            if done {
                break;
            }
        }
        println!("# {name}");
        print!("{}", trace::to_jsonl(&events));
    }
}

#[cfg(not(windows))]
fn run_trace() {
    println!("WHPX-Trace nur unter Windows verfügbar.");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("profiles") => {
            for p in ConsoleProfile::ALL {
                let cpu = p.cpu();
                let gpu = p.gpu();
                let mem = p.memory();
                println!(
                    "{:<12} | {} {}C {}MHz | {} {} CU | {} MB | {}",
                    p.name(),
                    cpu.family,
                    cpu.cores,
                    cpu.mhz,
                    gpu.architecture,
                    gpu.compute_units,
                    mem.megabytes,
                    mem.scratchpad
                );
            }
        }
        Some("inspect") => match args.get(1) {
            Some(path) => match inspect(Path::new(path)) {
                Ok(pkg) => println!(
                    "Format={:?}, KeySource={:?}, Größe={} Bytes",
                    pkg.format, pkg.key_source, pkg.size
                ),
                Err(err) => eprintln!("Fehler: {err}"),
            },
            None => usage(),
        },
        Some("titles") => {
            let path = Path::new("compat/titles.tsv");
            match load_tsv(path) {
                Ok(titles) => {
                    for t in titles {
                        println!("{:>3} | {:<12} | {:<32} | {}", t.id, t.profile, t.name, t.status.as_str());
                    }
                }
                Err(err) => eprintln!("Fehler: {err}"),
            }
        }
        Some("smoke") => run_smoke(),
        Some("trace") => run_trace(),
        Some("version") => println!("Bruh {VERSION}"),
        Some(other) => {
            eprintln!("Unbekannter Befehl: {other}");
            usage();
        }
        None => usage(),
    }
}
