//! Hypervisor-/Kernel-Modell. Numerische Hypercall-IDs sind noch nicht verifiziert
//! (docs/research.md, Frage 1) — deshalb lehnt der Dispatcher zunächst alles ab.

use bruh_core::{Error, Result};

pub use bruh_core::{GuestPhys, GuestVirt};

/// Symbolische Hypercalls, die das Game-OS später benötigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hypercall {
    Yield,
    SleepUntil,
    CreateThread,
    SetEvent,
}

/// Dispatcher für Hypercalls. Wird in Phase 2 mit echten IDs und Strukturen gefüllt.
#[derive(Debug, Default)]
pub struct HypercallTable;

impl HypercallTable {
    pub fn new() -> Self {
        Self
    }

    pub fn resolve(&self, id: u32) -> Result<Hypercall> {
        let _ = id;
        Err(Error::Unsupported(
            "Hypercall-IDs pending Black-Box-Trace (Phase 2)",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbekannte_ids_werden_abgelehnt() {
        let table = HypercallTable::new();
        for id in [0, 1, 42, u32::MAX] {
            assert_eq!(
                table.resolve(id),
                Err(Error::Unsupported(
                    "Hypercall-IDs pending Black-Box-Trace (Phase 2)"
                ))
            );
        }
    }

    #[test]
    fn symbole_sind_unterscheidbar() {
        assert_ne!(Hypercall::Yield, Hypercall::SetEvent);
    }
}
