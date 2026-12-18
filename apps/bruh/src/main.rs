use std::env;
use std::path::Path;

use bruh_compat::load_tsv;
use bruh_core::ConsoleProfile;
use bruh_loader::inspect;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!("Bruh {VERSION} — Phase 2 Skeleton");
    eprintln!("  bruh profiles            Hardware-Profile anzeigen");
    eprintln!("  bruh inspect <datei>     Package-Endung erkennen");
    eprintln!("  bruh titles              Kompatibilitätsliste anzeigen");
    eprintln!("  bruh smoke               WHPX-Phase-1-Smoketest");
    eprintln!("  bruh trace               WHPX-Trace als JSONL");
    eprintln!("  bruh machine-smoke       Machine+Bus raw-dispatch smoke (WHPX)");
    eprintln!("  bruh run <guest>         Gast über Machine+Bus ausführen (debugcall|debugcall-abi|debugcall-arg|framebuffer|framebuffer-padded|framebuffer-bad-pitch|framebuffer-readback|mmio|io|long64-mmio)");
    eprintln!("  bruh gdb <guest> [addr]  GDB-RSP-Stub über TCP (Default 127.0.0.1:1234)");
    eprintln!("  bruh gpu-demo [out.ppm]  Testpattern rendern (Software-GPU/Framebuffer)");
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

#[cfg(windows)]
fn run_machine_smoke() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
        Backend,
    };

    let cases = [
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
        cpu.set_auto_handle(false);
        let debug = Rc::new(RefCell::new(DebugPort::default()));
        let debugcon = Rc::new(RefCell::new(DebugCon::default()));
        let present = Rc::new(RefCell::new(PresentMmio::default()));
        let mut bus = Bus::new();
        bus.add_io(Box::new(debug.clone()));
        bus.add_io(Box::new(debugcon.clone()));
        bus.add_mmio(Box::new(present.clone()));
        let mut machine = Machine::new(cpu, bus);
        let events = match machine.run_traced(200_000) {
            Ok(events) => events,
            Err(err) => { eprintln!("Lauf fehlgeschlagen: {err}"); continue; }
        };
        for e in &events { println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e)); }
        println!("debug-port writes: {:?}", debug.borrow().writes);
        println!("present writes: {}", present.borrow().writes.len());
        for ev in &present.borrow().events {
            println!("present-event: count={} gpa=0x{:x} {}x{} pitch={}", ev.present_count, ev.scanout_gpa, ev.width, ev.height, ev.pitch_bytes);
        }
        println!("debugcon bytes: {:?}", debugcon.borrow().bytes);
        println!("rip=0x{:x}", machine.cpu.instruction_pointer().0);
    }
}

#[cfg(not(windows))]
fn run_machine_smoke() {
    println!("Machine-Smoke nur unter Windows verfügbar.");
}

#[cfg(windows)]
fn run_guest(name: &str) {
    use std::cell::RefCell;
    use std::rc::Rc;

    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
        Backend,
    };

    let mode = match name {
        "debugcall" => WhpxGuestMode::Flat32DebugCall,
        "debugcall-abi" => WhpxGuestMode::Flat32DebugCallAbi,
        "debugcall-arg" => WhpxGuestMode::Flat32DebugCallArg,
        "framebuffer" => WhpxGuestMode::Flat32Framebuffer,
        "framebuffer-padded" => WhpxGuestMode::Flat32FramebufferPadded,
        "framebuffer-bad-pitch" => WhpxGuestMode::Flat32FramebufferBadPitch,
        "framebuffer-readback" => WhpxGuestMode::Flat32FramebufferReadback,
        "mmio" => WhpxGuestMode::Flat32Mmio,
        "io" => WhpxGuestMode::Flat32Io,
        "long64-mmio" => WhpxGuestMode::Long64Mmio,
        other => {
            eprintln!("Unbekannter Gast: {other} (erwartet: debugcall|debugcall-abi|debugcall-arg|framebuffer|framebuffer-padded|framebuffer-bad-pitch|framebuffer-readback|mmio|io|long64-mmio)");
            return;
        }
    };

    let mut cpu = match WhpxBackend::new_with_mode(mode) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_mmio(Box::new(present.clone()));

    let mut machine = Machine::new(cpu, bus);
    let events = match machine.run_traced(200_000) {
        Ok(events) => events,
        Err(err) => {
            eprintln!("Lauf fehlgeschlagen: {err}");
            return;
        }
    };
    for e in &events {
        println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e));
    }
    println!("debug-port writes: {:?}", debug.borrow().writes);
    println!("present writes: {}", present.borrow().writes.len());
    println!("debugcon bytes: {:?}", debugcon.borrow().bytes);
    println!("rip=0x{:x}", machine.cpu.instruction_pointer().0);

    let (has_scanout, has_writes, scanout_gpa, scanout_w, scanout_h, scanout_pitch) = {
        let p = present.borrow();
        for ev in &p.events {
            println!(
                "present-event: count={} gpa=0x{:x} {}x{} pitch={}",
                ev.present_count, ev.scanout_gpa, ev.width, ev.height, ev.pitch_bytes
            );
        }
        (p.has_scanout(), !p.writes.is_empty(), p.scanout_gpa, p.scanout_width, p.scanout_height, p.scanout_pitch_bytes)
    };

    if has_scanout && has_writes {
        use bruh_gpu::framebuffer::Framebuffer;
        use bruh_gpu::Scanout;
        let mut scanout = Scanout::rgba8(bruh_core::GuestPhys::new(scanout_gpa), scanout_w, scanout_h);
        if scanout_pitch > 0 {
            scanout.pitch_bytes = scanout_pitch;
        }
        let bytes = machine
            .cpu
            .read_guest(scanout_gpa, scanout.byte_len())
            .expect("Framebuffer lesbar");
        match Framebuffer::from_scanout(scanout, bytes) {
            Ok(fb) => {
                let path = std::env::current_dir().unwrap_or_else(|_| ".".into()).join("bruh_framebuffer.ppm");
                fb.write_ppm(&path).expect("PPM schreiben");
                println!("Framebuffer geschrieben: {} ({}x{} pitch={} @ 0x{:x})", path.display(), scanout_w, scanout_h, scanout.pitch_bytes, scanout_gpa);
            }
            Err(err) => eprintln!("Scanout ungültig: {err}"),
        }
    }
}

#[cfg(not(windows))]
fn run_guest(_name: &str) {
    println!("Machine-Run nur unter Windows verfügbar.");
}

#[cfg(windows)]
fn run_gdb(guest: &str, addr: &str) {
    use std::cell::RefCell;
    use std::net::TcpListener;
    use std::rc::Rc;

    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        gdbstub,
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
        Backend,
    };

    let mode = match guest {
        "debugcall" => WhpxGuestMode::Flat32DebugCall,
        "debugcall-abi" => WhpxGuestMode::Flat32DebugCallAbi,
        "debugcall-arg" => WhpxGuestMode::Flat32DebugCallArg,
        "framebuffer" => WhpxGuestMode::Flat32Framebuffer,
        "framebuffer-padded" => WhpxGuestMode::Flat32FramebufferPadded,
        "framebuffer-bad-pitch" => WhpxGuestMode::Flat32FramebufferBadPitch,
        "framebuffer-readback" => WhpxGuestMode::Flat32FramebufferReadback,
        "mmio" => WhpxGuestMode::Flat32Mmio,
        "io" => WhpxGuestMode::Flat32Io,
        "long64-mmio" => WhpxGuestMode::Long64Mmio,
        other => {
            eprintln!("Unbekannter Gast: {other}");
            return;
        }
    };

    let mut cpu = match WhpxBackend::new_with_mode(mode) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);

    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(err) => {
            eprintln!("Bind fehlgeschlagen ({addr}): {err}");
            return;
        }
    };
    println!("GDB-Stub lauscht auf {addr} (Gast: {guest})");
    let (stream, peer) = match listener.accept() {
        Ok(v) => v,
        Err(err) => {
            eprintln!("Accept fehlgeschlagen: {err}");
            return;
        }
    };
    println!("GDB verbunden: {peer}");
    if let Err(err) = gdbstub::serve(&mut machine, stream) {
        eprintln!("GDB-Stub Fehler: {err}");
    }

    println!("debug-port writes: {:?}", debug.borrow().writes);
    println!("present writes: {}", present.borrow().writes.len());
    for ev in &present.borrow().events {
        println!(
            "present-event: count={} gpa=0x{:x} {}x{} pitch={}",
            ev.present_count, ev.scanout_gpa, ev.width, ev.height, ev.pitch_bytes
        );
    }
    println!("debugcon bytes: {:?}", debugcon.borrow().bytes);
    println!("rip=0x{:x}", machine.instruction_pointer().0);
}
#[cfg(not(windows))]
fn run_gdb(_guest: &str, _addr: &str) {
    println!("GDB-Stub nur unter Windows verfügbar.");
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
        Some("machine-smoke") => run_machine_smoke(),
        Some("run") => match args.get(1) {
            Some(name) => run_guest(name),
            None => {
                eprintln!("Fehlender Gastname. Beispiel: bruh run debugcall");
                usage();
            }
        },
        Some("gdb") => match args.get(1) {
            Some(guest) => {
                let addr = args.get(2).map(String::as_str).unwrap_or("127.0.0.1:1234");
                run_gdb(guest, addr);
            }
            None => {
                eprintln!("Fehlender Gastname. Beispiel: bruh gdb debugcall 127.0.0.1:1234");
                usage();
            }
        },
        Some("gpu-demo") => {
            let out = args.get(1).map(std::path::PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()).join("bruh_gpu_demo.ppm"));
            let fb = bruh_gpu::framebuffer::Framebuffer::test_pattern_bruh(256, 144);
            match fb.write_ppm(&out) {
                Ok(()) => println!("GPU-Demo geschrieben: {} ({}x{})", out.display(), fb.width, fb.height),
                Err(err) => eprintln!("Fehler beim Schreiben: {err}"),
            }
        }
        Some("version") => println!("Bruh {VERSION}"),
        Some(other) => {
            eprintln!("Unbekannter Befehl: {other}");
            usage();
        }
        None => usage(),
    }
}
