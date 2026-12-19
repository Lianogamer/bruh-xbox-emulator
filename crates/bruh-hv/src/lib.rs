//! Hypervisor-/Kernel-Modell (Phase 2 Skelett).
//!
//! Enthält:
//! - symbolische Hypercall-IDs (noch nicht verifiziert)
//! - minimales Objektmodell (Handles, Threads, Events, Semaphores)
//! - einfachen Guest-Heap (Bump-Allocator)
//! - symbolischen Syscall-Dispatch für frühe Tests

pub mod device;
pub mod heap;
pub mod memory;
pub mod object;
pub mod syscall;

use bruh_core::{Error, Result};

pub use bruh_core::{GuestPhys, GuestVirt};
pub use device::{SyscallDevice, SyscallOp, SyscallTraceEntry};
pub use heap::GuestHeap;
pub use memory::{GuestMemoryManager, MemoryProtect, MemoryRegion};
pub use object::{
    AddressSpaceObject, EventObject, Handle, KernelObject, ObjectKind, ObjectTable,
    SemaphoreObject, ThreadObject, VfsMountObject,
};
pub use syscall::{BootInfo, ImportStubEntry, KernelState, MountInfo, Syscall, SyscallResult};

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
