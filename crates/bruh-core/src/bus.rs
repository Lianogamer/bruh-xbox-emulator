//! Einfacher MMIO/IO-Bus für Phase 2.
//! Phase 1 behandelte Exits im Backend; ab hier dispatcht die Machine.

use crate::{Error, GuestPhys, Result};

/// Ergebnis eines MMIO/IO-Zugriffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusResult {
    /// Zugriff behandelt, optional Rückgabewert (für Reads).
    Handled(u64),
    /// Nicht zuständig.
    Unhandled,
}

/// Gerät auf dem MMIO-Bus.
pub trait MmioDevice {
    fn name(&self) -> &'static str;
    fn mmio_read(&mut self, _addr: GuestPhys, _size: u8) -> Result<BusResult> {
        Ok(BusResult::Unhandled)
    }
    fn mmio_write(&mut self, _addr: GuestPhys, _size: u8, _value: u64) -> Result<BusResult> {
        Ok(BusResult::Unhandled)
    }
}

/// Gerät auf dem IO-Port-Bus.
pub trait IoDevice {
    fn name(&self) -> &'static str;
    fn io_read(&mut self, _port: u16, _size: u8) -> Result<BusResult> {
        Ok(BusResult::Unhandled)
    }
    fn io_write(&mut self, _port: u16, _size: u8, _value: u32) -> Result<BusResult> {
        Ok(BusResult::Unhandled)
    }
}

/// Kleiner Bus mit linearer Geräteliste (reicht für frühe Phase).
#[derive(Default)]
pub struct Bus {
    mmio: Vec<Box<dyn MmioDevice>>,
    io: Vec<Box<dyn IoDevice>>,
}

impl Bus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_mmio(&mut self, device: Box<dyn MmioDevice>) {
        self.mmio.push(device);
    }

    pub fn add_io(&mut self, device: Box<dyn IoDevice>) {
        self.io.push(device);
    }

    pub fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        for dev in &mut self.mmio {
            match dev.mmio_write(addr, size, value)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Err(Error::InvalidAddress(addr.0))
    }

    pub fn mmio_read(&mut self, addr: GuestPhys, size: u8) -> Result<BusResult> {
        for dev in &mut self.mmio {
            match dev.mmio_read(addr, size)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Err(Error::InvalidAddress(addr.0))
    }

    pub fn io_write(&mut self, port: u16, size: u8, value: u32) -> Result<BusResult> {
        for dev in &mut self.io {
            match dev.io_write(port, size, value)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Err(Error::InvalidAddress(port as u64))
    }

    pub fn io_read(&mut self, port: u16, size: u8) -> Result<BusResult> {
        for dev in &mut self.io {
            match dev.io_read(port, size)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Err(Error::InvalidAddress(port as u64))
    }
}

/// Einfaches Log-Device für Debug-IO-Ports.
#[derive(Default)]
pub struct DebugPort {
    pub writes: Vec<(u16, u32, u8)>,
}

impl IoDevice for DebugPort {
    fn name(&self) -> &'static str {
        "debug-port"
    }

    fn io_write(&mut self, port: u16, size: u8, value: u32) -> Result<BusResult> {
        if port == 0xfd {
            self.writes.push((port, value, size));
            return Ok(BusResult::Handled(0));
        }
        Ok(BusResult::Unhandled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_port_nimmt_fd() {
        let mut bus = Bus::new();
        bus.add_io(Box::new(DebugPort::default()));
        assert_eq!(bus.io_write(0xfd, 1, 0x42).unwrap(), BusResult::Handled(0));
        assert!(bus.io_write(0x80, 1, 0).is_err());
    }
}
