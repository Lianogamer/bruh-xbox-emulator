//! Phase-1-Sichttest: Gast zeichnet selbst Pixel in den gemappten RAM und signalisiert Present.

#[cfg(windows)]
fn main() {
    use bruh_cpu::{
        Backend,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use bruh_gpu::framebuffer::Framebuffer;

    let mut cpu = match WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Framebuffer) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            std::process::exit(2);
        }
    };

    match cpu.run(200_000) {
        Ok(reason) => println!("Exit: {reason:?}"),
        Err(err) => {
            eprintln!("Lauf fehlgeschlagen: {err}");
            std::process::exit(1);
        }
    }

    for (gpa, value) in cpu.mmio_writes() {
        println!("MMIO-Write: GPA=0x{gpa:x} Wert=0x{value:08x}");
    }
    if let Ok(snap) = cpu.snapshot() {
        println!(
            "Regs: rip=0x{:x} rsp=0x{:x} rax=0x{:x} cr0=0x{:x}",
            snap.rip, snap.rsp, snap.rax, snap.cr0
        );
    }

    let width = 32u32;
    let height = 32u32;
    let fb_gpa = 0x4000u64;
    let bytes = cpu
        .read_guest(fb_gpa, (width * height * 4) as usize)
        .expect("Framebuffer lesbar");
    let out = Framebuffer::from_rgba(width, height, bytes).expect("gültige RGBA-Länge");
    let path = std::env::current_dir()
        .unwrap_or_else(|_| ".".into())
        .join("bruh_framebuffer.ppm");
    out.write_ppm(&path).expect("PPM schreiben");
    println!("Framebuffer geschrieben: {}", path.display());
}

#[cfg(not(windows))]
fn main() {
    println!("WHPX-Smoke nur unter Windows verfügbar.");
}
