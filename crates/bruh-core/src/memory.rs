use crate::error::{Error, Result};

/// Physische Gastadresse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GuestPhys(pub u64);

/// Virtuelle Gastadresse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GuestVirt(pub u64);

impl GuestPhys {
    pub const fn new(addr: u64) -> Self {
        Self(addr)
    }

    pub fn checked_add(self, offset: u64) -> Result<Self> {
        self.0
            .checked_add(offset)
            .map(Self)
            .ok_or(Error::InvalidAddress(self.0))
    }

    pub fn is_aligned(self, align: u64) -> bool {
        self.0.is_multiple_of(align)
    }
}

impl GuestVirt {
    pub const fn new(addr: u64) -> Self {
        Self(addr)
    }

    pub fn checked_add(self, offset: u64) -> Result<Self> {
        self.0
            .checked_add(offset)
            .map(Self)
            .ok_or(Error::InvalidAddress(self.0))
    }
}

/// Halboffene Region `[base, base + size)` im physischen Gastadressraum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRegion {
    pub base: GuestPhys,
    pub size: u64,
    pub name: &'static str,
}

impl MemoryRegion {
    pub const fn new(base: u64, size: u64, name: &'static str) -> Self {
        Self {
            base: GuestPhys(base),
            size,
            name,
        }
    }

    pub fn end(&self) -> Result<u64> {
        self.base
            .0
            .checked_add(self.size)
            .ok_or(Error::InvalidRegion)
    }

    pub fn contains(&self, addr: GuestPhys) -> bool {
        addr >= self.base && addr.0 < self.end().unwrap_or(u64::MAX)
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        let a_end = self.end().unwrap_or(u64::MAX);
        let b_end = other.end().unwrap_or(u64::MAX);
        self.base.0 < b_end && other.base.0 < a_end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_grenzen() {
        let r = MemoryRegion::new(0x1000, 0x100, "ram");
        assert!(r.contains(GuestPhys::new(0x1000)));
        assert!(r.contains(GuestPhys::new(0x10ff)));
        assert!(!r.contains(GuestPhys::new(0x1100)));
        assert_eq!(r.end().unwrap(), 0x1100);
    }

    #[test]
    fn ueberlauf_wird_abgefangen() {
        let r = MemoryRegion::new(u64::MAX - 4, 16, "bad");
        assert_eq!(r.end(), Err(Error::InvalidRegion));
        assert!(!r.overlaps(&MemoryRegion::new(0, 0x100, "ram")));
    }

    #[test]
    fn alignment() {
        assert!(GuestPhys::new(0x1000).is_aligned(0x1000));
        assert!(!GuestPhys::new(0x1001).is_aligned(0x1000));
        assert!(!GuestPhys::new(0x1000).is_aligned(0));
    }
}
