/// Ergebnis einer dekodierten Store-Quelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreSource {
    Reg(u32),
    Imm(u64),
}

fn modrm_parts(bytes: &[u8], at: usize) -> Option<(u8, u8, u8)> {
    let modrm = *bytes.get(at)?;
    Some((modrm >> 6, (modrm >> 3) & 7, modrm & 7))
}

fn modrm_len_at(bytes: &[u8], at: usize) -> Option<usize> {
    let modrm = *bytes.get(at)?;
    let modbits = modrm >> 6;
    let rm = modrm & 7;
    let has_sib = modbits != 3 && rm == 4;
    let sib = if has_sib {
        Some(*bytes.get(at + 1)?)
    } else {
        None
    };
    let disp = match modbits {
        0 if rm == 5 => 4,
        0 if has_sib && (sib.unwrap_or(0) & 0x07) == 5 => 4,
        0 => 0,
        1 => 1,
        2 => 4,
        _ => 0,
    };
    Some(1 + usize::from(has_sib) + disp)
}

fn reg_from_index(index: u8) -> Option<u32> {
    // WHV_REGISTER_NAME x64 GPR order
    Some(match index & 0x0f {
        0 => 0x0000_0000, // Rax
        1 => 0x0000_0001, // Rcx
        2 => 0x0000_0002, // Rdx
        3 => 0x0000_0003, // Rbx
        4 => 0x0000_0004, // Rsp
        5 => 0x0000_0005, // Rbp
        6 => 0x0000_0006, // Rsi
        7 => 0x0000_0007, // Rdi
        8 => 0x0000_0008,
        9 => 0x0000_0009,
        10 => 0x0000_000A,
        11 => 0x0000_000B,
        12 => 0x0000_000C,
        13 => 0x0000_000D,
        14 => 0x0000_000E,
        15 => 0x0000_000F,
        _ => return None,
    })
}

pub fn decode_instruction_len(bytes: &[u8], available: usize) -> Option<u8> {
    let mut i = 0usize;
    let mut rex: u8 = 0;
    let mut operand16 = false;
    while i < available.min(bytes.len()) {
        match bytes[i] {
            0x66 => {
                operand16 = true;
                i += 1;
            }
            0x67 | 0xf0 | 0xf2 | 0xf3 | 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => {
                i += 1;
            }
            0x40..=0x4f => {
                rex = bytes[i];
                i += 1;
            }
            _ => break,
        }
    }
    let op = *bytes.get(i)?;
    let rest = |n: usize| -> Option<u8> { Some((i + n) as u8) };
    let modrm_len = |at: usize| -> Option<usize> { modrm_len_at(bytes, at) };
    let rex_w = rex & 0x08 != 0;
    match op {
        0xa0 | 0xa2 | 0xe4 | 0xe5 | 0xe6 | 0xe7 => rest(2),
        0xa1 | 0xa3 => {
            let _ = rex_w;
            rest(5)
        }
        0x80 => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml + 1)
        }
        0x81 => {
            let ml = modrm_len(i + 1)?;
            let imm = if operand16 { 2 } else { 4 };
            rest(1 + ml + imm)
        }
        0x83 => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml + 1)
        }
        0x8f => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml)
        }
        0xc6 => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml + 1)
        }
        0xc7 => {
            let ml = modrm_len(i + 1)?;
            let imm = if operand16 { 2 } else { 4 };
            rest(1 + ml + imm)
        }
        0x88..=0x8d => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml)
        }
        0xf6 => {
            let ml = modrm_len(i + 1)?;
            let (_modbits, regop, _rm) = modrm_parts(bytes, i + 1)?;
            let imm = if regop == 0 { 1 } else { 0 }; // test r/m8, imm8
            rest(1 + ml + imm)
        }
        0xf7 => {
            let ml = modrm_len(i + 1)?;
            let (_modbits, regop, _rm) = modrm_parts(bytes, i + 1)?;
            let imm = if regop == 0 {
                if operand16 { 2 } else { 4 }
            } else {
                0
            };
            rest(1 + ml + imm)
        }
        0xff => {
            let ml = modrm_len(i + 1)?;
            rest(1 + ml)
        }
        0x0f => {
            let op2 = *bytes.get(i + 1)?;
            match op2 {
                0xb0 | 0xb1 | 0xb6 | 0xb7 | 0xbe | 0xbf | 0xc1 => {
                    let ml = modrm_len(i + 2)?;
                    rest(2 + ml)
                }
                0xc7 => {
                    let ml = modrm_len(i + 2)?;
                    rest(2 + ml)
                }
                _ => None,
            }
        }
        0xf4 => rest(1),
        _ => None,
    }
}

pub fn decode_store_source(bytes: &[u8]) -> Option<(StoreSource, u8)> {
    let mut i = 0usize;
    let mut rex = 0u8;
    let mut operand16 = false;
    while i < bytes.len() {
        match bytes[i] {
            0x66 => {
                operand16 = true;
                i += 1;
            }
            0x67 | 0xf2 | 0xf3 | 0xf0 | 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => {
                i += 1;
            }
            0x40..=0x4f => {
                rex = bytes[i];
                i += 1;
            }
            _ => break,
        }
    }
    let opcode = *bytes.get(i)?;
    let rex_w = rex & 0x08 != 0;
    let rex_r = rex & 0x04 != 0;
    match opcode {
        0x88 => {
            let (_modbits, reg, _rm) = modrm_parts(bytes, i + 1)?;
            let reg = reg | if rex_r { 8 } else { 0 };
            Some((StoreSource::Reg(reg_from_index(reg)?), 1))
        }
        0x89 => {
            let (_modbits, reg, _rm) = modrm_parts(bytes, i + 1)?;
            let reg = reg | if rex_r { 8 } else { 0 };
            let size = if rex_w {
                8
            } else if operand16 {
                2
            } else {
                4
            };
            Some((StoreSource::Reg(reg_from_index(reg)?), size))
        }
        0xc6 => {
            let ml = modrm_len_at(bytes, i + 1)?;
            let imm = *bytes.get(i + 1 + ml)? as u64;
            Some((StoreSource::Imm(imm), 1))
        }
        0xc7 => {
            let ml = modrm_len_at(bytes, i + 1)?;
            let imm_off = i + 1 + ml;
            if operand16 {
                let imm =
                    u16::from_le_bytes(bytes.get(imm_off..imm_off + 2)?.try_into().ok()?) as u64;
                Some((StoreSource::Imm(imm), 2))
            } else {
                let imm32 = u32::from_le_bytes(bytes.get(imm_off..imm_off + 4)?.try_into().ok()?);
                let imm = if rex_w {
                    imm32 as i32 as i64 as u64
                } else {
                    imm32 as u64
                };
                let size = if rex_w { 8 } else { 4 };
                Some((StoreSource::Imm(imm), size))
            }
        }
        0xa2 => Some((StoreSource::Reg(0x0000_0000), 1)),
        0xa3 => {
            let size = if rex_w {
                8
            } else if operand16 {
                2
            } else {
                4
            };
            Some((StoreSource::Reg(0x0000_0000), size))
        }
        _ => None,
    }
}

pub fn decode_load_destination(bytes: &[u8]) -> Option<(u32, u8)> {
    let mut i = 0usize;
    let mut rex = 0u8;
    let mut operand16 = false;
    while i < bytes.len() {
        match bytes[i] {
            0x66 => {
                operand16 = true;
                i += 1;
            }
            0x67 | 0xf2 | 0xf3 | 0xf0 | 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => {
                i += 1;
            }
            0x40..=0x4f => {
                rex = bytes[i];
                i += 1;
            }
            _ => break,
        }
    }
    let opcode = *bytes.get(i)?;
    let rex_w = rex & 0x08 != 0;
    let rex_r = rex & 0x04 != 0;
    match opcode {
        0x8a => {
            let modrm = *bytes.get(i + 1)?;
            let reg = ((modrm >> 3) & 7) | if rex_r { 8 } else { 0 };
            Some((reg_from_index(reg)?, 1))
        }
        0x8b => {
            let modrm = *bytes.get(i + 1)?;
            let reg = ((modrm >> 3) & 7) | if rex_r { 8 } else { 0 };
            let size = if rex_w {
                8
            } else if operand16 {
                2
            } else {
                4
            };
            Some((reg_from_index(reg)?, size))
        }
        0xa0 => Some((0x0000_0000, 1)),
        0xa1 => {
            let size = if rex_w {
                8
            } else if operand16 {
                2
            } else {
                4
            };
            Some((0x0000_0000, size))
        }
        0x0f => {
            let op2 = *bytes.get(i + 1)?;
            match op2 {
                0xb6 | 0xbe => {
                    let modrm = *bytes.get(i + 2)?;
                    let reg = ((modrm >> 3) & 7) | if rex_r { 8 } else { 0 };
                    let size = if rex_w {
                        8
                    } else if operand16 {
                        2
                    } else {
                        4
                    };
                    Some((reg_from_index(reg)?, size))
                }
                0xb7 | 0xbf => {
                    let modrm = *bytes.get(i + 2)?;
                    let reg = ((modrm >> 3) & 7) | if rex_r { 8 } else { 0 };
                    let size = if rex_w {
                        8
                    } else if operand16 {
                        2
                    } else {
                        4
                    };
                    Some((reg_from_index(reg)?, size))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
