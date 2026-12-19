//! Phase-2-Demo: Machine+Bus (Raw-Mode) führt Gast aus, Present-MMIO als Device.

#[cfg(windows)]
fn main() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use bruh_core::bus::{Bus, PresentMmio};
    use bruh_cpu::{
        Backend,
        machine::Machine,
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
    cpu.set_auto_handle(false);

    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let mut bus = Bus::new();
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);

    let events = machine.run_traced(200_000).expect("run");
    for event in &events {
        println!("{}", event.to_json_line());
    }
    println!("Present-Writes: {}", present.borrow().writes.len());

    let width = 32u32;
    let height = 32u32;
    let fb_gpa = 0x4000u64;
    let bytes = machine
        .cpu
        .read_guest(fb_gpa, (width * height * 4) as usize)
        .expect("Framebuffer lesbar");
    let out = Framebuffer::from_rgba(width, height, bytes).expect("gültige RGBA-Länge");
    let path = std::env::current_dir()
        .unwrap_or_else(|_| ".".into())
        .join("bruh_framebuffer.ppm");
    out.write_ppm(&path).expect("PPM schreiben");
    println!("Framebuffer geschrieben: {}", path.display());
    println!("rip=0x{:x}", machine.cpu.instruction_pointer().0);
}

#[cfg(not(windows))]
fn main() {
    println!("WHPX-Smoke nur unter Windows verfügbar.");
}
