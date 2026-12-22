#[cfg(windows)]
use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
#[cfg(windows)]
use std::cell::RefCell;
use std::env;
use std::path::Path;
#[cfg(windows)]
use std::rc::Rc;

use bruh_compat::load_tsv;
use bruh_core::ConsoleProfile;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!("Bruh {VERSION} — Phase 2 Skeleton");
    eprintln!("  bruh profiles            Hardware-Profile anzeigen");
    eprintln!("  bruh inspect <datei>     Package/Headers read-only inspizieren");
    eprintln!("  bruh boot <datei>        Boot/Load-Plan (read-only, kein Auto-Execute)");
    eprintln!(
        "  bruh boot-run <datei> [trace.jsonl]  Raw-Homebrew .bin/.elf laden+ausführen (POC)"
    );
    eprintln!("  bruh mkelf <guest> <out.elf>  POC-Guest als ELF64 (vaddr 0x7000) exportieren");
    eprintln!("  bruh titles              Kompatibilitätsliste anzeigen");
    eprintln!("  bruh doctor              Host/Backend-Diagnose anzeigen");
    eprintln!("  bruh smoke               WHPX-Phase-1-Smoketest");
    eprintln!("  bruh trace               WHPX-Trace als JSONL");
    eprintln!("  bruh trace-view <file> [out.html]  Trace-JSONL zusammenfassen/HTML-Report");
    eprintln!("  bruh report-check <file>  Boot-Report (v1) auf Pflichtfelder pr�fen");
    eprintln!("  bruh machine-smoke       Machine+Bus raw-dispatch smoke (WHPX)");
    eprintln!(
        "  bruh run <guest>         Gast über Machine+Bus ausführen (debugcall|debugcall-abi|debugcall-arg|framebuffer|framebuffer-padded|framebuffer-bad-pitch|framebuffer-readback|syscall-smoke|kernel-hello|homebrew-kernel-demo|phase5-demo|xex-homebrew-poc|mmio|io|long64-mmio)"
    );
    eprintln!("  bruh gdb <guest> [addr]  GDB-RSP-Stub über TCP (Default 127.0.0.1:1234)");
    eprintln!("  bruh gpu-demo [out.ppm]  Testpattern rendern (Software-GPU/Framebuffer)");
    eprintln!("  bruh gpu-homebrew-demo [out.ppm]  Shader+Textur Demo (Toy-IL/POC) + Golden-Hash");
    eprintln!("  bruh gpu-poc [out.ppm]   POC Command-Buffer ausführen (Clear/Rect/Present)");
    eprintln!("  bruh version             Version anzeigen");
}

#[cfg(windows)]
fn run_smoke() {
    use bruh_cpu::{
        Backend,
        whpx::{WhpxBackend, WhpxGuestMode},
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
        Backend,
        trace::{self, TraceEvent},
        whpx::{WhpxBackend, WhpxGuestMode},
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
    use bruh_cpu::{
        Backend,
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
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
            Err(err) => {
                eprintln!("Lauf fehlgeschlagen: {err}");
                continue;
            }
        };
        for e in &events {
            println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e));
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
}

#[cfg(not(windows))]
fn run_machine_smoke() {
    println!("Machine-Smoke nur unter Windows verfügbar.");
}

#[cfg(windows)]
fn run_xex_homebrew_poc() {
    use bruh_cpu::{Backend, machine::Machine, whpx::WhpxBackend};

    // Tiny flat32 payload: print "XEX!\n" to debugcon (port 0xE9) then HLT.
    let payload: &[u8] = &[
        0xB0, b'X', 0xE6, 0xE9, 0xB0, b'E', 0xE6, 0xE9, 0xB0, b'X', 0xE6, 0xE9, 0xB0, b'!', 0xE6,
        0xE9, 0xB0, b'\n', 0xE6, 0xE9, 0xF4,
    ];
    let image_base: u32 = 0x0010_0000;
    let entry_offset: u32 = 0x200; // payload starts at header_size
    let xex = bruh_loader::make_synthetic_unencrypted_xex2_poc(payload, image_base, entry_offset);
    let img = match bruh_loader::load_unencrypted_xex2_poc(&xex) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("XEX2-POC-Laderfehler: {e}");
            return;
        }
    };
    let (load_addr, entry) = match bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("XEX2-POC-Mappingfehler: {e}");
            return;
        }
    };
    let (image, reloc_count) = match bruh_loader::relocate_xex2_poc_image(&img, load_addr) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("XEX2-POC-Relocfehler: {e}");
            return;
        }
    };
    let boot_plan = bruh_loader::build_boot_plan(
        bruh_loader::PackageFormat::Xex,
        &xex,
        "synthetic-xex2-poc.xex",
    );
    let import_stubs = boot_plan.import_stub_resolutions();

    let mut cpu = match WhpxBackend::new_with_mode(bruh_cpu::whpx::WhpxGuestMode::Flat32Mmio) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfuegbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);
    if let Err(err) = cpu.write_guest(load_addr, &image) {
        eprintln!("XEX2-POC Image-Write fehlgeschlagen: {err}");
        return;
    }
    if let Err(err) = cpu.write_reg_u64(0x0000_0010, entry) {
        eprintln!("RIP setzen fehlgeschlagen: {err}");
        return;
    }

    let mounts = default_run_mounts();
    let (devs, bus) = setup_flat32_guest(&mut cpu, &mounts, image.len() as u64, entry);
    let debugcon = devs.debugcon;
    let present = devs.present;
    let gpu_mmio = devs.gpu_mmio;
    let _debug = devs.debug;
    let syscall = devs.syscall;

    {
        let mut dev = syscall.borrow_mut();
        dev.kernel.boot_info.image_base = load_addr;
        dev.kernel.boot_info.image_size = image.len() as u64;
        dev.kernel.boot_info.entry = entry;
        dev.kernel.boot_info.title_id = 0; // XEX2-POC hat keine echte TitleId
        dev.kernel.seed_import_stubs_from_names(&boot_plan.imports);
        println!(
            "xex2-poc: seeded_import_stubs={}",
            dev.kernel.import_stubs.len()
        );
        let _aspace = dev.kernel.create_address_space("xex2-poc-aspace");
        let _thread =
            dev.kernel
                .objects
                .insert(bruh_hv::KernelObject::Thread(bruh_hv::ThreadObject {
                    name: "xex2-poc-main".into(),
                    entry: bruh_core::GuestVirt(entry),
                    stack: bruh_core::GuestVirt(0x8000),
                    suspended: false,
                    exited: None,
                    running: true,
                    wait_ticks_remaining: 0,
                }));
    }

    let mut machine = Machine::new(cpu, bus);
    setup_default_scanout(&present);
    let mut gpu = bruh_gpu::SoftwareGpu::new(64, 64);
    let run_res = match run_flat32_loop(&mut machine, &gpu_mmio, &present, &mut gpu, 200_000) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("{err}");
            return;
        }
    };

    let bytes = debugcon.borrow().bytes.clone();
    let text = String::from_utf8_lossy(&bytes).to_string();
    println!(
        "xex2-poc: load_addr=0x{load_addr:x} entry=0x{entry:x} image_size={} relocs={}",
        image.len(),
        reloc_count
    );
    println!(
        "xex2-poc: pe_reloc_rva=0x{:x} pe_reloc_size=0x{:x} pe_format=0x{:x}",
        boot_plan.pe_reloc_rva,
        boot_plan.pe_reloc_size,
        boot_plan.pe_format.unwrap_or(0)
    );
    println!(
        "xex2-poc: import_stubs={} (known={}, unknown={})",
        import_stubs.len(),
        import_stubs.iter().filter(|s| s.status == "stub").count(),
        import_stubs.iter().filter(|s| s.status != "stub").count()
    );
    for s in &import_stubs {
        println!(
            "xex2-poc: import_stub name={} status={} ordinal={} hash=0x{:08x}",
            s.name, s.status, s.ordinal, s.name_hash
        );
    }
    println!("debugcon bytes: {:?}", bytes);
    println!("debugcon text: {}", text.escape_debug());
    for e in &run_res.events {
        println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e));
    }
    println!("rip=0x{:x}", machine.instruction_pointer().0);
    let dev = syscall.borrow();
    println!(
        "xex2-poc: syscall_trace_count={}",
        dev.kernel.syscall_trace.len()
    );
    println!(
        "xex2-poc: import_stub_calls={}",
        dev.kernel.import_stub_calls.len()
    );
    for c in &dev.kernel.import_stub_calls {
        println!("xex2-poc: import_stub_call index={} thread={}", c.0, c.1);
    }
}

#[cfg(windows)]
fn run_guest(name: &str) {
    use bruh_cpu::{Backend, machine::Machine, whpx::WhpxBackend};

    let Some(mode) = parse_whpx_guest_mode(name) else {
        eprintln!(
            "Unbekannter Gast: {name} (erwartet: debugcall|debugcall-abi|debugcall-arg|framebuffer|framebuffer-padded|framebuffer-bad-pitch|framebuffer-readback|syscall-smoke|kernel-hello|homebrew-kernel-demo|phase5-demo|gpu-mmio|bootinfo-smoke|mountinfo-smoke|mmio|io|long64-mmio)"
        );
        return;
    };

    let mut cpu = match WhpxBackend::new_with_mode(mode) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);

    // BootInfo v2 (POC) + Default-Mount-Tabelle (vereinheitlichter Run-Pfad).
    let demo_dir = std::env::temp_dir().join("bruh_homebrew_kernel_demo_cli");
    let mut owned_mounts: Vec<(String, String, String, u16)> = Vec::new();
    let mounts: Vec<(&str, &str, &str, u16)> = if matches!(
        mode,
        bruh_cpu::whpx::WhpxGuestMode::Flat32HomebrewKernelDemo
    ) {
        let _ = std::fs::create_dir_all(&demo_dir);
        let _ = std::fs::write(demo_dir.join("hello.txt"), b"HELLO");
        owned_mounts.push((
            "host-dir".to_string(),
            demo_dir.to_string_lossy().to_string(),
            "/host".to_string(),
            1,
        ));
        owned_mounts.push((
            "host-file".to_string(),
            "<guest>".to_string(),
            "/homebrew/image".to_string(),
            1,
        ));
        owned_mounts
            .iter()
            .map(|(a, b, c, d)| (a.as_str(), b.as_str(), c.as_str(), *d))
            .collect()
    } else {
        default_run_mounts()
            .iter()
            .map(|(a, b, c, d)| (*a, *b, *c, *d))
            .collect()
    };
    let (devs, bus) = setup_flat32_guest(&mut cpu, &mounts, 0, 0x7000);
    let debug = devs.debug;
    let debugcon = devs.debugcon;
    let present = devs.present;
    let gpu_mmio = devs.gpu_mmio;
    let _syscall = devs.syscall;

    let mut machine = Machine::new(cpu, bus);
    // Vereinheitlichter Run-Pfad: Step-Loop + Mid-Run GPU-Doorbell-Service.
    setup_default_scanout(&present);
    let mut gpu = bruh_gpu::SoftwareGpu::new(64, 64);
    let run_res = match run_flat32_loop(&mut machine, &gpu_mmio, &present, &mut gpu, 200_000) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("{err}");
            return;
        }
    };
    let events = run_res.events;
    let gpu_events = run_res.gpu_events;
    let gpu_frames = run_res.gpu_frames;
    for e in &events {
        println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e));
    }
    if !gpu_events.is_empty() || gpu_frames > 0 {
        let g = gpu_mmio.borrow();
        println!(
            "gpu-events: count={} frames={} executed_cmds={} last_error={}",
            gpu_events.len(),
            gpu_frames,
            g.executed_cmds,
            g.last_error
        );
    }
    println!("debug-port writes: {:?}", debug.borrow().writes);
    println!("present writes: {}", present.borrow().writes.len());
    println!("debugcon bytes: {:?}", debugcon.borrow().bytes);
    println!("rip=0x{:x}", machine.cpu.instruction_pointer().0);

    let dump_scanout = {
        let p = present.borrow();
        for ev in &p.events {
            println!(
                "present-event: count={} gpa=0x{:x} {}x{} pitch={}",
                ev.present_count, ev.scanout_gpa, ev.width, ev.height, ev.pitch_bytes
            );
        }
        // Bevorzuge den letzten vom Gast ausgelösten Present-Event.
        p.events.last().copied().or_else(|| {
            if p.has_scanout() && !p.writes.is_empty() {
                Some(p.snapshot_event())
            } else {
                None
            }
        })
    };

    if let Some(ev) = dump_scanout {
        use bruh_gpu::Scanout;
        use bruh_gpu::framebuffer::Framebuffer;
        let pitch = if ev.pitch_bytes > 0 {
            ev.pitch_bytes
        } else {
            ev.width.saturating_mul(4)
        };
        let mut scanout = Scanout::rgba8(
            bruh_core::GuestPhys::new(ev.scanout_gpa),
            ev.width,
            ev.height,
        );
        scanout.pitch_bytes = pitch;
        let bytes = machine
            .cpu
            .read_guest(ev.scanout_gpa, scanout.byte_len())
            .expect("Framebuffer lesbar");
        match Framebuffer::from_scanout(scanout, bytes) {
            Ok(fb) => {
                let path = std::env::current_dir()
                    .unwrap_or_else(|_| ".".into())
                    .join("bruh_framebuffer.ppm");
                fb.write_ppm(&path).expect("PPM schreiben");
                println!(
                    "Framebuffer geschrieben: {} ({}x{} pitch={} @ 0x{:x})",
                    path.display(),
                    ev.width,
                    ev.height,
                    scanout.pitch_bytes,
                    ev.scanout_gpa
                );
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
    use std::net::TcpListener;

    use bruh_cpu::{Backend, gdbstub, machine::Machine, whpx::WhpxBackend};

    let Some(mode) = parse_whpx_guest_mode(guest) else {
        eprintln!("Unbekannter Gast: {guest}");
        return;
    };

    let mut cpu = match WhpxBackend::new_with_mode(mode) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);

    // BootInfo v2 (POC) + Default-Mount-Tabelle (vereinheitlichter Run-Pfad).
    let demo_dir = std::env::temp_dir().join("bruh_homebrew_kernel_demo_cli");
    let mut owned_mounts: Vec<(String, String, String, u16)> = Vec::new();
    let mounts: Vec<(&str, &str, &str, u16)> = if matches!(
        mode,
        bruh_cpu::whpx::WhpxGuestMode::Flat32HomebrewKernelDemo
    ) {
        let _ = std::fs::create_dir_all(&demo_dir);
        let _ = std::fs::write(demo_dir.join("hello.txt"), b"HELLO");
        owned_mounts.push((
            "host-dir".to_string(),
            demo_dir.to_string_lossy().to_string(),
            "/host".to_string(),
            1,
        ));
        owned_mounts.push((
            "host-file".to_string(),
            "<guest>".to_string(),
            "/homebrew/image".to_string(),
            1,
        ));
        owned_mounts
            .iter()
            .map(|(a, b, c, d)| (a.as_str(), b.as_str(), c.as_str(), *d))
            .collect()
    } else {
        default_run_mounts()
            .iter()
            .map(|(a, b, c, d)| (*a, *b, *c, *d))
            .collect()
    };
    let (devs, bus) = setup_flat32_guest(&mut cpu, &mounts, 0, 0x7000);
    let debug = devs.debug;
    let debugcon = devs.debugcon;
    let present = devs.present;
    let _gpu_mmio = devs.gpu_mmio;
    let syscall = devs.syscall;
    let mut machine = Machine::new(cpu, bus);
    setup_default_scanout(&present);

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
    let exit = syscall.borrow().kernel.last_exit_code;
    if let Some(code) = exit {
        println!("kernel.exit_code={code}");
    }
}
#[cfg(not(windows))]
fn run_gdb(_guest: &str, _addr: &str) {
    println!("GDB-Stub nur unter Windows verfügbar.");
}

#[cfg(windows)]
struct Flat32Devices {
    debug: std::rc::Rc<std::cell::RefCell<bruh_core::bus::DebugPort>>,
    debugcon: std::rc::Rc<std::cell::RefCell<bruh_core::bus::DebugCon>>,
    present: std::rc::Rc<std::cell::RefCell<bruh_core::bus::PresentMmio>>,
    gpu_mmio: std::rc::Rc<std::cell::RefCell<bruh_core::bus::GpuPocMmio>>,
    syscall: std::rc::Rc<std::cell::RefCell<bruh_hv::SyscallDevice>>,
}

#[cfg(windows)]
fn build_flat32_devices(
    mounts: &[(&str, &str, &str, u16)],
    image_size: u64,
    entry: u64,
) -> (Flat32Devices, bruh_core::bus::Bus) {
    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let gpu_mmio = Rc::new(RefCell::new(bruh_core::bus::GpuPocMmio::default()));
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new({
        let mut k = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000)
            .expect("kernel state");
        k.boot_info = bruh_hv::syscall::BootInfo {
            image_base: 0x7000,
            image_size,
            entry,
            mount_table_gpa: 0x6100,
            mount_count: mounts.len() as u64,
            mount_entry_size: 64,
            title_id: 0,
            import_count: 0,
        };
        for (kind, src, tgt, flags) in mounts {
            let mi = bruh_hv::MountInfo {
                kind: (*kind).to_string(),
                source: (*src).to_string(),
                target: (*tgt).to_string(),
                read_only: (*flags & 1) != 0,
                requires_key: (*flags & 2) != 0,
            };
            let files = if mi.requires_key {
                Vec::new()
            } else {
                collect_mount_files(&mi.kind, &mi.source)
            };
            k.mounts.push(mi.clone());
            k.mount_files.push(files);
            let h = k
                .objects
                .insert(bruh_hv::KernelObject::VfsMount(bruh_hv::VfsMountObject {
                    kind: mi.kind,
                    source: mi.source,
                    target: mi.target,
                    read_only: mi.read_only,
                    requires_key: mi.requires_key,
                }));
            k.mount_handles.push(h);
        }
        k
    })));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    bus.add_mmio(Box::new(gpu_mmio.clone()));
    (
        Flat32Devices {
            debug,
            debugcon,
            present,
            gpu_mmio,
            syscall,
        },
        bus,
    )
}

#[cfg(windows)]
fn setup_default_scanout(present: &std::rc::Rc<std::cell::RefCell<bruh_core::bus::PresentMmio>>) {
    let mut p = present.borrow_mut();
    p.scanout_gpa = 0x8000;
    p.scanout_width = 64;
    p.scanout_height = 64;
    p.scanout_pitch_bytes = 64 * 4;
}

#[cfg(windows)]
fn collect_mount_files(kind: &str, source: &str) -> Vec<bruh_hv::syscall::MountFileInfo> {
    let mut out = Vec::new();
    if kind == "host-file" {
        if let Ok(meta) = std::fs::metadata(source)
            && meta.is_file()
        {
            let name = std::path::Path::new(source)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(source)
                .to_string();
            out.push(bruh_hv::syscall::MountFileInfo {
                name,
                host_path: source.to_string(),
                size: meta.len(),
            });
        }
        return out;
    }
    if kind != "host-dir" {
        return out;
    }
    let root = std::path::PathBuf::from(source);
    let rd = match std::fs::read_dir(&root) {
        Ok(v) => v,
        Err(_) => return out,
    };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if out.len() >= 64 {
            break;
        }
        let p = e.path();
        let meta = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() {
            continue;
        } // no dirs/symlinks in POC listing
        let name = match e.file_name().into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        if name.contains("..") {
            continue;
        }
        out.push(bruh_hv::syscall::MountFileInfo {
            name,
            host_path: p.to_string_lossy().to_string(),
            size: meta.len(),
        });
    }
    out
}

#[cfg(windows)]
fn setup_flat32_guest(
    cpu: &mut bruh_cpu::whpx::WhpxBackend,
    mounts: &[(&str, &str, &str, u16)],
    image_size: u64,
    entry: u64,
) -> (Flat32Devices, bruh_core::bus::Bus) {
    let mount_entry_size: u32 = 64;
    write_bootinfo_v2(
        cpu,
        image_size,
        0x6100,
        mounts.len() as u32,
        mount_entry_size,
    );
    write_mount_table(cpu, mounts, 0x6100, mount_entry_size);
    build_flat32_devices(mounts, image_size, entry)
}

#[cfg(windows)]
struct Flat32RunResult {
    events: Vec<bruh_cpu::trace::TraceEvent>,
    gpu_events: Vec<String>,
    gpu_frames: u32,
}

#[cfg(windows)]
fn run_flat32_loop(
    machine: &mut bruh_cpu::machine::Machine<bruh_cpu::whpx::WhpxBackend>,
    gpu_mmio: &std::rc::Rc<std::cell::RefCell<bruh_core::bus::GpuPocMmio>>,
    present: &std::rc::Rc<std::cell::RefCell<bruh_core::bus::PresentMmio>>,
    gpu: &mut bruh_gpu::SoftwareGpu,
    max_steps: u64,
) -> Result<Flat32RunResult, String> {
    let mut events: Vec<bruh_cpu::trace::TraceEvent> = Vec::new();
    let mut gpu_events: Vec<String> = Vec::new();
    let mut gpu_frames: u32 = 0;
    for step in 0..max_steps {
        let reason = machine
            .step()
            .map_err(|e| format!("Lauf fehlgeschlagen: {e}"))?;
        let done = matches!(
            reason,
            bruh_cpu::ExitReason::Halted
                | bruh_cpu::ExitReason::BudgetExhausted
                | bruh_cpu::ExitReason::Unknown(_)
        );
        events.push(bruh_cpu::trace::TraceEvent {
            step,
            reason,
            snapshot: None,
        });
        service_gpu_pending(
            machine,
            gpu_mmio,
            present,
            gpu,
            &mut gpu_frames,
            &mut gpu_events,
        );
        if done {
            break;
        }
    }
    Ok(Flat32RunResult {
        events,
        gpu_events,
        gpu_frames,
    })
}

#[cfg(windows)]
fn parse_whpx_guest_mode(name: &str) -> Option<bruh_cpu::whpx::WhpxGuestMode> {
    use bruh_cpu::whpx::WhpxGuestMode;
    Some(match name {
        "debugcall" => WhpxGuestMode::Flat32DebugCall,
        "debugcall-abi" => WhpxGuestMode::Flat32DebugCallAbi,
        "debugcall-arg" => WhpxGuestMode::Flat32DebugCallArg,
        "framebuffer" => WhpxGuestMode::Flat32Framebuffer,
        "framebuffer-padded" => WhpxGuestMode::Flat32FramebufferPadded,
        "framebuffer-bad-pitch" => WhpxGuestMode::Flat32FramebufferBadPitch,
        "framebuffer-readback" => WhpxGuestMode::Flat32FramebufferReadback,
        "syscall-smoke" => WhpxGuestMode::Flat32SyscallSmoke,
        "homebrew-kernel-demo" => WhpxGuestMode::Flat32HomebrewKernelDemo,
        "phase5-demo" => WhpxGuestMode::Flat32Phase5Demo,
        "sched-demo" => WhpxGuestMode::Flat32SchedDemo,
        "vfs-list-demo" => WhpxGuestMode::Flat32VfsListDemo,
        "vfs-read-demo" => WhpxGuestMode::Flat32VfsReadDemo,
        "kernel-hello" => WhpxGuestMode::Flat32KernelHello,
        "gpu-mmio" => WhpxGuestMode::Flat32GpuMmio,
        "bootinfo-smoke" => WhpxGuestMode::Flat32BootInfoSmoke,
        "mountinfo-smoke" => WhpxGuestMode::Flat32MountInfoSmoke,
        "mount-syscall-smoke" => WhpxGuestMode::Flat32MountSyscallSmoke,
        "openmount-blocked-smoke" => WhpxGuestMode::Flat32OpenMountBlockedSmoke,
        "mmio" => WhpxGuestMode::Flat32Mmio,
        "io" => WhpxGuestMode::Flat32Io,
        "long64-mmio" => WhpxGuestMode::Long64Mmio,
        _ => return None,
    })
}

#[cfg(windows)]
fn write_bootinfo_v2(
    cpu: &mut bruh_cpu::whpx::WhpxBackend,
    image_size: u64,
    mount_table_gpa: u64,
    mount_count: u32,
    mount_entry_size: u32,
) {
    let mut boot_info = [0u8; 96];
    boot_info[0x00..0x08].copy_from_slice(b"BRUHBOOT");
    boot_info[0x08..0x0C].copy_from_slice(&2u32.to_le_bytes()); // version
    boot_info[0x0C..0x10].copy_from_slice(&0u32.to_le_bytes()); // flags
    boot_info[0x10..0x18].copy_from_slice(&0x7000u64.to_le_bytes()); // image_base
    boot_info[0x18..0x20].copy_from_slice(&image_size.to_le_bytes()); // image_size
    boot_info[0x20..0x28].copy_from_slice(&0x7000u64.to_le_bytes()); // entry
    boot_info[0x28..0x30].copy_from_slice(&0x1000_0000u64.to_le_bytes()); // heap_base
    boot_info[0x30..0x38].copy_from_slice(&0x0001_0000u64.to_le_bytes()); // heap_size
    boot_info[0x38..0x40].copy_from_slice(&mount_table_gpa.to_le_bytes());
    boot_info[0x40..0x48].copy_from_slice(&0x0002_0000u64.to_le_bytes()); // gpu_mmio_base
    boot_info[0x48..0x50].copy_from_slice(&0x0001_0000u64.to_le_bytes()); // fb_mmio_base
    boot_info[0x54..0x58].copy_from_slice(&mount_count.to_le_bytes());
    boot_info[0x58..0x5C].copy_from_slice(&mount_entry_size.to_le_bytes());
    boot_info[0x5C..0x60]
        .copy_from_slice(&(bruh_hv::syscall::KERNEL_ABI_VERSION as u32).to_le_bytes());
    let _ = cpu.write_guest(0x6000, &boot_info);
}

#[cfg(windows)]
fn write_mount_table(
    cpu: &mut bruh_cpu::whpx::WhpxBackend,
    mounts: &[(&str, &str, &str, u16)],
    mount_table_gpa: u64,
    mount_entry_size: u32,
) {
    let mut mt = vec![0u8; mounts.len() * mount_entry_size as usize];
    for (i, (kind, src, tgt, flags)) in mounts.iter().enumerate() {
        let base = i * (mount_entry_size as usize);
        let k = kind.as_bytes();
        let sb = src.as_bytes();
        let tb = tgt.as_bytes();
        let klen = k.len().min(20);
        let slen = sb.len().min(20);
        let tlen = tb.len().min(16);
        mt[base..base + 2].copy_from_slice(&(klen as u16).to_le_bytes());
        mt[base + 2..base + 4].copy_from_slice(&(slen as u16).to_le_bytes());
        mt[base + 4..base + 6].copy_from_slice(&(tlen as u16).to_le_bytes());
        mt[base + 6..base + 8].copy_from_slice(&flags.to_le_bytes());
        mt[base + 8..base + 8 + klen].copy_from_slice(&k[..klen]);
        mt[base + 28..base + 28 + slen].copy_from_slice(&sb[..slen]);
        mt[base + 48..base + 48 + tlen].copy_from_slice(&tb[..tlen]);
    }
    let _ = cpu.write_guest(mount_table_gpa, &mt);
}

#[cfg(windows)]
fn default_run_mounts() -> [(&'static str, &'static str, &'static str, u16); 2] {
    [
        ("host-file", "<guest>", "/homebrew/image", 1),
        ("host-dir", ".", "/host", 1),
    ]
}

#[cfg(windows)]
fn service_gpu_pending(
    machine: &mut bruh_cpu::machine::Machine<bruh_cpu::whpx::WhpxBackend>,
    gpu_mmio: &std::rc::Rc<std::cell::RefCell<bruh_core::bus::GpuPocMmio>>,
    present: &std::rc::Rc<std::cell::RefCell<bruh_core::bus::PresentMmio>>,
    gpu: &mut bruh_gpu::SoftwareGpu,
    gpu_frames: &mut u32,
    gpu_events: &mut Vec<String>,
) {
    let pending = {
        let mut m = gpu_mmio.borrow_mut();
        let p = m.take_pending();
        if p.is_some() {
            m.busy = true;
        }
        p
    };
    if let Some(sub) = pending {
        let mut dwords: Vec<u32> = Vec::new();
        let mut ring_advance: Option<(u32, u32)> = None;
        let read_err = match sub {
            bruh_core::bus::GpuPocSubmission::Linear { gpa, len_dwords } => {
                match machine.cpu().read_guest(gpa, (len_dwords as usize) * 4) {
                    Ok(bytes_buf) => {
                        let (chunks, _rem) = bytes_buf.as_chunks::<4>();
                        for c in chunks {
                            dwords.push(u32::from_le_bytes(*c));
                        }
                        None
                    }
                    Err(err) => Some(format!("read_guest failed: {err}")),
                }
            }
            bruh_core::bus::GpuPocSubmission::Ring {
                gpa,
                size_dwords,
                read_ptr,
                write_ptr,
            } => {
                if size_dwords == 0 {
                    Some("ring size 0".to_string())
                } else {
                    let size = size_dwords;
                    let is_pow2 = size.is_power_of_two();
                    let mut err_out: Option<String> = None;
                    let mut new_rp = read_ptr;
                    if is_pow2 {
                        let mask = size - 1;
                        let available = write_ptr.wrapping_sub(read_ptr);
                        if available > size {
                            err_out =
                                Some(format!("ring overrun: available={available} size={size}"));
                        } else {
                            for i in 0..available {
                                let slot = read_ptr.wrapping_add(i) & mask;
                                let addr = gpa + (slot as u64) * 4;
                                match machine.cpu().read_guest(addr, 4) {
                                    Ok(b) => {
                                        dwords.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                                    }
                                    Err(err) => {
                                        err_out = Some(format!("read_guest failed: {err}"));
                                        break;
                                    }
                                }
                            }
                            if err_out.is_none() {
                                new_rp = read_ptr.wrapping_add(available);
                            }
                        }
                    } else {
                        // Legacy/non-power-of-two: modulo indices (kompatibel)
                        let mut rp = read_ptr % size;
                        let wp = write_ptr % size;
                        let available = if wp >= rp { wp - rp } else { size - rp + wp };
                        let mut guard = 0u32;
                        while guard < available && guard < size {
                            let addr = gpa + (rp as u64) * 4;
                            match machine.cpu().read_guest(addr, 4) {
                                Ok(b) => dwords.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                                Err(err) => {
                                    err_out = Some(format!("read_guest failed: {err}"));
                                    break;
                                }
                            }
                            rp = (rp + 1) % size;
                            guard += 1;
                        }
                        if err_out.is_none() {
                            new_rp = rp;
                        }
                    }
                    ring_advance = Some((size, new_rp));
                    err_out
                }
            }
        };
        if let Some(err) = read_err {
            let mut m = gpu_mmio.borrow_mut();
            m.last_error = if err.starts_with("ring overrun") {
                3
            } else {
                2
            };
            m.busy = false;
            let kind = if err.starts_with("ring overrun") {
                "ring_overrun"
            } else {
                "read_error"
            };
            gpu_events.push(format!(
                "{{\"type\":\"{}\",\"error\":\"{}\"}}",
                kind,
                err.replace('"', "'")
            ));
            eprintln!("gpu-poc read error: {err}");
        } else if !dwords.is_empty() {
            let mode = if ring_advance.is_some() {
                "ring"
            } else {
                "linear"
            };
            match gpu.execute_buffer(&dwords) {
                Ok(n) => {
                    let mut mmio = gpu_mmio.borrow_mut();
                    mmio.executed_cmds = mmio.executed_cmds.saturating_add(n as u32);
                    mmio.present_count = gpu.present_count as u32;
                    mmio.completed_fence = gpu.completed_fence;
                    mmio.last_error = 0;
                    mmio.busy = false;
                    if let Some((_sz, new_rp)) = ring_advance {
                        mmio.ring_read_ptr = new_rp;
                    }
                    let mmio_snap = (
                        mmio.executed_cmds,
                        mmio.completed_fence,
                        mmio.ring_read_ptr,
                        mmio.ring_write_ptr,
                    );
                    drop(mmio);
                    *gpu_frames = gpu_frames.saturating_add(1);
                    // Unified Present: GPU-Framebuffer -> Guest-Scanout + PresentMmio-Event
                    let (scanout_gpa, scanout_w, scanout_h, _scanout_pitch) = {
                        let p = present.borrow();
                        (
                            p.scanout_gpa,
                            p.scanout_width,
                            p.scanout_height,
                            p.scanout_pitch_bytes,
                        )
                    };
                    let mut present_count_out = None;
                    if scanout_w > 0 && scanout_h > 0 {
                        let _ = machine
                            .cpu_mut()
                            .write_guest(scanout_gpa, &gpu.framebuffer.pixels);
                        let mut p = present.borrow_mut();
                        p.present_count = p.present_count.saturating_add(1);
                        let ev = p.snapshot_event();
                        p.events.push(ev);
                        present_count_out = Some(ev.present_count);
                        println!(
                            "present-unified: count={} gpa=0x{:x} {}x{} pitch={}",
                            ev.present_count, ev.scanout_gpa, ev.width, ev.height, ev.pitch_bytes
                        );
                    }
                    gpu_events.push(format!("{{\"type\":\"submit\",\"mode\":\"{}\",\"dwords\":{},\"executed_cmds\":{},\"gpu_presents\":{},\"fence\":{},\"ring_read_ptr\":{},\"ring_write_ptr\":{},\"present_count\":{}}}",
                        mode, dwords.len(), mmio_snap.0, gpu.present_count, mmio_snap.1, mmio_snap.2, mmio_snap.3,
                        present_count_out.map(|v| v.to_string()).unwrap_or_else(|| "null".to_string())));
                    println!(
                        "gpu-poc: executed_cmds={} presents={} (ring={})",
                        n,
                        gpu.present_count,
                        ring_advance.is_some()
                    );
                    let out = std::env::current_dir()
                        .unwrap_or_else(|_| ".".into())
                        .join(format!("bruh_gpu_guest_frame{}.ppm", gpu.present_count));
                    let _ = gpu.framebuffer.write_ppm(&out);
                    let out_last = std::env::current_dir()
                        .unwrap_or_else(|_| ".".into())
                        .join("bruh_gpu_guest.ppm");
                    let _ = gpu.framebuffer.write_ppm(&out_last);
                }
                Err(err) => {
                    let mut m = gpu_mmio.borrow_mut();
                    m.last_error = 1;
                    m.busy = false;
                    gpu_events.push(format!("{{\"type\":\"exec_error\",\"mode\":\"{}\",\"dwords\":{},\"error\":\"{}\"}}", mode, dwords.len(), err.to_string().replace('"',"'")));
                    eprintln!("gpu-poc command error: {err}");
                }
            }
        } else if let Some((_sz, new_rp)) = ring_advance {
            let mut m = gpu_mmio.borrow_mut();
            m.ring_read_ptr = new_rp;
            m.busy = false;
            gpu_events.push(format!("{{\"type\":\"noop\",\"mode\":\"ring\",\"dwords\":0,\"ring_read_ptr\":{},\"ring_write_ptr\":{}}}", m.ring_read_ptr, m.ring_write_ptr));
        } else {
            gpu_mmio.borrow_mut().busy = false;
            gpu_events.push("{\"type\":\"noop\",\"mode\":\"linear\",\"dwords\":0}".to_string());
        }
    }
}

#[cfg(windows)]
fn run_boot_raw(path: &str, trace_out: Option<&str>, report_out: Option<&str>) {
    use bruh_cpu::{
        Backend,
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };

    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("Datei nicht lesbar ({path}): {err}");
            return;
        }
    };
    let (pkg, _hdr, _summary) = match bruh_loader::inspect_detailed(Path::new(path)) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("Inspect-Fehler: {err}");
            return;
        }
    };
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if pkg.format != bruh_loader::PackageFormat::RawHomebrew || !(ext == "bin" || ext == "elf") {
        eprintln!(
            "boot-run unterstützt aktuell nur RawHomebrew .bin/.elf (kein XEX/XVC-Execute). Format={:?} ext={}",
            pkg.format, ext
        );
        return;
    }

    let mut cpu = match WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Mmio) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            return;
        }
    };
    cpu.set_auto_handle(false);

    let entry: u64 = if ext == "bin" {
        if bytes.is_empty() || bytes.len() > 0x1000 {
            eprintln!("Raw-Binary zu groß/leer für POC-Lader (max 4096 Bytes).");
            return;
        }
        if let Err(err) = cpu.write_guest(0x7000, &bytes) {
            eprintln!("Laden fehlgeschlagen: {err}");
            return;
        }
        0x7000
    } else {
        let plan = match bruh_loader::parse_elf_load_plan(&bytes) {
            Ok(p) => p,
            Err(err) => {
                eprintln!("ELF-Load-Plan Fehler: {err}");
                return;
            }
        };
        let e = match plan.entry {
            Some(v) => v,
            None => {
                eprintln!("ELF ohne Entry");
                return;
            }
        };
        if e >= 0x1_0000 {
            eprintln!("Entry 0x{e:x} außerhalb des POC-RAM-Fensters (64KB)");
            return;
        }
        if plan.segments.is_empty() {
            eprintln!("ELF ohne PT_LOAD-Segmente");
            return;
        }
        for seg in &plan.segments {
            let start = seg.vaddr;
            let end = start.saturating_add(seg.mem_size);
            if end > 0x1_0000 {
                eprintln!(
                    "Segment außerhalb POC-RAM: vaddr=0x{start:x} memsz=0x{:x}",
                    seg.mem_size
                );
                return;
            }
            if seg.file_size > seg.mem_size {
                eprintln!("Segment filesz>memsz");
                return;
            }
            let fstart = seg.file_offset as usize;
            let fend = fstart.saturating_add(seg.file_size as usize);
            let src = match bytes.get(fstart..fend) {
                Some(s) => s,
                None => {
                    eprintln!("Segment außerhalb Datei");
                    return;
                }
            };
            if let Err(err) = cpu.write_guest(start, src) {
                eprintln!("Segment-Laden fehlgeschlagen: {err}");
                return;
            }
            if seg.mem_size > seg.file_size {
                let zeros = vec![0u8; (seg.mem_size - seg.file_size) as usize];
                if let Err(err) = cpu.write_guest(start + seg.file_size, &zeros) {
                    eprintln!("BSS-Zero fehlgeschlagen: {err}");
                    return;
                }
            }
            println!(
                "Loaded PT_LOAD vaddr=0x{start:x} filesz=0x{:x} memsz=0x{:x}",
                seg.file_size, seg.mem_size
            );
        }
        e
    };

    let source_name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("<image>");
    let boot_plan = bruh_loader::build_boot_plan(pkg.format, &bytes, source_name);
    let mount_plan = boot_plan.mount_plan.clone();
    for m in &mount_plan.mounts {
        let br = if m.requires_key {
            "key_required"
        } else {
            "none"
        };
        println!(
            "Mount: kind={} src={} -> {} ro={} requires_key={} blocked={}",
            m.kind, m.source, m.target, m.read_only, m.requires_key, br
        );
    }
    for b in &boot_plan.blockers {
        println!("Blocker: {b}");
    }

    let mount_specs: Vec<(&str, &str, &str, u16)> = mount_plan
        .mounts
        .iter()
        .map(|m| {
            (
                m.kind.as_str(),
                m.source.as_str(),
                m.target.as_str(),
                (m.read_only as u16) | ((m.requires_key as u16) << 1),
            )
        })
        .collect();
    let (devs, bus) = setup_flat32_guest(&mut cpu, &mount_specs, bytes.len() as u64, entry);
    println!(
        "BootInfo: magic=BRUHBOOT v2 entry=0x{entry:x} image_size={} load_base=0x7000",
        bytes.len()
    );
    println!(
        "BootInfo.mount_table: gpa=0x6100 count={} entry_size=64",
        mount_plan.mounts.len()
    );
    let _debug = devs.debug;
    let debugcon = devs.debugcon;
    let present = devs.present;
    let gpu_mmio = devs.gpu_mmio;
    let syscall = devs.syscall;

    if let Err(err) = cpu.write_reg_u64(0x0000_0010 /*RIP*/, entry) {
        eprintln!("RIP setzen fehlgeschlagen: {err}");
        return;
    }

    // Boot-Pfad -> Kernel-Objektmodell (POC)
    {
        let mut dev = syscall.borrow_mut();
        let aspace = dev.kernel.create_address_space("boot-aspace");
        let thread =
            dev.kernel
                .objects
                .insert(bruh_hv::KernelObject::Thread(bruh_hv::ThreadObject {
                    name: "boot-main".into(),
                    entry: bruh_core::GuestVirt(entry),
                    stack: bruh_core::GuestVirt(0x8000),
                    suspended: false,
                    exited: None,
                    running: true,
                    wait_ticks_remaining: 0,
                }));
        let mount_handles = dev.kernel.mount_handles.len();
        println!(
            "Kernel: address_space={:?} main_thread={:?} vfs_mounts={}",
            aspace, thread, mount_handles
        );
    }
    let mut machine = Machine::new(cpu, bus);
    // Vereinheitlichter Scanout: GPU-Present schreibt in denselben PresentMmio-Scanout.
    setup_default_scanout(&present);
    let mut gpu = bruh_gpu::SoftwareGpu::new(64, 64);
    let run_res = match run_flat32_loop(&mut machine, &gpu_mmio, &present, &mut gpu, 200_000) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("{err}");
            return;
        }
    };
    let events = run_res.events;
    let gpu_frames = run_res.gpu_frames;
    let gpu_events = run_res.gpu_events;
    if gpu_frames > 0 {
        println!(
            "gpu framebuffer: {}",
            std::env::current_dir()
                .unwrap_or_else(|_| ".".into())
                .join("bruh_gpu_guest.ppm")
                .display()
        );
    }
    if !gpu_events.is_empty() || gpu_frames > 0 {
        let g = gpu_mmio.borrow();
        println!(
            "gpu-events: count={} frames={} executed_cmds={} last_error={}",
            gpu_events.len(),
            gpu_frames,
            g.executed_cmds,
            g.last_error
        );
    }
    // Unified scanout dump (wenn GPU-Present in Guest-Scanout geschrieben wurde)
    let scanout_dump = {
        let p = present.borrow();
        p.events.last().copied()
    };
    if let Some(ev) = scanout_dump {
        let expected = (ev.pitch_bytes as usize) * (ev.height as usize);
        if let Ok(bytes) = machine.cpu().read_guest(ev.scanout_gpa, expected) {
            let scanout = bruh_gpu::Scanout {
                gpa: bruh_core::GuestPhys(ev.scanout_gpa),
                width: ev.width,
                height: ev.height,
                pitch_bytes: ev.pitch_bytes,
            };
            if let Ok(fb) = bruh_gpu::framebuffer::Framebuffer::from_scanout(scanout, bytes) {
                let out = std::env::current_dir()
                    .unwrap_or_else(|_| ".".into())
                    .join("bruh_scanout.ppm");
                if fb.write_ppm(&out).is_ok() {
                    println!("scanout dump: {}", out.display());
                }
            }
        }
    }
    for e in &events {
        println!("{}", bruh_cpu::trace::TraceEvent::to_json_line(e));
    }
    println!("debugcon bytes: {:?}", debugcon.borrow().bytes);
    println!("rip=0x{:x}", machine.instruction_pointer().0);
    let exit = syscall.borrow().kernel.last_exit_code;
    if let Some(code) = exit {
        println!("kernel.exit_code={code}");
    }
    if let Some(out) = trace_out {
        let jsonl = bruh_cpu::trace::to_jsonl(&events);
        if let Err(err) = std::fs::write(out, jsonl) {
            eprintln!("Trace nicht geschrieben ({out}): {err}");
        } else {
            println!("trace: {out}");
        }
    }
    if let Some(out) = report_out {
        let exit_code = syscall
            .borrow()
            .kernel
            .last_exit_code
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into());
        let halted = events
            .last()
            .map(|e| matches!(e.reason, bruh_cpu::ExitReason::Halted))
            .unwrap_or(false);
        let key_status = match pkg.key_source {
            bruh_loader::KeySource::Missing => "missing",
            bruh_loader::KeySource::UserProvided => "user_provided",
            bruh_loader::KeySource::NotRequired => "not_required",
        };
        let jstr = |s: &str| {
            format!(
                "\"{}\"",
                s.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
            )
        };
        let blockers_json = {
            let mut o = String::from("[");
            for (i, b) in boot_plan.blockers.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str(&jstr(b));
            }
            o.push(']');
            o
        };
        let notes_json = {
            let mut o = String::from("[");
            for (i, n) in boot_plan.notes.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str(&jstr(n));
            }
            o.push(']');
            o
        };
        let mounts_json = {
            let mut o = String::from("[");
            for (i, m) in mount_plan.mounts.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                let blocked_reason = if m.requires_key {
                    "key_required"
                } else {
                    "none"
                };
                o.push_str(&format!("{{\"kind\":{},\"source\":{},\"target\":{},\"read_only\":{},\"requires_key\":{},\"blocked_reason\":{}}}",
                    jstr(&m.kind), jstr(&m.source), jstr(&m.target), m.read_only, m.requires_key, jstr(blocked_reason)));
            }
            o.push(']');
            o
        };
        let (
            gpu_completed_fence,
            gpu_doorbells,
            gpu_last_error,
            gpu_executed_cmds,
            gpu_ring_read_ptr,
            gpu_ring_write_ptr,
        ) = {
            let g = gpu_mmio.borrow();
            (
                g.completed_fence,
                g.doorbell_count,
                g.last_error,
                g.executed_cmds,
                g.ring_read_ptr,
                g.ring_write_ptr,
            )
        };
        let (kernel_mount_count, kernel_abi_version) = {
            let k = &syscall.borrow().kernel;
            (k.mounts.len(), bruh_hv::syscall::KERNEL_ABI_VERSION)
        };
        let gpu_events_json = format!("[{}]", gpu_events.join(","));
        let mut diag_blockers: Vec<String> = boot_plan.blockers.clone();
        if key_status != "not_required" && key_status != "present" {
            diag_blockers.push(format!("key_status:{key_status}"));
        }
        for m in &mount_plan.mounts {
            if m.requires_key {
                diag_blockers.push(format!("mount_requires_key:{}", m.target));
            }
        }
        if gpu_last_error != 0 {
            diag_blockers.push(format!("gpu_last_error:{gpu_last_error}"));
        }
        if !halted {
            diag_blockers.push("guest_not_halted".to_string());
        }
        diag_blockers.sort();
        diag_blockers.dedup();
        let gpu_error_name = gpu_error_name(gpu_last_error);
        let blocked_mounts = mount_plan.mounts.iter().filter(|m| m.requires_key).count();
        let status = if diag_blockers.is_empty() {
            "ok_poc"
        } else {
            "blocked_or_incomplete"
        };
        let next_legal_step = boot_next_legal_step(
            key_status,
            blocked_mounts,
            !boot_plan.blockers.is_empty(),
            gpu_last_error,
            halted,
        )
        .to_string();
        let diag_blockers_json = {
            let mut o = String::from("[");
            for (i, b) in diag_blockers.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str(&jstr(b));
            }
            o.push(']');
            o
        };
        let readable_file_count = {
            let k = &syscall.borrow().kernel;
            k.mount_files.iter().map(|v| v.len()).sum::<usize>()
        };
        let summary_json = format!(
            "{{\"status\":{},\"halted\":{},\"gpu_presents\":{},\"gpu_last_error\":{},\"gpu_error_name\":{},\"gpu_event_count\":{},\"blocked_mounts\":{},\"readable_file_count\":{},\"blocker_count\":{},\"next_legal_step\":{}}}",
            jstr(status),
            halted,
            gpu.present_count,
            gpu_last_error,
            jstr(gpu_error_name),
            gpu_events.len(),
            blocked_mounts,
            readable_file_count,
            diag_blockers.len(),
            jstr(&next_legal_step)
        );
        let report = BootReportV1 {
            image: &path.replace('\\', "/"),
            format: &format!("{:?}", pkg.format),
            key_status,
            entry,
            image_size: bytes.len(),
            halted,
            exit_code_json: &exit_code,
            gpu_presents: gpu.present_count,
            gpu_completed_fence,
            gpu_doorbells,
            gpu_last_error,
            gpu_error_name,
            gpu_executed_cmds,
            gpu_ring_read_ptr,
            gpu_ring_write_ptr,
            kernel_abi_version,
            kernel_mount_count,
            mount_count: mount_plan.mounts.len(),
            blocked_mounts,
            readable_file_count,
            events_len: events.len(),
            blockers_json: &blockers_json,
            diagnostic_blockers_json: &diag_blockers_json,
            mounts_json: &mounts_json,
            gpu_events_json: &gpu_events_json,
            notes_json: &notes_json,
            summary_json: &summary_json,
        }
        .to_json();
        if let Err(err) = std::fs::write(out, &report) {
            eprintln!("Boot-Report nicht geschrieben ({out}): {err}");
        } else {
            println!("boot-report: {out}");
            println!(
                "diagnose: status={status} blockers={} gpu_events={} next={}",
                diag_blockers.len(),
                gpu_events.len(),
                next_legal_step
            );
        }
    }
}

fn gpu_error_name(code: u32) -> &'static str {
    match code {
        0 => "none",
        1 => "exec_error",
        2 => "read_error",
        3 => "ring_overrun",
        _ => "unknown",
    }
}

fn boot_next_legal_step(
    key_status: &str,
    blocked_mounts: usize,
    has_boot_blockers: bool,
    gpu_last_error: u32,
    halted: bool,
) -> &'static str {
    if key_status == "missing" || blocked_mounts > 0 {
        "Eigenen legalen Key/Asset ausserhalb des Repos bereitstellen (kein Bypass)."
    } else if has_boot_blockers {
        "Blocker in inspect/bootplan pruefen; nur legal beschaffte Inputs nutzen."
    } else if gpu_last_error != 0 {
        "GPU-Submission/Ring/PM4 pruefen (Trace/Report) und POC-Pfad debuggen."
    } else if !halted {
        "Gast-Ausfuehrung debuggen (Trace/GDB) bis Halt/Exit erreicht ist."
    } else {
        "POC lief. Naechster Schritt: mehr ABI/VFS/GPU-Events stabilisieren (legal/clean)."
    }
}

struct BootReportV1<'a> {
    image: &'a str,
    format: &'a str,
    key_status: &'a str,
    entry: u64,
    image_size: usize,
    halted: bool,
    exit_code_json: &'a str, // number or null
    gpu_presents: u64,
    gpu_completed_fence: u32,
    gpu_doorbells: u32,
    gpu_last_error: u32,
    gpu_error_name: &'a str,
    gpu_executed_cmds: u32,
    gpu_ring_read_ptr: u32,
    gpu_ring_write_ptr: u32,
    kernel_abi_version: u64,
    kernel_mount_count: usize,
    mount_count: usize,
    blocked_mounts: usize,
    readable_file_count: usize,
    events_len: usize,
    blockers_json: &'a str,
    diagnostic_blockers_json: &'a str,
    mounts_json: &'a str,
    gpu_events_json: &'a str,
    notes_json: &'a str,
    summary_json: &'a str,
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

impl BootReportV1<'_> {
    fn to_json(&self) -> String {
        format!(
            "{{\"report_version\":1,\"report_kind\":\"boot-run\",\"image\":\"{}\",\"format\":\"{}\",\"key_status\":\"{}\",\"entry\":\"0x{:x}\",\"image_size\":{},\"halted\":{},\"exit_code\":{},\"gpu_presents\":{},\"gpu_completed_fence\":{},\"gpu_doorbells\":{},\"gpu_last_error\":{},\"gpu_error_name\":\"{}\",\"gpu_executed_cmds\":{},\"gpu_ring_read_ptr\":{},\"gpu_ring_write_ptr\":{},\"kernel_abi_version\":{},\"kernel_mount_count\":{},\"mount_count\":{},\"blocked_mounts\":{},\"readable_file_count\":{},\"events\":{},\"blockers\":{},\"diagnostic_blockers\":{},\"mounts\":{},\"gpu_events\":{},\"notes\":{},\"summary\":{}}}\n",
            json_escape(self.image),
            json_escape(self.format),
            json_escape(self.key_status),
            self.entry,
            self.image_size,
            self.halted,
            self.exit_code_json,
            self.gpu_presents,
            self.gpu_completed_fence,
            self.gpu_doorbells,
            self.gpu_last_error,
            json_escape(self.gpu_error_name),
            self.gpu_executed_cmds,
            self.gpu_ring_read_ptr,
            self.gpu_ring_write_ptr,
            self.kernel_abi_version,
            self.kernel_mount_count,
            self.mount_count,
            self.blocked_mounts,
            self.readable_file_count,
            self.events_len,
            self.blockers_json,
            self.diagnostic_blockers_json,
            self.mounts_json,
            self.gpu_events_json,
            self.notes_json,
            self.summary_json
        )
    }
}

fn validate_boot_report_v1(s: &str) -> Vec<String> {
    let required = [
        "\"report_version\":1",
        "\"report_kind\":\"boot-run\"",
        "\"image\":\"",
        "\"format\":\"",
        "\"key_status\":\"",
        "\"entry\":\"",
        "\"halted\":",
        "\"gpu_last_error\":",
        "\"gpu_error_name\":\"",
        "\"diagnostic_blockers\":[",
        "\"gpu_events\":[",
        "\"readable_file_count\":0",
        "\"summary\":{",
        "\"status\":\"",
        "\"next_legal_step\":\"",
    ];
    let mut missing = Vec::new();
    for k in required {
        if !s.contains(k) {
            missing.push(k.to_string());
        }
    }
    if !(s.trim_end().ends_with('}')) {
        missing.push("json_object_end".into());
    }
    missing
}

fn make_poc_elf64(vaddr: u64, code: &[u8]) -> Vec<u8> {
    let ehsz: u16 = 64;
    let phsz: u16 = 56;
    let phoff: u64 = ehsz as u64;
    let code_off: u64 = ehsz as u64 + phsz as u64;
    let mut out = vec![0u8; (code_off as usize) + code.len()];
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2;
    out[5] = 1;
    out[6] = 1;
    out[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    out[18..20].copy_from_slice(&62u16.to_le_bytes()); // x86-64
    out[20..24].copy_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
    out[24..32].copy_from_slice(&vaddr.to_le_bytes()); // entry
    out[32..40].copy_from_slice(&phoff.to_le_bytes()); // phoff
    out[52..54].copy_from_slice(&ehsz.to_le_bytes());
    out[54..56].copy_from_slice(&phsz.to_le_bytes());
    out[56..58].copy_from_slice(&1u16.to_le_bytes()); // phnum
    // PT_LOAD
    let p = phoff as usize;
    out[p..p + 4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    out[p + 4..p + 8].copy_from_slice(&5u32.to_le_bytes()); // R|X
    out[p + 8..p + 16].copy_from_slice(&code_off.to_le_bytes());
    out[p + 16..p + 24].copy_from_slice(&vaddr.to_le_bytes());
    out[p + 24..p + 32].copy_from_slice(&vaddr.to_le_bytes());
    out[p + 32..p + 40].copy_from_slice(&(code.len() as u64).to_le_bytes()); // filesz
    out[p + 40..p + 48].copy_from_slice(&(code.len() as u64).to_le_bytes()); // memsz
    out[p + 48..p + 56].copy_from_slice(&0x1000u64.to_le_bytes()); // align
    out[code_off as usize..].copy_from_slice(code);
    out
}

fn run_doctor() {
    println!("Bruh doctor (v{VERSION})");
    println!("os: {} {}", env::consts::OS, env::consts::ARCH);
    println!(
        "workspace: {}",
        env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".into())
    );

    #[cfg(windows)]
    {
        match bruh_cpu::whpx::probe() {
            Ok(()) => println!("whpx: ok (winhvplatform.dll geladen, HypervisorPresent=1)"),
            Err(err) => {
                println!("whpx: nicht verfügbar ({err})");
                println!("  hint: Windows-Feature \"Windows-Hypervisor-Plattform\" aktivieren");
                println!("  hint: Hyper-V / Virtual Machine Platform je nach Setup prüfen");
                println!("  hint: danach Neustart und `bruh doctor` erneut ausführen");
            }
        }
        println!("kvm: n/a (Windows-Host)");
    }

    #[cfg(not(windows))]
    {
        println!("whpx: n/a (nicht-Windows-Host)");
        let kvm = std::path::Path::new("/dev/kvm");
        if kvm.exists() {
            println!("kvm: /dev/kvm vorhanden");
        } else {
            println!("kvm: /dev/kvm nicht gefunden");
            println!("  hint: KVM aktivieren und Nutzerrechte für /dev/kvm prüfen");
        }
    }

    let compat = std::path::Path::new("compat/titles.tsv");
    println!(
        "compat/titles.tsv: {}",
        if compat.exists() { "ok" } else { "fehlt" }
    );
    let docs_plan = std::path::Path::new("docs/plan.md");
    println!(
        "docs/plan.md: {}",
        if docs_plan.exists() { "ok" } else { "fehlt" }
    );

    let vault = bruh_loader::KeyVault::from_env();
    for ev in vault.audit_all() {
        println!(
            "key[{}]: status={} source={} path={} size={}",
            ev.purpose,
            ev.status,
            ev.source,
            ev.path_redacted,
            ev.file_size
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into())
        );
        println!("  note: {}", ev.note);
    }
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
        Some("mkelf") => match (args.get(1), args.get(2)) {
            (Some(guest), Some(out)) => {
                #[cfg(windows)]
                {
                    use bruh_cpu::whpx::{WhpxGuestMode, guest_payload};
                    let mode = match guest.as_str() {
                        "debugcall" => WhpxGuestMode::Flat32DebugCall,
                        "debugcall-abi" => WhpxGuestMode::Flat32DebugCallAbi,
                        "debugcall-arg" => WhpxGuestMode::Flat32DebugCallArg,
                        "framebuffer" => WhpxGuestMode::Flat32Framebuffer,
                        "framebuffer-padded" => WhpxGuestMode::Flat32FramebufferPadded,
                        "framebuffer-bad-pitch" => WhpxGuestMode::Flat32FramebufferBadPitch,
                        "framebuffer-readback" => WhpxGuestMode::Flat32FramebufferReadback,
                        "syscall-smoke" => WhpxGuestMode::Flat32SyscallSmoke,
                        "homebrew-kernel-demo" => WhpxGuestMode::Flat32HomebrewKernelDemo,
                        "phase5-demo" => WhpxGuestMode::Flat32Phase5Demo,
                        "kernel-hello" => WhpxGuestMode::Flat32KernelHello,
                        "gpu-mmio" => WhpxGuestMode::Flat32GpuMmio,
                        "bootinfo-smoke" => WhpxGuestMode::Flat32BootInfoSmoke,
                        "mountinfo-smoke" => WhpxGuestMode::Flat32MountInfoSmoke,
                        "mount-syscall-smoke" => WhpxGuestMode::Flat32MountSyscallSmoke,
                        "openmount-blocked-smoke" => WhpxGuestMode::Flat32OpenMountBlockedSmoke,
                        "mmio" => WhpxGuestMode::Flat32Mmio,
                        "io" => WhpxGuestMode::Flat32Io,
                        other => {
                            eprintln!("Unbekannter Gast für mkelf: {other}");
                            return;
                        }
                    };
                    let code = guest_payload(mode);
                    let elf = make_poc_elf64(0x7000, &code);
                    if let Err(err) = std::fs::write(out, elf) {
                        eprintln!("ELF nicht geschrieben ({out}): {err}");
                    } else {
                        println!(
                            "ELF geschrieben: {out} (entry=0x7000, code={} bytes)",
                            code.len()
                        );
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (guest, out);
                    eprintln!("mkelf derzeit nur im Windows/WHPX-Build verfügbar.");
                }
            }
            _ => {
                eprintln!("Usage: bruh mkelf <guest> <out.elf>");
                usage();
            }
        },
        Some("boot-run") => {
            let audit_out = args
                .windows(2)
                .find(|w| w[0] == "--audit")
                .map(|w| w[1].as_str());
            let positional: Vec<&str> = args
                .iter()
                .skip(1)
                .filter_map(|a| {
                    if a == "--audit" {
                        return None;
                    }
                    if Some(a.as_str()) == audit_out {
                        return None;
                    }
                    Some(a.as_str())
                })
                .collect();
            match positional.first().copied() {
                Some(path) => {
                    if let Some(audit_path) = audit_out {
                        let vault = bruh_loader::KeyVault::from_env();
                        let events = vault.audit_all();
                        match bruh_loader::append_audit_log(
                            std::path::Path::new(audit_path),
                            &events,
                        ) {
                            Ok(()) => println!("audit-log: {audit_path}"),
                            Err(e) => eprintln!("Audit-Log nicht geschrieben ({audit_path}): {e}"),
                        }
                    }
                    let trace_out = positional.get(1).copied().filter(|s| s.ends_with(".jsonl"));
                    let report_out = positional
                        .get(1)
                        .copied()
                        .filter(|s| s.ends_with(".json"))
                        .or_else(|| positional.get(2).copied().filter(|s| s.ends_with(".json")));
                    #[cfg(windows)]
                    {
                        run_boot_raw(path, trace_out, report_out);
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = (path, trace_out, report_out);
                        eprintln!("boot-run nur unter Windows/WHPX verfuegbar.");
                    }
                }
                None => {
                    eprintln!("Fehlender Pfad. Beispiel: bruh boot-run hello.bin");
                    usage();
                }
            }
        }
        Some("boot") | Some("bootplan") => {
            let json = args.iter().any(|a| a == "--json");
            let audit_out = args
                .windows(2)
                .find(|w| w[0] == "--audit")
                .map(|w| w[1].as_str());
            let path_arg = args
                .iter()
                .skip(1)
                .find(|a| {
                    a.as_str() != "--json"
                        && a.as_str() != "--audit"
                        && Some(a.as_str()) != audit_out
                })
                .map(|s| s.as_str());
            match path_arg {
                Some(path) => {
                    let path = Path::new(path);
                    if let Some(audit_path) = audit_out {
                        let vault = bruh_loader::KeyVault::from_env();
                        let events = vault.audit_all();
                        match bruh_loader::append_audit_log(
                            std::path::Path::new(audit_path),
                            &events,
                        ) {
                            Ok(()) => println!("audit-log: {audit_path}"),
                            Err(e) => eprintln!("Audit-Log nicht geschrieben ({audit_path}): {e}"),
                        }
                    }
                    match bruh_loader::inspect_full(path) {
                        Ok(insp) => {
                            if json {
                                println!("{}", insp.to_json());
                            } else {
                                let pkg = insp.package;
                                println!(
                                    "Boot-Inspect: Format={:?} KeySource={:?} Größe={} Bytes",
                                    pkg.format, pkg.key_source, pkg.size
                                );
                                if let Some(m) = insp.header.magic {
                                    println!("Magic: {:02x?}", m);
                                }
                                if let Some(e) = insp.summary.entry {
                                    println!("Entry: 0x{e:x}");
                                }
                                for w in &insp.summary.warnings {
                                    println!("Warning: {w}");
                                }
                                println!("BootPlan.requires_key={}", insp.boot_plan.requires_key);
                                if let Some(v) = insp.boot_plan.entry {
                                    println!("BootPlan.entry=0x{v:x}");
                                }
                                if let Some(v) = insp.boot_plan.image_base {
                                    println!("BootPlan.image_base=0x{v:x}");
                                }
                                for seg in &insp.boot_plan.segments {
                                    println!(
                                        "BootPlan.segment: vaddr=0x{:x} file=0x{:x} filesz=0x{:x} memsz=0x{:x} flags=0x{:x}",
                                        seg.vaddr,
                                        seg.file_offset,
                                        seg.file_size,
                                        seg.mem_size,
                                        seg.flags
                                    );
                                }
                                for mnt in &insp.boot_plan.mount_plan.mounts {
                                    let br = if mnt.requires_key {
                                        "key_required"
                                    } else {
                                        "none"
                                    };
                                    println!(
                                        "Mount: kind={} src={} -> {} ro={} requires_key={} blocked={}",
                                        mnt.kind,
                                        mnt.source,
                                        mnt.target,
                                        mnt.read_only,
                                        mnt.requires_key,
                                        br
                                    );
                                }
                                for n in &insp.boot_plan.mount_plan.notes {
                                    println!("Mount.note: {n}");
                                }
                                for b in &insp.boot_plan.blockers {
                                    println!("Blocker: {b}");
                                }
                                if insp.boot_plan.pe_reloc_size > 0
                                    || insp.boot_plan.pe_reloc_rva > 0
                                {
                                    println!(
                                        "BootPlan.pe_reloc: rva=0x{:x} size=0x{:x} format=0x{:x}",
                                        insp.boot_plan.pe_reloc_rva,
                                        insp.boot_plan.pe_reloc_size,
                                        insp.boot_plan.pe_format.unwrap_or(0)
                                    );
                                }
                                for imp in insp.boot_plan.import_stub_resolutions() {
                                    println!(
                                        "ImportStub: name={} status={} ordinal={} hash=0x{:08x} note={}",
                                        imp.name, imp.status, imp.ordinal, imp.name_hash, imp.note
                                    );
                                }
                                for n in &insp.boot_plan.notes {
                                    println!("BootPlan.note: {n}");
                                }
                                match pkg.format {
                                    bruh_loader::PackageFormat::RawHomebrew => println!(
                                        "Status: Load-Plan erstellt (kein Auto-Execute; Ausführung nur für verifizierte Gast-Images)."
                                    ),
                                    bruh_loader::PackageFormat::Xex
                                    | bruh_loader::PackageFormat::Xvc => {
                                        println!(
                                            "Status: nur Inspektion/Load-Plan-Vorbereitung. Keine Entschlüsselung, keine Keys im Repo."
                                        );
                                        println!(
                                            "Hinweis: nutzerbereitgestellte Keys über BRUH_XEX_KEY / BRUH_XVC_KEY lokalisierbar."
                                        );
                                    }
                                }
                            }
                        }
                        Err(err) => eprintln!("Fehler: {err}"),
                    }
                }
                None => {
                    eprintln!("Fehlender Pfad. Beispiel: bruh boot <datei>");
                    usage();
                }
            }
        }
        Some("inspect") => {
            let json = args.iter().any(|a| a == "--json");
            let audit_out = args
                .windows(2)
                .find(|w| w[0] == "--audit")
                .map(|w| w[1].as_str());
            let path_arg = args
                .iter()
                .skip(1)
                .find(|a| {
                    a.as_str() != "--json"
                        && a.as_str() != "--audit"
                        && Some(a.as_str()) != audit_out
                })
                .map(|s| s.as_str());
            match path_arg {
                Some(path) => {
                    if let Some(audit_path) = audit_out {
                        let vault = bruh_loader::KeyVault::from_env();
                        let events = vault.audit_all();
                        match bruh_loader::append_audit_log(
                            std::path::Path::new(audit_path),
                            &events,
                        ) {
                            Ok(()) => println!("audit-log: {audit_path}"),
                            Err(e) => eprintln!("Audit-Log nicht geschrieben ({audit_path}): {e}"),
                        }
                    }
                    match bruh_loader::inspect_full(Path::new(path)) {
                        Ok(insp) => {
                            if json {
                                println!("{}", insp.to_json());
                            } else {
                                let pkg = insp.package;
                                println!(
                                    "Format={:?}, KeySource={:?}, Größe={} Bytes",
                                    pkg.format, pkg.key_source, pkg.size
                                );
                                if let Some(magic) = insp.header.magic {
                                    let ascii = magic
                                        .iter()
                                        .map(|b| {
                                            if b.is_ascii_graphic() {
                                                *b as char
                                            } else {
                                                '.'
                                            }
                                        })
                                        .collect::<String>();
                                    println!("Magic={:02x?} ({ascii})", magic);
                                }
                                for note in insp.header.notes {
                                    println!("Note: {note}");
                                }
                                if let Some(t) = &insp.summary.image_type {
                                    println!("ImageType: {t}");
                                }
                                if let Some(e) = insp.summary.entry {
                                    println!("Entry: 0x{e:x}");
                                }
                                if let Some(v) = insp.summary.header_size {
                                    println!("HeaderSize: 0x{v:x}");
                                }
                                if let Some(v) = insp.summary.image_size {
                                    println!("ImageSize: 0x{v:x}");
                                }
                                for sec in &insp.summary.sections {
                                    println!("Section: {sec}");
                                }
                                for w in &insp.summary.warnings {
                                    println!("Warning: {w}");
                                }
                                match &insp.index {
                                    bruh_loader::ImageIndex::Xex2(x) => {
                                        if let Some(h) = &x.header {
                                            println!("XEX2.module_flags=0x{:08x}", h.module_flags);
                                            println!(
                                                "XEX2.pe_data_offset=0x{:x}",
                                                h.pe_data_offset
                                            );
                                            println!(
                                                "XEX2.security_offset=0x{:x}",
                                                h.security_offset
                                            );
                                            println!(
                                                "XEX2.optional_header_count={}",
                                                h.optional_header_count
                                            );
                                        }
                                        if let Some(sec) = &x.security {
                                            if let Some(v) = sec.header_size {
                                                println!("XEX2.security.header_size=0x{v:x}");
                                            }
                                            if let Some(v) = sec.image_size {
                                                println!("XEX2.security.image_size=0x{v:x}");
                                            }
                                        }
                                        for oh in &x.optional_headers {
                                            println!(
                                                "XEX2.optional id=0x{:04x} key=0x{:08x} value=0x{:08x} {}",
                                                oh.id, oh.key_raw, oh.value_u32, oh.annotation
                                            );
                                        }
                                        for w in &x.warnings {
                                            println!("XEX2.warning: {w}");
                                        }
                                        for imp in &x.imports {
                                            println!("XEX2.import_candidate: {imp}");
                                        }
                                        for lib in &x.libraries {
                                            println!("XEX2.library_candidate: {lib}");
                                        }
                                        for n in &x.notes {
                                            println!("XEX2.note: {n}");
                                        }
                                    }
                                    bruh_loader::ImageIndex::Xvc(x) => {
                                        if let Some(m) = x.magic {
                                            println!("XVC.magic={:02x?}", m);
                                        }
                                        println!("XVC.file_size=0x{:x}", x.file_size);
                                        for f in &x.recognized_fields {
                                            println!("XVC.field: {f}");
                                        }
                                        for (off, v) in &x.raw_header_u32 {
                                            println!("XVC.raw_u32@0x{off:02x}=0x{v:08x}");
                                        }
                                        for r in &x.regions {
                                            println!(
                                                "XVC.region[{}]: off=0x{:x} size=0x{:x} {}",
                                                r.index, r.offset, r.size, r.note
                                            );
                                        }
                                        for w in &x.warnings {
                                            println!("XVC.warning: {w}");
                                        }
                                        for n in &x.notes {
                                            println!("XVC.note: {n}");
                                        }
                                    }
                                    bruh_loader::ImageIndex::Elf { .. } => {
                                        println!("ELF.index: see Section/Entry fields");
                                    }
                                    bruh_loader::ImageIndex::Unknown => {
                                        println!("Index: unknown");
                                    }
                                }
                                println!("BootPlan.requires_key={}", insp.boot_plan.requires_key);
                                if let Some(v) = insp.boot_plan.entry {
                                    println!("BootPlan.entry=0x{v:x}");
                                }
                                if let Some(v) = insp.boot_plan.image_base {
                                    println!("BootPlan.image_base=0x{v:x}");
                                }
                                if let Some(v) = insp.boot_plan.image_size {
                                    println!("BootPlan.image_size=0x{v:x}");
                                }
                                for imp in &insp.boot_plan.imports {
                                    println!("BootPlan.import: {imp}");
                                }
                                for seg in &insp.boot_plan.segments {
                                    println!(
                                        "BootPlan.segment: vaddr=0x{:x} file=0x{:x} filesz=0x{:x} memsz=0x{:x} flags=0x{:x}",
                                        seg.vaddr,
                                        seg.file_offset,
                                        seg.file_size,
                                        seg.mem_size,
                                        seg.flags
                                    );
                                }
                                for mnt in &insp.boot_plan.mount_plan.mounts {
                                    let br = if mnt.requires_key {
                                        "key_required"
                                    } else {
                                        "none"
                                    };
                                    println!(
                                        "Mount: kind={} src={} -> {} ro={} requires_key={} blocked={}",
                                        mnt.kind,
                                        mnt.source,
                                        mnt.target,
                                        mnt.read_only,
                                        mnt.requires_key,
                                        br
                                    );
                                }
                                for n in &insp.boot_plan.mount_plan.notes {
                                    println!("Mount.note: {n}");
                                }
                                for b in &insp.boot_plan.blockers {
                                    println!("Blocker: {b}");
                                }
                                if insp.boot_plan.pe_format.is_some() {
                                    println!("PE: pe-image: mapped");
                                    println!(
                                        "PE: machine=0x{:x} subsys=0x{:x} sections={} imports={} exports={} reloc_rva=0x{:x} reloc_size=0x{:x}",
                                        insp.boot_plan.pe_machine.unwrap_or(0),
                                        insp.boot_plan.pe_subsystem.unwrap_or(0),
                                        insp.boot_plan.pe_section_count,
                                        insp.boot_plan.pe_import_count,
                                        insp.boot_plan.pe_export_count,
                                        insp.boot_plan.pe_reloc_rva,
                                        insp.boot_plan.pe_reloc_size,
                                    );
                                } else if let Some(n) = insp
                                    .boot_plan
                                    .notes
                                    .iter()
                                    .find(|n| n.starts_with("pe-image: parse-failed"))
                                {
                                    println!("PE: {n}");
                                } else if insp
                                    .boot_plan
                                    .notes
                                    .iter()
                                    .any(|n| n.starts_with("pe-image: not-mapped"))
                                {
                                    println!("PE: pe-image: not-mapped");
                                }
                                for n in &insp.boot_plan.notes {
                                    if n.starts_with("pe-imports: parse-failed")
                                        || n.starts_with("pe-exports: parse-failed")
                                    {
                                        println!("PE: {n}");
                                    }
                                }
                                for n in &insp.boot_plan.notes {
                                    println!("BootPlan.note: {n}");
                                }
                            }
                        }
                        Err(err) => eprintln!("Fehler: {err}"),
                    }
                }
                None => usage(),
            }
        }
        Some("titles") => {
            let path = Path::new("compat/titles.tsv");
            match load_tsv(path) {
                Ok(titles) => {
                    for t in titles {
                        println!(
                            "{:>3} | {:<12} | {:<32} | {}",
                            t.id,
                            t.profile,
                            t.name,
                            t.status.as_str()
                        );
                    }
                }
                Err(err) => eprintln!("Fehler: {err}"),
            }
        }
        Some("doctor") => run_doctor(),
        Some("smoke") => run_smoke(),
        Some("trace") => run_trace(),
        Some("report-check") => match args.get(1) {
            Some(path) => {
                let input = match std::fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("Report nicht lesbar ({path}): {err}");
                        return;
                    }
                };
                let missing = validate_boot_report_v1(&input);
                if missing.is_empty() {
                    println!("report-check: ok ({path})");
                } else {
                    println!("report-check: FAIL ({path})");
                    for m in missing {
                        println!("  missing: {m}");
                    }
                    std::process::exit(2);
                }
            }
            None => {
                eprintln!("Fehlender Report-Pfad. Beispiel: bruh report-check bootreport.json");
                usage();
            }
        },
        Some("trace-view") => match args.get(1) {
            Some(path) => {
                let input = match std::fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("Trace nicht lesbar ({path}): {err}");
                        return;
                    }
                };
                let summary = bruh_cpu::trace::summarize_jsonl(&input);
                println!("trace: {path}");
                println!("  total: {}", summary.total);
                println!("  mmio: {}", summary.mmio);
                println!("  io_port: {}", summary.io_port);
                println!("  hypercall: {}", summary.hypercall);
                println!("  halted: {}", summary.halted);
                println!("  budget_exhausted: {}", summary.budget_exhausted);
                println!("  unknown: {}", summary.unknown);
                if let Some(step) = summary.last_step {
                    println!("  last_step: {step}");
                }
                if let Some(rip) = summary.last_rip {
                    println!("  last_rip: 0x{rip:x}");
                }
                if let Some(out) = args.get(2) {
                    let html = bruh_cpu::trace::html_report_jsonl(&input, path);
                    if let Err(err) = std::fs::write(out, html) {
                        eprintln!("HTML-Report nicht geschrieben ({out}): {err}");
                    } else {
                        println!("  html: {out}");
                    }
                }
            }
            None => {
                eprintln!(
                    "Fehlender Trace-Pfad. Beispiel: bruh trace-view trace.jsonl report.html"
                );
                usage();
            }
        },
        Some("machine-smoke") => run_machine_smoke(),
        Some("keys") => {
            let vault = bruh_loader::KeyVault::from_env();
            let events = vault.audit_all();
            for ev in &events {
                println!(
                    "key[{}]: status={} source={} path={} size={}",
                    ev.purpose,
                    ev.status,
                    ev.source,
                    ev.path_redacted,
                    ev.file_size
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "null".into())
                );
                println!("  note: {}", ev.note);
            }
            if args.get(1).map(|s| s.as_str()) == Some("--audit") {
                let out = args
                    .get(2)
                    .map(|s| s.as_str())
                    .unwrap_or("bruh_key_audit.jsonl");
                match bruh_loader::append_audit_log(Path::new(out), &events) {
                    Ok(()) => println!("audit-log: {}", out),
                    Err(err) => eprintln!("Audit-Log Fehler: {err}"),
                }
            }
        }
        Some("run") => match args.get(1) {
            Some(name) if name == "xex-homebrew-poc" => {
                #[cfg(windows)]
                {
                    run_xex_homebrew_poc();
                }
                #[cfg(not(windows))]
                {
                    eprintln!("xex-homebrew-poc nur unter Windows/WHPX verfuegbar.");
                }
            }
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
            let out = args
                .get(1)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::current_dir()
                        .unwrap_or_else(|_| ".".into())
                        .join("bruh_gpu_demo.ppm")
                });
            let fb = bruh_gpu::framebuffer::Framebuffer::test_pattern_bruh(256, 144);
            match fb.write_ppm(&out) {
                Ok(()) => println!(
                    "GPU-Demo geschrieben: {} ({}x{})",
                    out.display(),
                    fb.width,
                    fb.height
                ),
                Err(err) => eprintln!("Fehler beim Schreiben: {err}"),
            }
        }
        Some("gpu-homebrew-demo") => {
            let out = args
                .get(1)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::current_dir()
                        .unwrap_or_else(|_| ".".into())
                        .join("bruh_gpu_homebrew_demo.ppm")
                });
            let fb = bruh_gpu::render_homebrew_gpu_demo();
            let hash = fb.fnv1a64();
            match fb.write_ppm(&out) {
                Ok(()) => println!(
                    "GPU-Homebrew-Demo geschrieben: {} ({}x{}, fnv1a64={:#018x})",
                    out.display(),
                    fb.width,
                    fb.height,
                    hash
                ),
                Err(err) => eprintln!("Fehler beim Schreiben: {err}"),
            }
        }
        Some("gpu-poc") => {
            let out = args
                .get(1)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::current_dir()
                        .unwrap_or_else(|_| ".".into())
                        .join("bruh_gpu_poc.ppm")
                });
            fn t3(opcode: u8, count: u16) -> u32 {
                (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
            }
            let mut gpu = bruh_gpu::SoftwareGpu::new(320, 180);
            let green = u32::from_le_bytes([0x20, 0x60, 0x20, 0xff]);
            let white = u32::from_le_bytes([0xf0, 0xf0, 0xf0, 0xff]);
            let red = u32::from_le_bytes([0xd0, 0x30, 0x30, 0xff]);
            let cmds = [
                t3(bruh_gpu::POC_OP_CLEAR, 1),
                green,
                t3(bruh_gpu::POC_OP_DRAW_RECT, 5),
                20,
                20,
                120,
                80,
                white,
                t3(bruh_gpu::POC_OP_DRAW_RECT, 5),
                60,
                50,
                40,
                30,
                red,
                t3(bruh_gpu::POC_OP_PRESENT, 0),
            ];
            match gpu.execute_buffer(&cmds) {
                Ok(n) => {
                    if let Err(err) = gpu.framebuffer.write_ppm(&out) {
                        eprintln!("Fehler beim Schreiben: {err}");
                    } else {
                        println!(
                            "GPU-POC geschrieben: {} ({}x{}, cmds={}, presents={})",
                            out.display(),
                            gpu.framebuffer.width,
                            gpu.framebuffer.height,
                            n,
                            gpu.present_count
                        );
                    }
                }
                Err(err) => eprintln!("GPU-POC Fehler: {err}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_error_name_maps_known_codes() {
        assert_eq!(gpu_error_name(0), "none");
        assert_eq!(gpu_error_name(1), "exec_error");
        assert_eq!(gpu_error_name(2), "read_error");
        assert_eq!(gpu_error_name(3), "ring_overrun");
        assert_eq!(gpu_error_name(99), "unknown");
    }

    #[test]
    fn next_legal_step_prefers_key_then_blockers_then_gpu_then_halt() {
        assert!(boot_next_legal_step("missing", 0, false, 0, true).contains("legalen Key"));
        assert!(boot_next_legal_step("not_required", 1, false, 0, true).contains("legalen Key"));
        assert!(boot_next_legal_step("not_required", 0, true, 0, true).contains("Blocker"));
        assert!(boot_next_legal_step("not_required", 0, false, 2, true).contains("GPU-Submission"));
        assert!(
            boot_next_legal_step("not_required", 0, false, 0, false).contains("Gast-Ausfuehrung")
        );
        assert!(boot_next_legal_step("not_required", 0, false, 0, true).contains("POC lief"));
    }

    #[test]
    fn boot_report_v1_json_shape_is_stable() {
        let report = BootReportV1 {
            image: "C:/tmp/game.elf",
            format: "RawHomebrew",
            key_status: "not_required",
            entry: 0x7000,
            image_size: 123,
            halted: true,
            exit_code_json: "null",
            gpu_presents: 2,
            gpu_completed_fence: 7,
            gpu_doorbells: 3,
            gpu_last_error: 0,
            gpu_error_name: "none",
            gpu_executed_cmds: 9,
            gpu_ring_read_ptr: 4,
            gpu_ring_write_ptr: 8,
            kernel_abi_version: 1,
            kernel_mount_count: 2,
            mount_count: 2,
            blocked_mounts: 0,
            readable_file_count: 0,
            events_len: 5,
            blockers_json: "[]",
            diagnostic_blockers_json: "[]",
            mounts_json: "[]",
            gpu_events_json: "[{\"type\":\"submit\"}]",
            notes_json: "[\"ok\"]",
            summary_json: "{\"status\":\"ok_poc\",\"next_legal_step\":\"none\"}",
        }
        .to_json();
        for key in [
            "\"report_version\":1",
            "\"report_kind\":\"boot-run\"",
            "\"gpu_error_name\":\"none\"",
            "\"diagnostic_blockers\":[]",
            "\"gpu_events\":[",
            "\"summary\":{",
            "\"entry\":\"0x7000\"",
        ] {
            assert!(report.contains(key), "missing {key} in {report}");
        }
        assert!(report.ends_with("}\n"));
        assert!(validate_boot_report_v1(&report).is_empty());
    }

    #[test]
    fn report_validator_flags_missing_fields() {
        let missing = validate_boot_report_v1("{\"report_version\":1}");
        assert!(missing.iter().any(|m| m.contains("report_kind")));
        assert!(missing.iter().any(|m| m.contains("summary")));
    }
}
