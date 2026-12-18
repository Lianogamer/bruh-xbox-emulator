//! Einfacher MMIO/IO-Bus für Phase 2.
//! Phase 1 behandelte Exits im Backend; ab hier dispatcht die Machine.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{GuestPhys, Result};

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
        Ok(BusResult::Unhandled)
    }

    pub fn mmio_read(&mut self, addr: GuestPhys, size: u8) -> Result<BusResult> {
        for dev in &mut self.mmio {
            match dev.mmio_read(addr, size)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Ok(BusResult::Unhandled)
    }

    pub fn io_write(&mut self, port: u16, size: u8, value: u32) -> Result<BusResult> {
        for dev in &mut self.io {
            match dev.io_write(port, size, value)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Ok(BusResult::Unhandled)
    }

    pub fn io_read(&mut self, port: u16, size: u8) -> Result<BusResult> {
        for dev in &mut self.io {
            match dev.io_read(port, size)? {
                BusResult::Unhandled => {}
                handled => return Ok(handled),
            }
        }
        Ok(BusResult::Unhandled)
    }
}

pub const DEBUGCALL_PORT: u16 = 0x00fd;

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
        if port == DEBUGCALL_PORT {
            self.writes.push((port, value, size));
            return Ok(BusResult::Handled(0));
        }
        Ok(BusResult::Unhandled)
    }
}

/// Minimaler MMIO-Present/Status-Device (POC): 0x10000.
#[derive(Default)]
pub struct PresentMmio {
    pub writes: Vec<(u64, u64, u8)>,
    pub read_value: u64,
}

impl MmioDevice for PresentMmio {
    fn name(&self) -> &'static str {
        "present-mmio"
    }

    fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        if addr.0 == 0x0001_0000 {
            self.writes.push((addr.0, value, size));
            return Ok(BusResult::Handled(0));
        }
        Ok(BusResult::Unhandled)
    }

    fn mmio_read(&mut self, addr: GuestPhys, _size: u8) -> Result<BusResult> {
        if addr.0 == 0x0001_0000 {
            return Ok(BusResult::Handled(self.read_value));
        }
        Ok(BusResult::Unhandled)
    }
}

impl<T: MmioDevice> MmioDevice for Rc<RefCell<T>> {
    fn name(&self) -> &'static str { "shared-mmio" }
    fn mmio_read(&mut self, addr: GuestPhys, size: u8) -> Result<BusResult> {
        self.borrow_mut().mmio_read(addr, size)
    }
    fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        self.borrow_mut().mmio_write(addr, size, value)
    }
}

impl<T: IoDevice> IoDevice for Rc<RefCell<T>> {
    fn name(&self) -> &'static str { "shared-io" }
    fn io_read(&mut self, port: u16, size: u8) -> Result<BusResult> {
        self.borrow_mut().io_read(port, size)
    }
    fn io_write(&mut self, port: u16, size: u8, value: u32) -> Result<BusResult> {
        self.borrow_mut().io_write(port, size, value)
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
        assert_eq!(bus.io_write(0x80, 1, 0).unwrap(), BusResult::Unhandled);
    }

    #[test]
    fn present_mmio_nimmt_0x10000() {
        let mut bus = Bus::new();
        bus.add_mmio(Box::new(PresentMmio { writes: Vec::new(), read_value: 0x55 }));
        assert_eq!(bus.mmio_write(GuestPhys::new(0x10000), 4, 0xdead_beef).unwrap(), BusResult::Handled(0));
        assert_eq!(bus.mmio_read(GuestPhys::new(0x10000), 4).unwrap(), BusResult::Handled(0x55));
        assert_eq!(bus.mmio_read(GuestPhys::new(0x20000), 4).unwrap(), BusResult::Unhandled);
    }
}
