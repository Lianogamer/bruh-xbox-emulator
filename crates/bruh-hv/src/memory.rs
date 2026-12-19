use bruh_core::{Error, GuestVirt, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryProtect(pub u32);

impl MemoryProtect {
    pub const NONE: Self = Self(0);
    pub const R: Self = Self(1);
    pub const W: Self = Self(2);
    pub const RW: Self = Self(3);
    pub const RX: Self = Self(5);
    pub const RWX: Self = Self(7);

    pub fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegion {
    pub base: GuestVirt,
    pub size: u64,
    pub protect: MemoryProtect,
    pub label: String,
}

/// POC-Memory-Manager (nur Metadaten, keine echten Page-Table-Aenderungen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestMemoryManager {
    pub page_size: u64,
    pub regions: Vec<MemoryRegion>,
}

impl GuestMemoryManager {
    pub fn new(page_size: u64) -> Result<Self> {
        if page_size == 0 || !page_size.is_power_of_two() {
            return Err(Error::Parse("page_size muss Potenz von 2 sein"));
        }
        Ok(Self {
            page_size,
            regions: Vec::new(),
        })
    }

    fn align_up(v: u64, a: u64) -> Result<u64> {
        if a == 0 || !a.is_power_of_two() {
            return Err(Error::Parse("alignment ungueltig"));
        }
        v.checked_add(a - 1)
            .map(|x| x & !(a - 1))
            .ok_or(Error::OutOfBounds { addr: v, len: a })
    }

    fn range_overlaps(a_base: u64, a_size: u64, b_base: u64, b_size: u64) -> bool {
        let a_end = a_base.saturating_add(a_size);
        let b_end = b_base.saturating_add(b_size);
        a_base < b_end && b_base < a_end
    }

    pub fn reserve_fixed(
        &mut self,
        base: GuestVirt,
        size: u64,
        protect: MemoryProtect,
        label: impl Into<String>,
    ) -> Result<()> {
        if size == 0 {
            return Err(Error::Parse("region size ist 0"));
        }
        let base_v = base.0;
        let size = Self::align_up(size, self.page_size)?;
        let end = base_v.checked_add(size).ok_or(Error::OutOfBounds {
            addr: base_v,
            len: size,
        })?;
        for r in &self.regions {
            if Self::range_overlaps(base_v, size, r.base.0, r.size) {
                return Err(Error::Parse("memory region overlap"));
            }
        }
        let _ = end;
        self.regions.push(MemoryRegion {
            base,
            size,
            protect,
            label: label.into(),
        });
        Ok(())
    }

    pub fn query(&self, addr: GuestVirt) -> Option<&MemoryRegion> {
        self.regions
            .iter()
            .find(|r| addr.0 >= r.base.0 && addr.0 < r.base.0.saturating_add(r.size))
    }

    pub fn protect(&mut self, base: GuestVirt, size: u64, protect: MemoryProtect) -> Result<()> {
        let size = Self::align_up(size, self.page_size)?;
        let end = base.0.checked_add(size).ok_or(Error::OutOfBounds {
            addr: base.0,
            len: size,
        })?;
        let mut found = false;
        for r in &mut self.regions {
            let r_end = r.base.0.saturating_add(r.size);
            let inside = base.0 >= r.base.0 && end <= r_end;
            if inside {
                r.protect = protect;
                found = true;
                break;
            }
        }
        if !found {
            return Err(Error::InvalidAddress(base.0));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_and_query_region() {
        let mut mm = GuestMemoryManager::new(0x1000).unwrap();
        mm.reserve_fixed(GuestVirt(0x1000), 0x2000, MemoryProtect::RW, "heap")
            .unwrap();
        let r = mm.query(GuestVirt(0x1fff)).unwrap();
        assert_eq!(r.label, "heap");
        assert_eq!(r.protect, MemoryProtect::RW);
        assert!(mm.query(GuestVirt(0x3000)).is_none());
    }

    #[test]
    fn overlap_is_rejected() {
        let mut mm = GuestMemoryManager::new(0x1000).unwrap();
        mm.reserve_fixed(GuestVirt(0x1000), 0x2000, MemoryProtect::RW, "a")
            .unwrap();
        let err = mm
            .reserve_fixed(GuestVirt(0x2000), 0x1000, MemoryProtect::R, "b")
            .unwrap_err();
        assert_eq!(err, Error::Parse("memory region overlap"));
    }

    #[test]
    fn protect_updates_contained_region() {
        let mut mm = GuestMemoryManager::new(0x1000).unwrap();
        mm.reserve_fixed(GuestVirt(0x10000), 0x4000, MemoryProtect::RW, "code")
            .unwrap();
        mm.protect(GuestVirt(0x11000), 0x1000, MemoryProtect::RX)
            .unwrap();
        // POC: protect applies to whole containing region.
        let r = mm.query(GuestVirt(0x10000)).unwrap();
        assert_eq!(r.protect, MemoryProtect::RX);
    }

    #[test]
    fn invalid_page_size_rejected() {
        let err = GuestMemoryManager::new(0).unwrap_err();
        assert_eq!(err, Error::Parse("page_size muss Potenz von 2 sein"));
    }
}
