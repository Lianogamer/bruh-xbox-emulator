//! KVM-Backend-Skeleton (Phase 2, Linux).
//!
//! Ziel: gleicher `Backend`-Trait wie WHPX, aber über Linux KVM.
//! Aktuell nur Struktur/Platzhalter; echte VM/VCPU/MMIO-Exits folgen.

use bruh_core::{Error, GuestPhys, Result};

use crate::{Backend, ExitReason};

#[derive(Debug, Default)]
pub struct KvmBackend;

impl KvmBackend {
    pub fn new() -> Result<Self> {
        #[cfg(target_os = "linux")]
        {
            Err(Error::Unsupported(
                "KVM-Backend ist als Skeleton vorhanden, aber noch nicht implementiert",
            ))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(Error::Unsupported("KVM-Backend nur unter Linux verfügbar"))
        }
    }
}

impl Backend for KvmBackend {
    fn name(&self) -> &'static str {
        "kvm"
    }

    fn instruction_pointer(&self) -> GuestPhys {
        GuestPhys::new(0)
    }

    fn step(&mut self) -> Result<ExitReason> {
        Err(Error::Unsupported("KVM-Backend noch nicht implementiert"))
    }

    fn run(&mut self, _budget: u64) -> Result<ExitReason> {
        Err(Error::Unsupported("KVM-Backend noch nicht implementiert"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_gibt_definierten_fehler_zurueck() {
        let err = KvmBackend::new().unwrap_err();
        match err {
            Error::Unsupported(msg) => assert!(msg.contains("KVM")),
            other => panic!("unerwarteter Fehler: {other:?}"),
        }
    }
}
