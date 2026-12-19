//! Phase-2-Smoketest: Machine + Bus dispatcht raw WHPX-Exits.

#[cfg(windows)]
fn main() {
    use bruh_core::bus::{Bus, BusResult, DebugPort, IoDevice, PresentMmio};
    use bruh_cpu::{
        Backend,
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };

    struct Port60;
    impl IoDevice for Port60 {
        fn name(&self) -> &'static str {
            "port60"
        }
        fn io_read(&mut self, port: u16, _size: u8) -> bruh_core::Result<BusResult> {
            if port == 0x60 {
                Ok(BusResult::Handled(0x5a))
            } else {
                Ok(BusResult::Unhandled)
            }
        }
    }

    // IO debugcall via Machine raw dispatch
    let mut cpu = match WhpxBackend::new_with_mode(WhpxGuestMode::Flat32DebugCall) {
        Ok(cpu) => cpu,
        Err(err) => {
            eprintln!("WHPX nicht verfügbar: {err}");
            std::process::exit(2);
        }
    };
    cpu.set_auto_handle(false);
    let mut bus = Bus::new();
    bus.add_io(Box::new(DebugPort::default()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(16).expect("run");
    println!("== debugcall ==");
    for event in &events {
        println!("{}", event.to_json_line());
    }
    println!("rip=0x{:x}", machine.cpu.instruction_pointer().0);
    drop(machine);

    // MMIO via Machine raw dispatch
    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Mmio).expect("whpx");
    cpu.set_auto_handle(false);
    let mut machine2 = Machine::new(cpu, Bus::new());
    let events = machine2.run_traced(16).expect("run");
    println!("== mmio ==");
    for event in &events {
        println!("{}", event.to_json_line());
    }
    println!("rip=0x{:x}", machine2.cpu.instruction_pointer().0);
    drop(machine2);

    // IO read injection: in al,0x60 ; out 0xfd,al ; hlt
    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).expect("whpx");
    cpu.write_guest(0x7000, &[0xe4, 0x60, 0xe6, 0xfd, 0xf4])
        .expect("guest write");
    cpu.set_auto_handle(false);
    let mut bus = Bus::new();
    bus.add_io(Box::new(Port60));
    bus.add_io(Box::new(DebugPort::default()));
    let mut machine3 = Machine::new(cpu, bus);
    let events = machine3.run_traced(16).expect("run");
    println!("== io-read ==");
    for event in &events {
        println!("{}", event.to_json_line());
    }
    println!("rip=0x{:x}", machine3.cpu.instruction_pointer().0);
    drop(machine3);

    // MMIO read injection: mov eax,[0x10000] ; out 0xfd,al ; hlt
    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).expect("whpx");
    cpu.write_guest(0x7000, &[0xa1, 0x00, 0x00, 0x01, 0x00, 0xe6, 0xfd, 0xf4])
        .expect("guest write");
    cpu.set_auto_handle(false);
    let mut bus = Bus::new();
    bus.add_mmio(Box::new(PresentMmio {
        read_value: 0x5a,
        ..PresentMmio::default()
    }));
    bus.add_io(Box::new(DebugPort::default()));
    let mut machine4 = Machine::new(cpu, bus);
    let events = machine4.run_traced(16).expect("run");
    println!("== mmio-read ==");
    for event in &events {
        println!("{}", event.to_json_line());
    }
    println!("rip=0x{:x}", machine4.cpu.instruction_pointer().0);
}

#[cfg(not(windows))]
fn main() {
    println!("WHPX-Smoke nur unter Windows verfügbar.");
}
