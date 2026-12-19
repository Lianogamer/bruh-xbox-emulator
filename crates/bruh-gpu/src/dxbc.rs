use bruh_core::{Error, Result};

use crate::ShaderIr;

pub const DXBC_MAGIC: &[u8; 4] = b"DXBC";

/// Minimal geparster DXBC-Container-Header (nur Eingabegrenze, kein Full-Parse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DxbcHeader {
    pub chunk_count: u32,
    pub total_size: u32,
}

/// Prueft DXBC-Magic und liest minimale Headerfelder.
/// Formatgrenzen sind bewusst klein gehalten; keine Chunk-/Shader-Semantik.
pub fn parse_dxbc_header(bytes: &[u8]) -> Result<DxbcHeader> {
    if bytes.len() < 28 {
        return Err(Error::Parse("DXBC header zu kurz"));
    }
    if &bytes[0..4] != DXBC_MAGIC {
        return Err(Error::Parse("DXBC magic fehlt"));
    }
    let chunk_count = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let total_size = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    if total_size as usize > bytes.len() {
        return Err(Error::Parse("DXBC total_size ausserhalb des Buffers"));
    }
    // chunk offsets table starts at 28, each 4 bytes
    let table_len = (chunk_count as usize)
        .checked_mul(4)
        .and_then(|n| n.checked_add(28))
        .ok_or(Error::Parse("DXBC chunk table overflow"))?;
    if table_len > bytes.len() {
        return Err(Error::Parse("DXBC chunk table ausserhalb des Buffers"));
    }
    Ok(DxbcHeader {
        chunk_count,
        total_size,
    })
}

/// POC-Toy-IL (NICHT DXBC): bewusst tiny, nur fuer Demo/Tests.
/// Format:
/// - [0xB1, r, g, b, a] => Solid RGBA
/// - [0xB2, tex_index]   => Textured(texture_index)
pub fn translate_toy_il(bytes: &[u8]) -> Result<ShaderIr> {
    match bytes.first().copied() {
        Some(0xB1) => {
            if bytes.len() < 5 {
                return Err(Error::Parse("toy IL solid payload zu kurz"));
            }
            Ok(ShaderIr::Solid {
                rgba: [bytes[1], bytes[2], bytes[3], bytes[4]],
            })
        }
        Some(0xB2) => {
            if bytes.len() < 2 {
                return Err(Error::Parse("toy IL textured payload zu kurz"));
            }
            Ok(ShaderIr::Textured {
                texture_index: bytes[1] as usize,
            })
        }
        Some(_) => Err(Error::Unsupported("unbekannter toy IL opcode")),
        None => Err(Error::Parse("toy IL leer")),
    }
}

/// Eingabegrenze: erkennt DXBC und lehnt echte Translation bewusst ab;
/// akzeptiert nur explizite Toy-IL fuer den POC-Pfad.
pub fn translate_shader_input_to_ir(bytes: &[u8]) -> Result<ShaderIr> {
    if bytes.starts_with(DXBC_MAGIC) {
        let _hdr = parse_dxbc_header(bytes)?;
        return Err(Error::Unsupported(
            "DXBC erkannt, aber Translation nicht implementiert (nur Toy-IL POC)",
        ));
    }
    translate_toy_il(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_dxbc(chunk_count: u32) -> Vec<u8> {
        let mut b = vec![0u8; 28 + (chunk_count as usize) * 4];
        b[0..4].copy_from_slice(b"DXBC");
        // total_size at 20
        let total = b.len() as u32;
        b[20..24].copy_from_slice(&total.to_le_bytes());
        // chunk_count at 24
        b[24..28].copy_from_slice(&chunk_count.to_le_bytes());
        b
    }

    #[test]
    fn parse_dxbc_header_minimal() {
        let b = minimal_dxbc(2);
        let h = parse_dxbc_header(&b).unwrap();
        assert_eq!(h.chunk_count, 2);
        assert_eq!(h.total_size, b.len() as u32);
    }

    #[test]
    fn parse_dxbc_header_rejects_bad_magic() {
        let mut b = minimal_dxbc(0);
        b[0] = b'X';
        let err = parse_dxbc_header(&b).unwrap_err();
        assert_eq!(err, Error::Parse("DXBC magic fehlt"));
    }

    #[test]
    fn parse_dxbc_header_rejects_truncated_table() {
        let mut b = minimal_dxbc(1);
        b.truncate(28); // missing chunk offset
        b[20..24].copy_from_slice(&28u32.to_le_bytes());
        let err = parse_dxbc_header(&b).unwrap_err();
        assert_eq!(err, Error::Parse("DXBC chunk table ausserhalb des Buffers"));
    }

    #[test]
    fn translate_toy_il_solid_and_textured() {
        let s = translate_toy_il(&[0xB1, 1, 2, 3, 4]).unwrap();
        assert_eq!(s, ShaderIr::Solid { rgba: [1, 2, 3, 4] });
        let t = translate_toy_il(&[0xB2, 7]).unwrap();
        assert_eq!(t, ShaderIr::Textured { texture_index: 7 });
    }

    #[test]
    fn translate_dxbc_input_is_detected_but_not_implemented() {
        let b = minimal_dxbc(0);
        let err = translate_shader_input_to_ir(&b).unwrap_err();
        assert_eq!(
            err,
            Error::Unsupported(
                "DXBC erkannt, aber Translation nicht implementiert (nur Toy-IL POC)"
            )
        );
    }

    #[test]
    fn translate_unknown_toy_il_rejected() {
        let err = translate_toy_il(&[0x99]).unwrap_err();
        assert_eq!(err, Error::Unsupported("unbekannter toy IL opcode"));
    }
}
