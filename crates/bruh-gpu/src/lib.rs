//! GPU-Grundlagen. Der PM4-Decoder kommt in Phase 3, nach research.md Frage 2/3.
//! Hier liegen nur Typen, die Frontend und Tests jetzt schon brauchen.

pub mod framebuffer;

use bruh_core::{Error, Result};

pub use bruh_core::GuestPhys;

/// Rohdaten eines Command-Buffers in 32-Bit-DWORDS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandBuffer<'a> {
    pub dwords: &'a [u32],
}

impl<'a> CommandBuffer<'a> {
    pub const fn new(dwords: &'a [u32]) -> Self {
        Self { dwords }
    }

    pub fn len(&self) -> usize {
        self.dwords.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dwords.is_empty()
    }
}

/// PM4-Pakettyp aus den oberen zwei Bits des Headers (⚠ verifizieren).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketType {
    RegisterWrite,
    Packet,
    Nop,
    Unknown(u8),
}

impl PacketType {
    pub fn from_header(header: u32) -> Self {
        match (header >> 30) as u8 {
            0 => Self::RegisterWrite,
            1 => Self::Packet,
            2 => Self::Nop,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderOp {
    Clear,
    Draw,
    Present,
}

/// Platzhalter: echte Dekodierung folgt erst nach verifiziertem Opcode-Table.
pub fn decode_packet(_header: u32, _payload: &[u32]) -> Result<RenderOp> {
    Err(Error::Unsupported("PM4-Dekodierung kommt in Phase 3"))
}

/// Beschreibung eines linearen RGBA8-Scanout-Buffers im Gast-RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scanout {
    pub gpa: GuestPhys,
    pub width: u32,
    pub height: u32,
    pub pitch_bytes: u32,
}

impl Scanout {
    pub const fn rgba8(gpa: GuestPhys, width: u32, height: u32) -> Self {
        Self {
            gpa,
            width,
            height,
            pitch_bytes: width * 4,
        }
    }

    pub const fn byte_len(&self) -> usize {
        (self.pitch_bytes as usize) * (self.height as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_buffer_laenge() {
        let buf = CommandBuffer::new(&[1, 2, 3]);
        assert_eq!(buf.len(), 3);
        assert!(!buf.is_empty());
        assert!(CommandBuffer::new(&[]).is_empty());
    }

    #[test]
    fn pakettyp_aus_header() {
        assert_eq!(PacketType::from_header(0b00 << 30), PacketType::RegisterWrite);
        assert_eq!(PacketType::from_header(0b01 << 30), PacketType::Packet);
        assert_eq!(PacketType::from_header(0b10 << 30), PacketType::Nop);
        assert_eq!(PacketType::from_header(0b11 << 30), PacketType::Unknown(3));
    }

    #[test]
    fn decoder_ist_noch_nicht_implementiert() {
        assert_eq!(
            decode_packet(0, &[]),
            Err(Error::Unsupported("PM4-Dekodierung kommt in Phase 3"))
        );
    }

    #[test]
    fn scanout_rgba8_berechnet_pitch_und_laenge() {
        let s = Scanout::rgba8(GuestPhys::new(0x4000), 32, 32);
        assert_eq!(s.pitch_bytes, 128);
        assert_eq!(s.byte_len(), 4096);
    }
}
