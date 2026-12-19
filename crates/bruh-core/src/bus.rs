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
pub const DEBUGCALL_ARG_PORT: u16 = 0x00fc;
pub const DEBUGCON_PORT: u16 = 0x00e9;

/// Minimaler Debugcall-Vertrag für eigene Testgäste (Port 0xFD / 0xFC).
/// - OUT 0xFC, EAX: Argument setzen (arg0).
/// - OUT 0xFD, AL: Funktions-ID (Low-Byte) auslösen.
/// - IN  AL/AX/EAX, 0xFD: letztes Debugcall-Ergebnis lesen.
/// - IN  AL/AX/EAX, 0xFC: aktuelles arg0 lesen.
///
/// Register-Konvention (später): AL=Fn, EBX/ECX/EDX=args, EAX=return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugCall {
    Nop,
    Ping,
    GetApiVersion,
    EchoArg,
    Unknown(u8),
}

impl DebugCall {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0x00 => Self::Nop,
            0x01 => Self::Ping,
            0x02 => Self::GetApiVersion,
            0x03 => Self::EchoArg,
            other => Self::Unknown(other),
        }
    }

    pub fn id(self) -> u8 {
        match self {
            Self::Nop => 0x00,
            Self::Ping => 0x01,
            Self::GetApiVersion => 0x02,
            Self::EchoArg => 0x03,
            Self::Unknown(v) => v,
        }
    }
}

/// Einfaches Log-Device für Debug-IO-Ports.
#[derive(Default)]
pub struct DebugPort {
    pub writes: Vec<(u16, u32, u8)>,
    pub last_result: u32,
    pub arg0: u32,
}

impl IoDevice for DebugPort {
    fn name(&self) -> &'static str {
        "debug-port"
    }

    fn io_write(&mut self, port: u16, size: u8, value: u32) -> Result<BusResult> {
        if port == DEBUGCALL_ARG_PORT {
            self.arg0 = value;
            return Ok(BusResult::Handled(0));
        }
        if port == DEBUGCALL_PORT {
            self.writes.push((port, value, size));
            let call = DebugCall::from_u8((value & 0xff) as u8);
            self.last_result = match call {
                DebugCall::Nop => 0,
                DebugCall::Ping => 0xB000_0001, // "BRUH" ping ack v1
                DebugCall::GetApiVersion => 0x0000_0001,
                DebugCall::EchoArg => self.arg0,
                DebugCall::Unknown(_) => 0xffff_ffff,
            };
            return Ok(BusResult::Handled(0));
        }
        Ok(BusResult::Unhandled)
    }

    fn io_read(&mut self, port: u16, _size: u8) -> Result<BusResult> {
        if port == DEBUGCALL_ARG_PORT {
            return Ok(BusResult::Handled(self.arg0 as u64));
        }
        if port == DEBUGCALL_PORT {
            return Ok(BusResult::Handled(self.last_result as u64));
        }
        Ok(BusResult::Unhandled)
    }
}

impl DebugPort {
    pub fn calls(&self) -> impl Iterator<Item = DebugCall> + '_ {
        self.writes
            .iter()
            .map(|(_, value, _)| DebugCall::from_u8(*value as u8))
    }
}

pub const PRESENT_MMIO_BASE: u64 = 0x0001_0000;
pub const PRESENT_REG_CONTROL: u64 = PRESENT_MMIO_BASE;
pub const PRESENT_REG_FB_GPA_LO: u64 = PRESENT_MMIO_BASE + 0x4;
pub const PRESENT_REG_FB_GPA_HI: u64 = PRESENT_MMIO_BASE + 0x8;
pub const PRESENT_REG_WIDTH: u64 = PRESENT_MMIO_BASE + 0xC;
pub const PRESENT_REG_HEIGHT: u64 = PRESENT_MMIO_BASE + 0x10;
pub const PRESENT_REG_PITCH: u64 = PRESENT_MMIO_BASE + 0x14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresentEvent {
    pub scanout_gpa: u64,
    pub width: u32,
    pub height: u32,
    pub pitch_bytes: u32,
    pub present_count: u64,
}

/// Minimaler MMIO-Present/Scanout-Device (POC).
/// Registerlayout (32-bit): +0x00 control/trigger, +0x04 fb_gpa_lo, +0x08 fb_gpa_hi,
/// +0x0c width, +0x10 height, +0x14 pitch_bytes.
#[derive(Default)]
pub struct PresentMmio {
    pub writes: Vec<(u64, u64, u8)>,
    pub read_value: u64,
    pub scanout_gpa: u64,
    pub scanout_width: u32,
    pub scanout_height: u32,
    pub scanout_pitch_bytes: u32,
    pub present_count: u64,
    pub events: Vec<PresentEvent>,
}

impl PresentMmio {
    pub fn with_scanout(scanout_gpa: u64, scanout_width: u32, scanout_height: u32) -> Self {
        Self {
            writes: Vec::new(),
            read_value: 0,
            scanout_gpa,
            scanout_width,
            scanout_height,
            scanout_pitch_bytes: scanout_width.saturating_mul(4),
            present_count: 0,
            events: Vec::new(),
        }
    }

    pub fn has_scanout(&self) -> bool {
        self.scanout_width > 0 && self.scanout_height > 0
    }

    pub fn snapshot_event(&self) -> PresentEvent {
        PresentEvent {
            scanout_gpa: self.scanout_gpa,
            width: self.scanout_width,
            height: self.scanout_height,
            pitch_bytes: self.scanout_pitch_bytes,
            present_count: self.present_count,
        }
    }
}

pub const GPU_POC_MMIO_BASE: u64 = 0x0002_0000;
pub const GPU_REG_CMD_GPA_LO: u64 = GPU_POC_MMIO_BASE;
pub const GPU_REG_CMD_GPA_HI: u64 = GPU_POC_MMIO_BASE + 0x04;
pub const GPU_REG_CMD_LEN_DWORDS: u64 = GPU_POC_MMIO_BASE + 0x08;
pub const GPU_REG_DOORBELL: u64 = GPU_POC_MMIO_BASE + 0x0c;
pub const GPU_REG_STATUS: u64 = GPU_POC_MMIO_BASE + 0x10; // bits: [0]=busy, [31:16]=last_error
pub const GPU_REG_EXECUTED: u64 = GPU_POC_MMIO_BASE + 0x14;
pub const GPU_REG_PRESENT_COUNT: u64 = GPU_POC_MMIO_BASE + 0x18;
// Ringbuffer-POC (optional): wenn ring_size_dwords != 0, wird Ring konsumiert.
pub const GPU_REG_RING_GPA_LO: u64 = GPU_POC_MMIO_BASE + 0x20;
pub const GPU_REG_RING_GPA_HI: u64 = GPU_POC_MMIO_BASE + 0x24;
pub const GPU_REG_RING_SIZE_DWORDS: u64 = GPU_POC_MMIO_BASE + 0x28;
pub const GPU_REG_RING_READ_PTR: u64 = GPU_POC_MMIO_BASE + 0x2c;
pub const GPU_REG_RING_WRITE_PTR: u64 = GPU_POC_MMIO_BASE + 0x30;
pub const GPU_REG_FENCE_VALUE: u64 = GPU_POC_MMIO_BASE + 0x34;
pub const GPU_REG_COMPLETED_FENCE: u64 = GPU_POC_MMIO_BASE + 0x38;

/// POC-GPU-MMIO: linearer Cmd-Buffer oder Ringbuffer (read/write ptr) + Doorbell.
/// Host/CLI führt bei Doorbell den POC-Software-GPU-Command-Processor aus.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct GpuPocMmio {
    pub cmd_gpa: u64,
    pub cmd_len_dwords: u32,
    pub doorbell_count: u32,
    pub executed_cmds: u32,
    pub present_count: u32,
    pub last_error: u32,
    pub pending: bool,
    pub busy: bool,
    // ringbuffer
    pub ring_gpa: u64,
    pub ring_size_dwords: u32,
    pub ring_read_ptr: u32,
    pub ring_write_ptr: u32,
    pub fence_value: u32,
    pub completed_fence: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuPocSubmission {
    Linear {
        gpa: u64,
        len_dwords: u32,
    },
    Ring {
        gpa: u64,
        size_dwords: u32,
        read_ptr: u32,
        write_ptr: u32,
    },
}

impl GpuPocMmio {
    pub fn take_pending(&mut self) -> Option<GpuPocSubmission> {
        if !self.pending {
            return None;
        }
        self.pending = false;
        if self.ring_size_dwords != 0 {
            Some(GpuPocSubmission::Ring {
                gpa: self.ring_gpa,
                size_dwords: self.ring_size_dwords,
                read_ptr: self.ring_read_ptr,
                write_ptr: self.ring_write_ptr,
            })
        } else {
            Some(GpuPocSubmission::Linear {
                gpa: self.cmd_gpa,
                len_dwords: self.cmd_len_dwords,
            })
        }
    }
}

impl MmioDevice for GpuPocMmio {
    fn name(&self) -> &'static str {
        "gpu-poc-mmio"
    }
    fn mmio_read(&mut self, addr: GuestPhys, size: u8) -> Result<BusResult> {
        if size != 4 {
            return Ok(BusResult::Unhandled);
        }
        let v = match addr.0 {
            GPU_REG_CMD_GPA_LO => self.cmd_gpa as u32,
            GPU_REG_CMD_GPA_HI => (self.cmd_gpa >> 32) as u32,
            GPU_REG_CMD_LEN_DWORDS => self.cmd_len_dwords,
            GPU_REG_DOORBELL => self.doorbell_count,
            GPU_REG_STATUS => ((self.last_error & 0xffff) << 16) | (self.busy as u32),
            GPU_REG_EXECUTED => self.executed_cmds,
            GPU_REG_PRESENT_COUNT => self.present_count,
            GPU_REG_RING_GPA_LO => self.ring_gpa as u32,
            GPU_REG_RING_GPA_HI => (self.ring_gpa >> 32) as u32,
            GPU_REG_RING_SIZE_DWORDS => self.ring_size_dwords,
            GPU_REG_RING_READ_PTR => self.ring_read_ptr,
            GPU_REG_RING_WRITE_PTR => self.ring_write_ptr,
            GPU_REG_FENCE_VALUE => self.fence_value,
            GPU_REG_COMPLETED_FENCE => self.completed_fence,
            _ => return Ok(BusResult::Unhandled),
        };
        Ok(BusResult::Handled(v as u64))
    }
    fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        if size != 4 {
            return Ok(BusResult::Unhandled);
        }
        match addr.0 {
            GPU_REG_CMD_GPA_LO => {
                self.cmd_gpa = (self.cmd_gpa & !0xffff_ffff) | (value as u32 as u64);
                Ok(BusResult::Handled(0))
            }
            GPU_REG_CMD_GPA_HI => {
                self.cmd_gpa = (self.cmd_gpa & 0xffff_ffff) | (value << 32);
                Ok(BusResult::Handled(0))
            }
            GPU_REG_CMD_LEN_DWORDS => {
                self.cmd_len_dwords = value as u32;
                Ok(BusResult::Handled(0))
            }
            GPU_REG_DOORBELL => {
                if value != 0 {
                    self.doorbell_count = self.doorbell_count.wrapping_add(1);
                    // Ring mode: nur wenn size!=0; bei power-of-two zusätzlich Overrun vorab markieren
                    if self.ring_size_dwords != 0 && self.ring_size_dwords.is_power_of_two() {
                        let available = self.ring_write_ptr.wrapping_sub(self.ring_read_ptr);
                        if available > self.ring_size_dwords {
                            self.last_error = 3; // overrun
                            self.pending = false;
                            return Ok(BusResult::Handled(0));
                        }
                    }
                    self.pending = true;
                }
                Ok(BusResult::Handled(0))
            }
            GPU_REG_RING_GPA_LO => {
                self.ring_gpa = (self.ring_gpa & !0xffff_ffff) | (value as u32 as u64);
                Ok(BusResult::Handled(0))
            }
            GPU_REG_RING_GPA_HI => {
                self.ring_gpa = (self.ring_gpa & 0xffff_ffff) | (value << 32);
                Ok(BusResult::Handled(0))
            }
            GPU_REG_RING_SIZE_DWORDS => {
                self.ring_size_dwords = value as u32;
                Ok(BusResult::Handled(0))
            }
            GPU_REG_RING_READ_PTR => {
                self.ring_read_ptr = value as u32;
                Ok(BusResult::Handled(0))
            }
            GPU_REG_RING_WRITE_PTR => {
                self.ring_write_ptr = value as u32;
                Ok(BusResult::Handled(0))
            }
            GPU_REG_FENCE_VALUE => {
                self.fence_value = value as u32;
                Ok(BusResult::Handled(0))
            }
            // COMPLETED_FENCE ist read-only
            _ => Ok(BusResult::Unhandled),
        }
    }
}

/// Einfaches Debug-Console-Device (Port 0xE9), sammelt ausgegebene Bytes.
#[derive(Default)]
pub struct DebugCon {
    pub bytes: Vec<u8>,
}

impl IoDevice for DebugCon {
    fn name(&self) -> &'static str {
        "debugcon"
    }
    fn io_write(&mut self, port: u16, _size: u8, value: u32) -> Result<BusResult> {
        if port == DEBUGCON_PORT {
            self.bytes.push((value & 0xff) as u8);
            return Ok(BusResult::Handled(0));
        }
        Ok(BusResult::Unhandled)
    }
}

impl MmioDevice for PresentMmio {
    fn name(&self) -> &'static str {
        "present-mmio"
    }

    fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        match addr.0 {
            PRESENT_REG_CONTROL => {
                self.writes.push((addr.0, value, size));
                if value & 0x1 != 0 {
                    if self.scanout_pitch_bytes == 0 && self.scanout_width > 0 {
                        self.scanout_pitch_bytes = self.scanout_width.saturating_mul(4);
                    }
                    self.present_count += 1;
                    self.events.push(self.snapshot_event());
                }
                self.read_value = self.present_count;
                Ok(BusResult::Handled(0))
            }
            PRESENT_REG_FB_GPA_LO => {
                self.scanout_gpa =
                    (self.scanout_gpa & 0xffff_ffff_0000_0000) | (value as u32 as u64);
                Ok(BusResult::Handled(0))
            }
            PRESENT_REG_FB_GPA_HI => {
                self.scanout_gpa = (self.scanout_gpa & 0x0000_0000_ffff_ffff) | (value << 32);
                Ok(BusResult::Handled(0))
            }
            PRESENT_REG_WIDTH => {
                self.scanout_width = value as u32;
                Ok(BusResult::Handled(0))
            }
            PRESENT_REG_HEIGHT => {
                self.scanout_height = value as u32;
                Ok(BusResult::Handled(0))
            }
            PRESENT_REG_PITCH => {
                self.scanout_pitch_bytes = value as u32;
                Ok(BusResult::Handled(0))
            }
            _ => Ok(BusResult::Unhandled),
        }
    }

    fn mmio_read(&mut self, addr: GuestPhys, _size: u8) -> Result<BusResult> {
        let v = match addr.0 {
            PRESENT_REG_CONTROL => self.read_value,
            PRESENT_REG_FB_GPA_LO => self.scanout_gpa as u32 as u64,
            PRESENT_REG_FB_GPA_HI => (self.scanout_gpa >> 32) & 0xffff_ffff,
            PRESENT_REG_WIDTH => self.scanout_width as u64,
            PRESENT_REG_HEIGHT => self.scanout_height as u64,
            PRESENT_REG_PITCH => self.scanout_pitch_bytes as u64,
            _ => return Ok(BusResult::Unhandled),
        };
        Ok(BusResult::Handled(v))
    }
}

impl<T: MmioDevice> MmioDevice for Rc<RefCell<T>> {
    fn name(&self) -> &'static str {
        "shared-mmio"
    }
    fn mmio_read(&mut self, addr: GuestPhys, size: u8) -> Result<BusResult> {
        self.borrow_mut().mmio_read(addr, size)
    }
    fn mmio_write(&mut self, addr: GuestPhys, size: u8, value: u64) -> Result<BusResult> {
        self.borrow_mut().mmio_write(addr, size, value)
    }
}

impl<T: IoDevice> IoDevice for Rc<RefCell<T>> {
    fn name(&self) -> &'static str {
        "shared-io"
    }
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
        bus.add_mmio(Box::new(PresentMmio {
            read_value: 0x55,
            ..PresentMmio::default()
        }));
        assert_eq!(
            bus.mmio_write(GuestPhys::new(0x10000), 4, 0xdead_beef)
                .unwrap(),
            BusResult::Handled(0)
        );
        // Control-Read gibt present_count zurück (Trigger-Bit war gesetzt).
        assert_eq!(
            bus.mmio_read(GuestPhys::new(0x10000), 4).unwrap(),
            BusResult::Handled(1)
        );
        assert_eq!(
            bus.mmio_read(GuestPhys::new(0x20000), 4).unwrap(),
            BusResult::Unhandled
        );
    }

    #[test]
    fn present_mmio_scanout_register() {
        let mut dev = PresentMmio::default();
        assert_eq!(
            dev.mmio_write(GuestPhys::new(PRESENT_REG_FB_GPA_LO), 4, 0x4000)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            dev.mmio_write(GuestPhys::new(PRESENT_REG_WIDTH), 4, 32)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            dev.mmio_write(GuestPhys::new(PRESENT_REG_HEIGHT), 4, 32)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            dev.mmio_write(GuestPhys::new(PRESENT_REG_PITCH), 4, 128)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert!(dev.has_scanout());
        assert_eq!(dev.scanout_gpa, 0x4000);
        assert_eq!(
            dev.mmio_read(GuestPhys::new(PRESENT_REG_WIDTH), 4).unwrap(),
            BusResult::Handled(32)
        );
        assert_eq!(
            dev.mmio_read(GuestPhys::new(PRESENT_REG_PITCH), 4).unwrap(),
            BusResult::Handled(128)
        );
    }

    #[test]
    fn present_mmio_trigger_erzeugt_event_snapshot() {
        let mut dev = PresentMmio::default();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_FB_GPA_LO), 4, 0x4000)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_WIDTH), 4, 32)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_HEIGHT), 4, 16)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_PITCH), 4, 256)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_CONTROL), 4, 1)
            .unwrap();
        assert_eq!(dev.present_count, 1);
        assert_eq!(dev.events.len(), 1);
        let ev = dev.events[0];
        assert_eq!(ev.scanout_gpa, 0x4000);
        assert_eq!(ev.width, 32);
        assert_eq!(ev.height, 16);
        assert_eq!(ev.pitch_bytes, 256);
        assert_eq!(ev.present_count, 1);
    }

    #[test]
    fn present_mmio_default_pitch_bei_trigger() {
        let mut dev = PresentMmio::default();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_FB_GPA_LO), 4, 0x4000)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_WIDTH), 4, 32)
            .unwrap();
        dev.mmio_write(GuestPhys::new(PRESENT_REG_HEIGHT), 4, 16)
            .unwrap();
        // Pitch absichtlich nicht gesetzt -> soll bei Present auf width*4 fallen.
        dev.mmio_write(GuestPhys::new(PRESENT_REG_CONTROL), 4, 1)
            .unwrap();
        let ev = dev.events[0];
        assert_eq!(ev.pitch_bytes, 128);
        assert_eq!(dev.scanout_pitch_bytes, 128);
    }

    #[test]
    fn debugcon_sammelt_bytes() {
        let mut bus = Bus::new();
        bus.add_io(Box::new(DebugCon::default()));
        assert_eq!(
            bus.io_write(DEBUGCON_PORT, 1, b'H' as u32).unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            bus.io_write(DEBUGCON_PORT, 1, b'i' as u32).unwrap(),
            BusResult::Handled(0)
        );
    }

    #[test]
    fn debugcall_wird_dekodiert() {
        let mut port = DebugPort::default();
        let _ = port.io_write(DEBUGCALL_PORT, 1, 0x01).unwrap();
        let _ = port.io_write(DEBUGCALL_PORT, 1, 0xff).unwrap();
        let calls: Vec<_> = port.calls().collect();
        assert_eq!(calls, vec![DebugCall::Ping, DebugCall::Unknown(0xff)]);
    }

    #[test]
    fn debugcall_read_gibt_letztes_resultat() {
        let mut bus = Bus::new();
        bus.add_io(Box::new(DebugPort::default()));
        assert_eq!(
            bus.io_write(DEBUGCALL_PORT, 1, DebugCall::GetApiVersion.id() as u32)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            bus.io_read(DEBUGCALL_PORT, 4).unwrap(),
            BusResult::Handled(0x0000_0001)
        );
    }

    #[test]
    fn debugcall_arg_roundtrip() {
        let mut bus = Bus::new();
        bus.add_io(Box::new(DebugPort::default()));
        assert_eq!(
            bus.io_write(DEBUGCALL_ARG_PORT, 4, 0x2A).unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            bus.io_write(DEBUGCALL_PORT, 1, DebugCall::EchoArg.id() as u32)
                .unwrap(),
            BusResult::Handled(0)
        );
        assert_eq!(
            bus.io_read(DEBUGCALL_PORT, 4).unwrap(),
            BusResult::Handled(0x2A)
        );
    }

    #[test]
    fn gpu_poc_ring_fence_and_overrun() {
        let mut dev = GpuPocMmio::default();
        // configure ring (power-of-two)
        dev.mmio_write(GuestPhys(GPU_REG_RING_GPA_LO), 4, 0x1000)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_RING_SIZE_DWORDS), 4, 8)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_RING_READ_PTR), 4, 0)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_RING_WRITE_PTR), 4, 4)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_FENCE_VALUE), 4, 0x55)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_DOORBELL), 4, 2).unwrap();
        let sub = dev.take_pending().unwrap();
        match sub {
            GpuPocSubmission::Ring {
                gpa,
                size_dwords,
                read_ptr,
                write_ptr,
            } => {
                assert_eq!(gpa, 0x1000);
                assert_eq!(size_dwords, 8);
                assert_eq!(read_ptr, 0);
                assert_eq!(write_ptr, 4);
            }
            _ => panic!("expected ring"),
        }
        // fence readback
        assert_eq!(
            dev.mmio_read(GuestPhys(GPU_REG_FENCE_VALUE), 4).unwrap(),
            BusResult::Handled(0x55)
        );
        // overrun: available > size
        dev.mmio_write(GuestPhys(GPU_REG_RING_READ_PTR), 4, 0)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_RING_WRITE_PTR), 4, 16)
            .unwrap();
        dev.mmio_write(GuestPhys(GPU_REG_DOORBELL), 4, 2).unwrap();
        assert!(dev.take_pending().is_none());
        assert_eq!(dev.last_error, 3);
    }
}
