use bruh_core::{Error, GuestVirt, Result};

/// Einfacher Bump-Heap (POC) für Gast-Adressraum-Allokation.
/// Kein Free, keine Seitentabellen – nur für frühe Syscall/Thread-Tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestHeap {
    base: GuestVirt,
    end: GuestVirt,
    cursor: GuestVirt,
}

impl GuestHeap {
    pub fn new(base: GuestVirt, size: u64) -> Result<Self> {
        let end = base
            .0
            .checked_add(size)
            .ok_or(Error::InvalidAddress(base.0))?;
        Ok(Self {
            base,
            end: GuestVirt(end),
            cursor: base,
        })
    }

    pub fn base(&self) -> GuestVirt {
        self.base
    }

    pub fn end(&self) -> GuestVirt {
        self.end
    }

    pub fn used(&self) -> u64 {
        self.cursor.0.saturating_sub(self.base.0)
    }

    pub fn remaining(&self) -> u64 {
        self.end.0.saturating_sub(self.cursor.0)
    }

    pub fn alloc(&mut self, size: u64, align: u64) -> Result<GuestVirt> {
        if align == 0 || !align.is_power_of_two() {
            return Err(Error::Unsupported("Heap-Alignment muss Potenz von 2 sein"));
        }
        let aligned = align_up(self.cursor.0, align).ok_or(Error::OutOfBounds {
            addr: self.cursor.0,
            len: size,
        })?;
        let next = aligned.checked_add(size).ok_or(Error::OutOfBounds {
            addr: aligned,
            len: size,
        })?;
        if next > self.end.0 {
            return Err(Error::OutOfBounds {
                addr: aligned,
                len: size,
            });
        }
        self.cursor = GuestVirt(next);
        Ok(GuestVirt(aligned))
    }
}

fn align_up(value: u64, align: u64) -> Option<u64> {
    let mask = align - 1;
    value.checked_add(mask).map(|v| v & !mask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_align_und_bounds() {
        let mut heap = GuestHeap::new(GuestVirt(0x1000), 0x100).unwrap();
        let a = heap.alloc(8, 0x10).unwrap();
        let b = heap.alloc(4, 0x10).unwrap();
        assert_eq!(a, GuestVirt(0x1000));
        assert_eq!(b, GuestVirt(0x1010));
        assert!(heap.alloc(0x1000, 0x10).is_err());
    }

    #[test]
    fn align_muss_potenz_von_2_sein() {
        let mut heap = GuestHeap::new(GuestVirt(0x1000), 0x100).unwrap();
        assert!(heap.alloc(8, 3).is_err());
    }
}
