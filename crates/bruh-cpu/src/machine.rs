//! Machine-Loop: verbindet CPU-Backend mit einem Bus.

use bruh_core::GuestPhys;
use bruh_core::bus::{Bus, BusResult};

use crate::trace::TraceEvent;
use crate::{Backend, ExitReason, Result};

/// Einfache Maschine: CPU + Bus.
pub struct Machine<B: Backend> {
    pub cpu: B,
    pub bus: Bus,
}

impl<B: Backend> Machine<B> {
    pub fn new(cpu: B, bus: Bus) -> Self {
        Self { cpu, bus }
    }

    /// Führt einen Schritt aus und dispatcht MMIO/IO-Exits an den Bus.
    ///
    /// Hinweis: Der aktuelle WHPX-POC behandelt MMIO/IO bereits im Backend
    /// (RIP-Advance + lokale Aufzeichnung). Der Bus-Dispatch ist hier die
    /// Phase-2-Integrationsschicht für Geräte-Side-Effects/Protokolle.
    pub fn step(&mut self) -> Result<ExitReason> {
        let reason = self.cpu.step()?;
        let reason = match reason {
            ExitReason::Mmio {
                addr,
                write,
                value,
                size,
                instruction_len,
            } => {
                let gpa = GuestPhys::new(addr);
                let mut observed = value;
                if write {
                    let _ = self.bus.mmio_write(gpa, size, value);
                } else if let BusResult::Handled(v) = self.bus.mmio_read(gpa, size)? {
                    observed = v;
                    if !self.cpu.handles_exits() {
                        self.cpu.inject_mmio_read(v, size, &[])?;
                    }
                }
                if !self.cpu.handles_exits() {
                    self.cpu.advance_rip(instruction_len as u64)?;
                }
                ExitReason::Mmio {
                    addr,
                    write,
                    value: observed,
                    size,
                    instruction_len,
                }
            }
            ExitReason::IoPort {
                port,
                write,
                size,
                value,
                instruction_len,
            } => {
                let mut observed = value;
                if write {
                    let _ = self.bus.io_write(port, size, value);
                } else if let BusResult::Handled(v) = self.bus.io_read(port, size)? {
                    observed = v as u32;
                    if !self.cpu.handles_exits() {
                        self.cpu.inject_io_read(v as u32, size)?;
                    }
                }
                if !self.cpu.handles_exits() {
                    self.cpu.advance_rip(instruction_len as u64)?;
                }
                ExitReason::IoPort {
                    port,
                    write,
                    size,
                    value: observed,
                    instruction_len,
                }
            }
            ExitReason::Hypercall {
                instruction_len, ..
            } if !self.cpu.handles_exits() => {
                self.cpu.advance_rip(instruction_len as u64)?;
                reason
            }
            _ => reason,
        };
        Ok(reason)
    }

    /// Läuft bis Halt/Budget und sammelt Trace-Events.
    pub fn run_traced(&mut self, budget: u64) -> Result<Vec<TraceEvent>> {
        let mut events = Vec::new();
        for step in 0..budget {
            let reason = self.step()?;
            let done = matches!(
                reason,
                ExitReason::Halted | ExitReason::BudgetExhausted | ExitReason::Unknown(_)
            );
            events.push(TraceEvent {
                step,
                reason,
                snapshot: None,
            });
            if done {
                return Ok(events);
            }
        }
        events.push(TraceEvent {
            step: budget,
            reason: ExitReason::BudgetExhausted,
            snapshot: None,
        });
        Ok(events)
    }

    /// Hilfsfunktion für Geräte, die ein Ergebnis liefern sollen.
    pub fn bus_result_ok(result: BusResult) -> bool {
        matches!(result, BusResult::Handled(_))
    }

    pub fn cpu(&self) -> &B {
        &self.cpu
    }
    pub fn cpu_mut(&mut self) -> &mut B {
        &mut self.cpu
    }
    pub fn bus(&self) -> &Bus {
        &self.bus
    }
    pub fn bus_mut(&mut self) -> &mut Bus {
        &mut self.bus
    }
}
impl<B: Backend> Backend for Machine<B> {
    fn name(&self) -> &'static str {
        "machine"
    }

    fn instruction_pointer(&self) -> GuestPhys {
        self.cpu.instruction_pointer()
    }

    fn step(&mut self) -> Result<ExitReason> {
        Machine::step(self)
    }

    fn run(&mut self, budget: u64) -> Result<ExitReason> {
        for _ in 0..budget {
            match Machine::step(self)? {
                ExitReason::Halted => return Ok(ExitReason::Halted),
                ExitReason::BudgetExhausted => return Ok(ExitReason::BudgetExhausted),
                ExitReason::Unknown(v) => return Ok(ExitReason::Unknown(v)),
                _ => {}
            }
        }
        Ok(ExitReason::BudgetExhausted)
    }

    fn read_guest(&self, gpa: u64, len: usize) -> Result<Vec<u8>> {
        self.cpu.read_guest(gpa, len)
    }

    fn write_guest(&mut self, gpa: u64, bytes: &[u8]) -> Result<()> {
        self.cpu.write_guest(gpa, bytes)
    }

    fn read_reg_u64(&self, reg: u32) -> Result<u64> {
        self.cpu.read_reg_u64(reg)
    }
    fn write_reg_u64(&mut self, reg: u32, value: u64) -> Result<()> {
        self.cpu.write_reg_u64(reg, value)
    }
    fn snapshot(&self) -> Result<crate::CpuSnapshot> {
        self.cpu.snapshot()
    }

    fn advance_rip(&mut self, len: u64) -> Result<()> {
        self.cpu.advance_rip(len)
    }
    fn handles_exits(&self) -> bool {
        self.cpu.handles_exits()
    }
    fn inject_io_read(&mut self, value: u32, size: u8) -> Result<()> {
        self.cpu.inject_io_read(value, size)
    }
    fn inject_mmio_read(&mut self, value: u64, size: u8, instruction_bytes: &[u8]) -> Result<()> {
        self.cpu.inject_mmio_read(value, size, instruction_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GuestPhys, NullBackend};
    use bruh_core::bus::{BusResult, IoDevice};

    struct IoBackend {
        done: bool,
    }

    impl Backend for IoBackend {
        fn name(&self) -> &'static str {
            "io-test"
        }
        fn instruction_pointer(&self) -> GuestPhys {
            GuestPhys::new(0)
        }
        fn step(&mut self) -> Result<ExitReason> {
            if self.done {
                return Ok(ExitReason::Halted);
            }
            self.done = true;
            Ok(ExitReason::IoPort {
                port: 0xfd,
                write: true,
                size: 1,
                value: 0x99,
                instruction_len: 2,
            })
        }
        fn run(&mut self, _budget: u64) -> Result<ExitReason> {
            self.step()
        }
    }

    #[test]
    fn machine_haelt_bei_halt() {
        let mut machine = Machine::new(NullBackend::new(0), Bus::new());
        let events = machine.run_traced(8).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, ExitReason::Halted);
    }

    #[test]
    fn machine_dispatcht_io_an_debugport() {
        struct CountingPort;
        impl IoDevice for CountingPort {
            fn name(&self) -> &'static str {
                "counting"
            }
            fn io_write(&mut self, port: u16, _size: u8, value: u32) -> Result<BusResult> {
                if port == 0xfd {
                    assert_eq!(value, 0x99);
                    return Ok(BusResult::Handled(0));
                }
                Ok(BusResult::Unhandled)
            }
        }

        let mut bus = Bus::new();
        bus.add_io(Box::new(CountingPort));
        let mut machine = Machine::new(IoBackend { done: false }, bus);
        let reason = machine.step().unwrap();
        assert_eq!(
            reason,
            ExitReason::IoPort {
                port: 0xfd,
                write: true,
                size: 1,
                value: 0x99,
                instruction_len: 2
            }
        );
        assert!(Machine::<IoBackend>::bus_result_ok(BusResult::Handled(0)));
    }

    #[test]
    fn machine_injiziert_io_read() {
        struct ReadPort;
        impl IoDevice for ReadPort {
            fn name(&self) -> &'static str {
                "read"
            }
            fn io_read(&mut self, port: u16, _size: u8) -> Result<BusResult> {
                if port == 0x60 {
                    return Ok(BusResult::Handled(0x5a));
                }
                Ok(BusResult::Unhandled)
            }
        }
        struct ReadBackend {
            step: u8,
            injected: Option<(u32, u8)>,
            rip: u64,
        }
        impl Backend for ReadBackend {
            fn name(&self) -> &'static str {
                "read-test"
            }
            fn instruction_pointer(&self) -> GuestPhys {
                GuestPhys::new(self.rip)
            }
            fn handles_exits(&self) -> bool {
                false
            }
            fn inject_io_read(&mut self, value: u32, size: u8) -> Result<()> {
                self.injected = Some((value, size));
                Ok(())
            }
            fn advance_rip(&mut self, len: u64) -> Result<()> {
                self.rip += len;
                Ok(())
            }
            fn step(&mut self) -> Result<ExitReason> {
                self.step += 1;
                if self.step == 1 {
                    return Ok(ExitReason::IoPort {
                        port: 0x60,
                        write: false,
                        size: 1,
                        value: 0,
                        instruction_len: 2,
                    });
                }
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                self.step()
            }
        }

        let mut bus = Bus::new();
        bus.add_io(Box::new(ReadPort));
        let mut machine = Machine::new(
            ReadBackend {
                step: 0,
                injected: None,
                rip: 0x100,
            },
            bus,
        );
        let reason = machine.step().unwrap();
        // Trace/Reason spiegelt den tatsächlich injizierten Read-Wert.
        assert_eq!(
            reason,
            ExitReason::IoPort {
                port: 0x60,
                write: false,
                size: 1,
                value: 0x5a,
                instruction_len: 2
            }
        );
        assert_eq!(machine.cpu.injected, Some((0x5a, 1)));
        assert_eq!(machine.cpu.rip, 0x102);
    }

    #[test]
    fn machine_injiziert_mmio_read() {
        use bruh_core::bus::MmioDevice;
        struct MmioReadDev;
        impl MmioDevice for MmioReadDev {
            fn name(&self) -> &'static str {
                "mmio-read"
            }
            fn mmio_read(&mut self, addr: GuestPhys, _size: u8) -> Result<BusResult> {
                if addr.0 == 0x10000 {
                    return Ok(BusResult::Handled(0x1122_3344));
                }
                Ok(BusResult::Unhandled)
            }
        }
        struct MmioReadBackend {
            step: u8,
            injected: Option<(u64, u8)>,
            rip: u64,
        }
        impl Backend for MmioReadBackend {
            fn name(&self) -> &'static str {
                "mmio-read-test"
            }
            fn instruction_pointer(&self) -> GuestPhys {
                GuestPhys::new(self.rip)
            }
            fn handles_exits(&self) -> bool {
                false
            }
            fn inject_mmio_read(&mut self, value: u64, size: u8, _bytes: &[u8]) -> Result<()> {
                self.injected = Some((value, size));
                Ok(())
            }
            fn advance_rip(&mut self, len: u64) -> Result<()> {
                self.rip += len;
                Ok(())
            }
            fn step(&mut self) -> Result<ExitReason> {
                self.step += 1;
                if self.step == 1 {
                    return Ok(ExitReason::Mmio {
                        addr: 0x10000,
                        write: false,
                        value: 0,
                        size: 4,
                        instruction_len: 5,
                    });
                }
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                self.step()
            }
        }

        let mut bus = Bus::new();
        bus.add_mmio(Box::new(MmioReadDev));
        let mut machine = Machine::new(
            MmioReadBackend {
                step: 0,
                injected: None,
                rip: 0x200,
            },
            bus,
        );
        let reason = machine.step().unwrap();
        assert_eq!(
            reason,
            ExitReason::Mmio {
                addr: 0x10000,
                write: false,
                value: 0x1122_3344,
                size: 4,
                instruction_len: 5
            }
        );
        assert_eq!(machine.cpu.injected, Some((0x1122_3344, 4)));
        assert_eq!(machine.cpu.rip, 0x205);
    }
}
