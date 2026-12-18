//! CPU-Backend-Abstraktion. Phase 1 bringt die echten Virtualisierungs-Backends.
//! `NullBackend` existiert, damit Treiber und Tests schon jetzt laufen.

use bruh_core::GuestPhys;

pub use bruh_core::{Error, Result};

pub mod gdbstub;
pub mod machine;
pub mod trace;

#[cfg(windows)]
pub mod whpx;

/// Grund, warum die Ausführung an den Emulator zurückgegeben wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitReason {
    Halted,
    Mmio { addr: u64, write: bool, value: u64, size: u8, instruction_len: u8 },
    IoPort { port: u16, write: bool, size: u8, value: u32, instruction_len: u8 },
    Hypercall { id: u32, instruction_len: u8 },
    BudgetExhausted,
    Unknown(u32),
}

/// Minimaler Register-Snapshot für Trace/Debug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuSnapshot {
    pub rip: u64,
    pub rsp: u64,
    pub rax: u64,
    pub rflags: u64,
    pub cr0: u64,
    pub cr3: u64,
    pub cr4: u64,
    pub efer: u64,
}

/// Ein CPU-Backend (WHPX, KVM, Hypervisor.framework oder Debug-Interpreter).
pub trait Backend {
    fn name(&self) -> &'static str;
    fn instruction_pointer(&self) -> GuestPhys;
    fn step(&mut self) -> Result<ExitReason>;
    fn run(&mut self, budget: u64) -> Result<ExitReason>;
    /// Rückt RIP um `len` Bytes vor (für von der Machine behandelte Exits).
    fn advance_rip(&mut self, _len: u64) -> Result<()> {
        Err(Error::Unsupported("RIP-Advance wird von diesem Backend nicht unterstützt"))
    }

    /// Gibt an, ob das Backend MMIO/IO/Hypercall bereits selbst behandelt.
    fn handles_exits(&self) -> bool {
        true
    }

    /// Injiziert das Ergebnis eines IO-Port-Reads in das Gastregister (AL/AX/EAX).
    fn inject_io_read(&mut self, _value: u32, _size: u8) -> Result<()> {
        Err(Error::Unsupported("IO-Read-Injektion wird von diesem Backend nicht unterstützt"))
    }

    /// Injiziert das Ergebnis eines MMIO-Reads. `instruction_bytes` sind die
    /// Instruktionsbytes des faultenden Zugriffs (für Zielregister-Dekodierung).
    fn inject_mmio_read(&mut self, _value: u64, _size: u8, _instruction_bytes: &[u8]) -> Result<()> {
        Err(Error::Unsupported("MMIO-Read-Injektion wird von diesem Backend nicht unterstützt"))
    }
}

/// Minimal-Backend für Tests: keinen Code ausführen, Exit zählen.
#[derive(Debug)]
pub struct NullBackend {
    pub ip: GuestPhys,
    steps: u64,
}

impl NullBackend {
    pub fn new(ip: u64) -> Self {
        Self {
            ip: GuestPhys::new(ip),
            steps: 0,
        }
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }
}

impl Backend for NullBackend {
    fn name(&self) -> &'static str {
        "null"
    }

    fn instruction_pointer(&self) -> GuestPhys {
        self.ip
    }

    fn step(&mut self) -> Result<ExitReason> {
        self.steps += 1;
        Ok(ExitReason::Halted)
    }

    fn run(&mut self, budget: u64) -> Result<ExitReason> {
        for _ in 0..budget {
            if self.step()? == ExitReason::Halted {
                return Ok(ExitReason::Halted);
            }
        }
        Ok(ExitReason::BudgetExhausted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_backend_zaehlt_schritte() {
        let mut cpu = NullBackend::new(0xffff_fff0);
        assert_eq!(cpu.name(), "null");
        assert_eq!(cpu.instruction_pointer(), GuestPhys::new(0xffff_fff0));
        assert_eq!(cpu.run(16).unwrap(), ExitReason::Halted);
        assert_eq!(cpu.steps(), 1);
    }

    #[test]
    fn budget_null_laeuft_nicht() {
        let mut cpu = NullBackend::new(0);
        assert_eq!(cpu.run(0).unwrap(), ExitReason::BudgetExhausted);
        assert_eq!(cpu.steps(), 0);
    }
}
