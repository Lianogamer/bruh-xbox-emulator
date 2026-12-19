//! Minimaler GDB-Remote-Serial-Protocol-Stub (Phase 2).
//! Paket-Framing + Handler für Register/Memory/Step/Continue über Backend-Trait.

use std::io::{Read, Write};

use crate::{Backend, ExitReason, Result};

/// Berechnet die GDB-RSP-Prüfsumme (Summe der Bytes mod 256).
pub fn checksum(packet: &str) -> u8 {
    packet.bytes().fold(0u8, |acc, b| acc.wrapping_add(b))
}

/// Kodiert ein Paket als `$...#xx`.
pub fn encode(packet: &str) -> String {
    format!("${packet}#{:02x}", checksum(packet))
}

/// Dekodiert ein `$...#xx`-Paket. Gibt den Payload zurück.
pub fn decode(frame: &str) -> Option<&str> {
    let body = frame.strip_prefix('$')?;
    let (payload, sum) = body.split_once('#')?;
    if sum.len() != 2 {
        return None;
    }
    let expected = u8::from_str_radix(sum, 16).ok()?;
    if checksum(payload) != expected {
        return None;
    }
    Some(payload)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GdbAction {
    Reply(String),
    Continue,
    Step,
    Detach,
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let part = std::str::from_utf8(&bytes[i..i + 2]).ok()?;
        out.push(u8::from_str_radix(part, 16).ok()?);
        i += 2;
    }
    Some(out)
}

fn le_u64_hex(v: u64) -> String {
    hex_encode(&v.to_le_bytes())
}

fn parse_hex_u64(s: &str) -> Option<u64> {
    u64::from_str_radix(s, 16).ok()
}

fn parse_le_u64_hex(s: &str) -> Option<u64> {
    let bytes = hex_decode(s)?;
    if bytes.len() > 8 {
        return None;
    }
    let mut buf = [0u8; 8];
    buf[..bytes.len()].copy_from_slice(&bytes);
    Some(u64::from_le_bytes(buf))
}

/// GDB x86_64 Registerblock (24 Regs * 8 Bytes = 192 Bytes), little-endian.
/// Reihenfolge: rax,rbx,rcx,rdx,rsi,rdi,rbp,rsp,r8-r15,rip,eflags,cs,ss,ds,es,fs,gs
fn reg_block<B: Backend>(backend: &B) -> String {
    let mut regs = [0u64; 24];
    if let Ok(s) = backend.snapshot() {
        regs[0] = s.rax;
        regs[7] = s.rsp;
        regs[16] = s.rip;
        regs[17] = s.rflags;
    } else {
        regs[16] = backend.instruction_pointer().0;
    }
    // Vollständigeres Mapping über Backend-Reg-Read (WHPX/andere Backends).
    for regno in 0..24u64 {
        if let Some(whv) = gdb_regno_to_whv(regno)
            && let Ok(v) = backend.read_reg_u64(whv)
        {
            regs[regno as usize] = v;
        }
    }
    let mut out = String::with_capacity(24 * 16);
    for r in regs {
        out.push_str(&le_u64_hex(r));
    }
    out
}

fn gdb_regno_to_whv(regno: u64) -> Option<u32> {
    // WHV_REGISTER_NAME Werte (WinHvPlatform.h) – x64 GPR/Special beginnen bei 0.
    Some(match regno {
        0 => 0x0000_0000,                           // Rax
        1 => 0x0000_0003,                           // Rbx
        2 => 0x0000_0001,                           // Rcx
        3 => 0x0000_0002,                           // Rdx
        4 => 0x0000_0006,                           // Rsi
        5 => 0x0000_0007,                           // Rdi
        6 => 0x0000_0005,                           // Rbp
        7 => 0x0000_0004,                           // Rsp
        8..=15 => 0x0000_0008 + (regno as u32 - 8), // R8..R15
        16 => 0x0000_0010,                          // Rip
        17 => 0x0000_0011,                          // Rflags
        _ => return None,
    })
}

fn snapshot_reg(regno: u64, snap: &crate::CpuSnapshot, rip_fallback: u64) -> u64 {
    match regno {
        0 => snap.rax,
        7 => snap.rsp,
        16 => snap.rip,
        17 => snap.rflags,
        _ => {
            let _ = rip_fallback;
            0
        }
    }
}

fn stop_reply(reason: ExitReason) -> String {
    match reason {
        ExitReason::Halted => "S05".to_string(), // SIGTRAP
        ExitReason::BudgetExhausted => "S05".to_string(),
        _ => "S05".to_string(),
    }
}

pub fn handle_query<B: Backend>(backend: &mut B, payload: &str) -> GdbAction {
    if payload == "?" {
        return GdbAction::Reply("S05".to_string());
    }
    if payload == "g" {
        return GdbAction::Reply(reg_block(backend));
    }
    if let Some(rest) = payload.strip_prefix('G') {
        let Some(bytes) = hex_decode(rest) else {
            return GdbAction::Reply("E01".to_string());
        };
        if bytes.len() < 24 * 8 {
            return GdbAction::Reply("E01".to_string());
        }
        for regno in 0..24u64 {
            let Some(whv) = gdb_regno_to_whv(regno) else {
                continue;
            };
            let off = (regno as usize) * 8;
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&bytes[off..off + 8]);
            let value = u64::from_le_bytes(buf);
            if backend.write_reg_u64(whv, value).is_err() {
                return GdbAction::Reply("E01".to_string());
            }
        }
        return GdbAction::Reply("OK".to_string());
    }
    if payload == "c" {
        return GdbAction::Continue;
    }
    if payload == "s" {
        return GdbAction::Step;
    }
    if payload == "D" || payload == "k" {
        return GdbAction::Detach;
    }
    if let Some(rest) = payload.strip_prefix("m") {
        if let Some((addr_s, len_s)) = rest.split_once(',')
            && let (Some(addr), Some(len)) = (parse_hex_u64(addr_s), parse_hex_u64(len_s))
        {
            match backend.read_guest(addr, len as usize) {
                Ok(bytes) => return GdbAction::Reply(hex_encode(&bytes)),
                Err(_) => return GdbAction::Reply("E14".to_string()),
            }
        }
        return GdbAction::Reply("E01".to_string());
    }
    if let Some(rest) = payload.strip_prefix('M') {
        if let Some((left, data)) = rest.split_once(':')
            && let Some((addr_s, len_s)) = left.split_once(',')
            && let (Some(addr), Some(_len), Some(bytes)) = (
                parse_hex_u64(addr_s),
                parse_hex_u64(len_s),
                hex_decode(data),
            )
        {
            match backend.write_guest(addr, &bytes) {
                Ok(()) => return GdbAction::Reply("OK".to_string()),
                Err(_) => return GdbAction::Reply("E14".to_string()),
            }
        }
        return GdbAction::Reply("E01".to_string());
    }
    if payload.starts_with("qSupported") {
        return GdbAction::Reply("PacketSize=4000;vContSupported+".to_string());
    }
    if payload == "qAttached" {
        return GdbAction::Reply("1".to_string());
    }
    if payload == "qC" {
        return GdbAction::Reply("QC0".to_string());
    }
    if payload == "qfThreadInfo" {
        return GdbAction::Reply("m0".to_string());
    }
    if payload == "qsThreadInfo" {
        return GdbAction::Reply("l".to_string());
    }
    if payload == "vCont?" {
        return GdbAction::Reply("vCont;c;s".to_string());
    }
    if payload == "vCont;c" || payload.starts_with("vCont;c;") {
        return GdbAction::Continue;
    }
    if payload == "vCont;s" || payload.starts_with("vCont;s:") || payload.starts_with("vCont;s;") {
        return GdbAction::Step;
    }
    if payload.starts_with('q') || payload.starts_with('v') {
        return GdbAction::Reply(String::new());
    }
    if let Some(rest) = payload.strip_prefix('p') {
        if let Some(regno) = parse_hex_u64(rest) {
            let rip = backend.instruction_pointer().0;
            if let Ok(s) = backend.snapshot() {
                // Für bekannte Snapshot-Felder direkt antworten.
                let from_snapshot = match regno {
                    0 | 7 | 16 | 17 => Some(snapshot_reg(regno, &s, rip)),
                    _ => None,
                };
                if let Some(v) = from_snapshot {
                    return GdbAction::Reply(le_u64_hex(v));
                }
            }
            if regno == 16 {
                return GdbAction::Reply(le_u64_hex(rip));
            }
            if let Some(whv) = gdb_regno_to_whv(regno)
                && let Ok(v) = backend.read_reg_u64(whv)
            {
                return GdbAction::Reply(le_u64_hex(v));
            }
            // Unbekanntes Register: 0 zurückgeben (besser als Protokollfehler).
            return GdbAction::Reply(le_u64_hex(0));
        }
        return GdbAction::Reply("E01".to_string());
    }
    if let Some(rest) = payload.strip_prefix('P') {
        if let Some((reg_s, val_s)) = rest.split_once('=')
            && let (Some(regno), Some(value)) = (parse_hex_u64(reg_s), parse_le_u64_hex(val_s))
        {
            if let Some(whv) = gdb_regno_to_whv(regno) {
                match backend.write_reg_u64(whv, value) {
                    Ok(()) => return GdbAction::Reply("OK".to_string()),
                    Err(_) => return GdbAction::Reply("E01".to_string()),
                }
            }
            // Unbekanntes/derzeit nicht gemapptes Register: akzeptieren als No-Op nicht lügen.
            return GdbAction::Reply("E01".to_string());
        }
        return GdbAction::Reply("E01".to_string());
    }
    if payload.starts_with("Z0,") || payload.starts_with("z0,") {
        // Breakpoints werden im serve()-Loop verwaltet; hier nur ACK.
        return GdbAction::Reply("OK".to_string());
    }
    if payload == "Hg0" || payload == "Hc0" || payload == "Hc-1" || payload == "qTStatus" {
        return GdbAction::Reply("OK".to_string());
    }
    GdbAction::Reply(String::new())
}

/// Verarbeitet einen bereits dekodierten Paket-Payload und liefert Antwort + Aktion.
pub fn handle_packet<B: Backend>(backend: &mut B, payload: &str) -> (String, GdbAction) {
    let action = handle_query(backend, payload);
    let reply = match &action {
        GdbAction::Reply(s) => s.clone(),
        GdbAction::Step | GdbAction::Continue => String::new(), // wird nach Ausführung gesetzt
        GdbAction::Detach => "OK".to_string(),
    };
    (reply, action)
}

fn read_packet<R: Read>(reader: &mut R) -> std::io::Result<Option<String>> {
    let mut buf = [0u8; 1];
    let mut in_packet = false;
    let mut payload = String::new();
    let mut checksum_buf = String::new();
    let mut seen_hash = false;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok(None);
        }
        let b = buf[0] as char;
        match b {
            '+' | '-' | '\x03' => {
                if b == '\x03' {
                    return Ok(Some("$?#3f".to_string()));
                }
                continue;
            }
            '$' => {
                in_packet = true;
                payload.clear();
                checksum_buf.clear();
                seen_hash = false;
            }
            '#' if in_packet => {
                seen_hash = true;
            }
            _ if in_packet && !seen_hash => payload.push(b),
            _ if in_packet && seen_hash => {
                checksum_buf.push(b);
                if checksum_buf.len() == 2 {
                    let frame = format!("${payload}#{checksum_buf}");
                    return Ok(Some(frame));
                }
            }
            _ => {}
        }
    }
}

fn write_packet<W: Write>(writer: &mut W, payload: &str) -> std::io::Result<()> {
    let frame = encode(payload);
    writer.write_all(frame.as_bytes())?;
    writer.flush()
}

/// Minimaler GDB-Stub-Loop über einem Stream (z. B. TcpStream).
/// Minimaler GDB-Stub-Loop ueber einem Stream (z. B. TcpStream).
pub fn serve<B: Backend, S: Read + Write>(backend: &mut B, mut stream: S) -> Result<()> {
    let mut breakpoints: Vec<u64> = Vec::new();
    loop {
        let frame =
            read_packet(&mut stream).map_err(|_| crate::Error::Backend("gdb read failed"))?;
        let Some(frame) = frame else {
            return Ok(());
        };
        // ack
        stream
            .write_all(b"+")
            .map_err(|_| crate::Error::Backend("gdb ack write failed"))?;
        stream
            .flush()
            .map_err(|_| crate::Error::Backend("gdb ack flush failed"))?;

        let Some(payload) = decode(&frame) else {
            stream
                .write_all(b"-")
                .map_err(|_| crate::Error::Backend("gdb nack failed"))?;
            stream.flush().ok();
            continue;
        };

        if let Some(rest) = payload.strip_prefix("Z0,") {
            let addr_s = rest.split(',').next().unwrap_or("");
            if let Some(addr) = parse_hex_u64(addr_s) {
                if !breakpoints.contains(&addr) {
                    breakpoints.push(addr);
                }
                write_packet(&mut stream, "OK")
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
                continue;
            }
            write_packet(&mut stream, "E01")
                .map_err(|_| crate::Error::Backend("gdb write failed"))?;
            continue;
        }
        if let Some(rest) = payload.strip_prefix("z0,") {
            let addr_s = rest.split(',').next().unwrap_or("");
            if let Some(addr) = parse_hex_u64(addr_s) {
                breakpoints.retain(|a| *a != addr);
                write_packet(&mut stream, "OK")
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
                continue;
            }
            write_packet(&mut stream, "E01")
                .map_err(|_| crate::Error::Backend("gdb write failed"))?;
            continue;
        }

        let (reply, action) = handle_packet(backend, payload);
        match action {
            GdbAction::Reply(_) => {
                write_packet(&mut stream, &reply)
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
            }
            GdbAction::Step => {
                let reason = backend.step()?;
                write_packet(&mut stream, &stop_reply(reason))
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
            }
            GdbAction::Continue => {
                let mut reason = ExitReason::BudgetExhausted;
                // Wenn wir bereits auf einem Breakpoint stehen: einmal steppen, damit wir nicht hängen.
                let start_ip = backend.instruction_pointer().0;
                let mut first = true;
                for _ in 0..100_000u64 {
                    if first && breakpoints.contains(&start_ip) {
                        reason = backend.step()?;
                        first = false;
                        if reason == ExitReason::Halted {
                            break;
                        }
                        if breakpoints.contains(&backend.instruction_pointer().0) {
                            break;
                        }
                        continue;
                    }
                    first = false;
                    reason = backend.step()?;
                    if reason == ExitReason::Halted {
                        break;
                    }
                    if breakpoints.contains(&backend.instruction_pointer().0) {
                        break;
                    }
                }
                write_packet(&mut stream, &stop_reply(reason))
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
            }
            GdbAction::Detach => {
                write_packet(&mut stream, "OK")
                    .map_err(|_| crate::Error::Backend("gdb write failed"))?;
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NullBackend;

    #[test]
    fn checksum_und_roundtrip() {
        let encoded = encode("qSupported");
        assert!(encoded.starts_with("$qSupported#"));
        assert_eq!(decode(&encoded), Some("qSupported"));
    }

    #[test]
    fn decode_lehnt_falsche_pruefsumme_ab() {
        assert_eq!(decode("$qSupported#00"), None);
    }

    #[test]
    fn query_minimum() {
        let mut b = NullBackend::new(0);
        assert!(matches!(handle_query(&mut b, "?"), GdbAction::Reply(s) if s == "S05"));
        assert!(
            matches!(handle_query(&mut b, "qSupported"), GdbAction::Reply(s) if s.contains("PacketSize"))
        );
        assert!(matches!(handle_query(&mut b, "qUnknown"), GdbAction::Reply(s) if s.is_empty()));
    }

    #[test]
    fn memory_read_und_write() {
        struct MemBackend {
            mem: [u8; 16],
        }
        impl Backend for MemBackend {
            fn name(&self) -> &'static str {
                "mem"
            }
            fn instruction_pointer(&self) -> bruh_core::GuestPhys {
                bruh_core::GuestPhys::new(0)
            }
            fn step(&mut self) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn read_guest(&self, gpa: u64, len: usize) -> Result<Vec<u8>> {
                let start = gpa as usize;
                Ok(self.mem[start..start + len].to_vec())
            }
            fn write_guest(&mut self, gpa: u64, bytes: &[u8]) -> Result<()> {
                let start = gpa as usize;
                self.mem[start..start + bytes.len()].copy_from_slice(bytes);
                Ok(())
            }
            fn snapshot(&self) -> Result<crate::CpuSnapshot> {
                Ok(crate::CpuSnapshot {
                    rip: 0x100,
                    rsp: 0x200,
                    rax: 0x33,
                    rflags: 2,
                    cr0: 0,
                    cr3: 0,
                    cr4: 0,
                    efer: 0,
                })
            }
        }

        let mut b = MemBackend { mem: [0; 16] };
        let (reply, _) = handle_packet(&mut b, "M0004,02:aabb");
        assert_eq!(reply, "OK");
        let (reply, _) = handle_packet(&mut b, "m0004,02");
        assert_eq!(reply, "aabb");

        let (g, _) = handle_packet(&mut b, "g");
        assert_eq!(g.len(), 24 * 16);
        assert!(g.starts_with(&le_u64_hex(0x33))); // rax
    }
}

#[cfg(test)]
mod extra_gdb_tests {
    use super::*;

    #[test]
    fn p_liefert_rip_aus_snapshot() {
        struct B;
        impl Backend for B {
            fn name(&self) -> &'static str {
                "b"
            }
            fn instruction_pointer(&self) -> bruh_core::GuestPhys {
                bruh_core::GuestPhys::new(0x1234)
            }
            fn step(&mut self) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn snapshot(&self) -> Result<crate::CpuSnapshot> {
                Ok(crate::CpuSnapshot {
                    rip: 0x99,
                    rsp: 0x77,
                    rax: 0x55,
                    rflags: 2,
                    cr0: 0,
                    cr3: 0,
                    cr4: 0,
                    efer: 0,
                })
            }
        }
        let mut b = B;
        let (reply, _) = handle_packet(&mut b, "p10"); // rip
        assert_eq!(reply, super::le_u64_hex(0x99));
        let (reply, _) = handle_packet(&mut b, "p0"); // rax
        assert_eq!(reply, super::le_u64_hex(0x55));
    }

    #[test]
    fn p_schreibt_register() {
        struct B {
            rip: u64,
            rax: u64,
        }
        impl Backend for B {
            fn name(&self) -> &'static str {
                "b"
            }
            fn instruction_pointer(&self) -> bruh_core::GuestPhys {
                bruh_core::GuestPhys::new(self.rip)
            }
            fn step(&mut self) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn write_reg_u64(&mut self, reg: u32, value: u64) -> Result<()> {
                match reg {
                    0x0000_0010 => self.rip = value, // Rip
                    0x0000_0000 => self.rax = value, // Rax
                    _ => return Err(crate::Error::Unsupported("reg")),
                }
                Ok(())
            }
            fn snapshot(&self) -> Result<crate::CpuSnapshot> {
                Ok(crate::CpuSnapshot {
                    rip: self.rip,
                    rsp: 0,
                    rax: self.rax,
                    rflags: 2,
                    cr0: 0,
                    cr3: 0,
                    cr4: 0,
                    efer: 0,
                })
            }
        }
        let mut b = B { rip: 0x100, rax: 0 };
        let rip_le = super::le_u64_hex(0x200);
        let (reply, _) = handle_packet(&mut b, &format!("P10={rip_le}"));
        assert_eq!(reply, "OK");
        assert_eq!(b.rip, 0x200);
        let rax_le = super::le_u64_hex(0x77);
        let (reply, _) = handle_packet(&mut b, &format!("P0={rax_le}"));
        assert_eq!(reply, "OK");
        assert_eq!(b.rax, 0x77);
    }

    #[test]
    fn g_schreibt_gemappte_register() {
        struct B {
            regs: [u64; 24],
        }
        impl Backend for B {
            fn name(&self) -> &'static str {
                "b"
            }
            fn instruction_pointer(&self) -> bruh_core::GuestPhys {
                bruh_core::GuestPhys::new(self.regs[16])
            }
            fn step(&mut self) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn run(&mut self, _budget: u64) -> Result<ExitReason> {
                Ok(ExitReason::Halted)
            }
            fn read_reg_u64(&self, reg: u32) -> Result<u64> {
                let idx = match reg {
                    0x0000_0000 => 0,
                    0x0000_0003 => 1,
                    0x0000_0001 => 2,
                    0x0000_0002 => 3,
                    0x0000_0006 => 4,
                    0x0000_0007 => 5,
                    0x0000_0005 => 6,
                    0x0000_0004 => 7,
                    0x0000_0008..=0x0000_000F => (8 + (reg - 0x0000_0008)) as usize,
                    0x0000_0010 => 16,
                    0x0000_0011 => 17,
                    _ => return Err(crate::Error::Unsupported("reg")),
                };
                Ok(self.regs[idx])
            }
            fn write_reg_u64(&mut self, reg: u32, value: u64) -> Result<()> {
                let idx = match reg {
                    0x0000_0000 => 0,
                    0x0000_0003 => 1,
                    0x0000_0001 => 2,
                    0x0000_0002 => 3,
                    0x0000_0006 => 4,
                    0x0000_0007 => 5,
                    0x0000_0005 => 6,
                    0x0000_0004 => 7,
                    0x0000_0008..=0x0000_000F => (8 + (reg - 0x0000_0008)) as usize,
                    0x0000_0010 => 16,
                    0x0000_0011 => 17,
                    _ => return Err(crate::Error::Unsupported("reg")),
                };
                self.regs[idx] = value;
                Ok(())
            }
            fn snapshot(&self) -> Result<crate::CpuSnapshot> {
                Ok(crate::CpuSnapshot {
                    rip: self.regs[16],
                    rsp: self.regs[7],
                    rax: self.regs[0],
                    rflags: self.regs[17],
                    cr0: 0,
                    cr3: 0,
                    cr4: 0,
                    efer: 0,
                })
            }
        }

        let mut b = B { regs: [0; 24] };
        let mut regs = [0u64; 24];
        regs[0] = 0x1111; // rax
        regs[7] = 0x2222; // rsp
        regs[16] = 0x3333; // rip
        regs[17] = 0x202; // rflags
        regs[8] = 0x8888; // r8
        let mut payload = String::new();
        for r in regs {
            payload.push_str(&super::le_u64_hex(r));
        }
        let (reply, _) = handle_packet(&mut b, &format!("G{payload}"));
        assert_eq!(reply, "OK");
        assert_eq!(b.regs[0], 0x1111);
        assert_eq!(b.regs[7], 0x2222);
        assert_eq!(b.regs[16], 0x3333);
        assert_eq!(b.regs[17], 0x202);
        assert_eq!(b.regs[8], 0x8888);

        let (g, _) = handle_packet(&mut b, "g");
        assert!(g.starts_with(&super::le_u64_hex(0x1111)));
    }

    #[test]
    fn g_lehnt_kurzen_payload_ab() {
        let mut b = crate::NullBackend::new(0);
        let (reply, _) = handle_packet(&mut b, "G0011");
        assert_eq!(reply, "E01");
    }

    #[test]
    fn vcont_query_und_aktionen() {
        let mut b = crate::NullBackend::new(0);
        let action = handle_query(&mut b, "vCont?");
        assert!(matches!(action, GdbAction::Reply(s) if s == "vCont;c;s"));
        let action = handle_query(&mut b, "vCont;s");
        assert!(matches!(action, GdbAction::Step));
        let action = handle_query(&mut b, "vCont;c");
        assert!(matches!(action, GdbAction::Continue));
    }

    #[test]
    fn threadinfo_und_qc() {
        let mut b = crate::NullBackend::new(0);
        assert!(matches!(handle_query(&mut b, "qC"), GdbAction::Reply(s) if s == "QC0"));
        assert!(matches!(
            handle_query(&mut b, "qfThreadInfo"),
            GdbAction::Reply(s) if s == "m0"
        ));
        assert!(matches!(
            handle_query(&mut b, "qsThreadInfo"),
            GdbAction::Reply(s) if s == "l"
        ));
    }
}
