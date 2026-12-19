//! PM4-Format-Layer (Parser/Strukturen), ohne POC-/Hardware-Semantik.
//! Hardware-verifizierte Opcode-Tabellen folgen später (Phase 3).

use bruh_core::{Error, Result};

/// PM4-Pakettyp aus den oberen zwei Bits des Headers (best-effort, zu verifizieren).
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

/// Generischer PM4-Type-3-Header (Format-Parser).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Type3Packet {
    pub opcode: u8,
    /// POC/Format-Count: Anzahl Payload-Dwords nach dem Header.
    pub count: u16,
}

pub fn parse_type3_header(header: u32) -> Option<Type3Packet> {
    if PacketType::from_header(header) != PacketType::Packet {
        return None;
    }
    let count = ((header >> 16) & 0x3fff) as u16;
    let opcode = ((header >> 8) & 0xff) as u8;
    Some(Type3Packet { opcode, count })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketView<'a> {
    pub header: u32,
    pub packet: Type3Packet,
    pub payload: &'a [u32],
}

/// Iteriert rohe dword-Streams als Type3-Pakete (Format-Layer).
pub fn iter_type3_packets<'a>(
    dwords: &'a [u32],
) -> impl Iterator<Item = Result<PacketView<'a>>> + 'a {
    let mut i = 0usize;
    std::iter::from_fn(move || {
        if i >= dwords.len() {
            return None;
        }
        let header = dwords[i];
        let Some(packet) = parse_type3_header(header) else {
            return Some(Err(Error::Parse("ungültiger PM4-Header")));
        };
        let count = packet.count as usize;
        let start = i + 1;
        let end = match start.checked_add(count) {
            Some(v) => v,
            None => return Some(Err(Error::Parse("overflow"))),
        };
        let Some(payload) = dwords.get(start..end) else {
            return Some(Err(Error::Parse("PM4 payload truncated")));
        };
        i = end;
        Some(Ok(PacketView {
            header,
            packet,
            payload,
        }))
    })
}

/// Platzhalter: echte Hardware-PM4-Dekodierung folgt nach verifiziertem Opcode-Table.
pub fn decode_packet(_header: u32, _payload: &[u32]) -> Result<RenderOp> {
    Err(Error::Unsupported("PM4-Dekodierung kommt in Phase 3"))
}
