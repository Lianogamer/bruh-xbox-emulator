//! Phase-1-Smoketests: WHPX-Gast (Flat-32 MMIO, Long-64 MMIO, Hypercall).

#[cfg(windows)]
fn main() {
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
                std::process::exit(2);
            }
        };

        println!("Backend: {}", cpu.name());
        match cpu.run(64) {
            Ok(reason) => println!("Exit: {reason:?}"),
            Err(err) => {
                eprintln!("Lauf fehlgeschlagen: {err}");
                std::process::exit(1);
            }
        }
        if let Ok(snap) = cpu.snapshot() {
            println!(
                "Regs: rip=0x{:x} rsp=0x{:x} rax=0x{:x} rflags=0x{:x} cr0=0x{:x} cr3=0x{:x} cr4=0x{:x} efer=0x{:x}",
                snap.rip, snap.rsp, snap.rax, snap.rflags, snap.cr0, snap.cr3, snap.cr4, snap.efer
            );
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
fn main() {
    println!("WHPX-Smoke nur unter Windows verfügbar.");
}
