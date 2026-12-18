//! Minimaler GDB-Remote-Serial-Protocol-Helfer (Phase-1-Skeleton).
//! Vollständiger Stub (TCP-Loop, Breakpoints, Memory-Write) kommt in Phase 2.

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

/// Antwortet auf die minimalen Pakete, die ein erster gdbstub braucht.
pub fn handle_query(payload: &str) -> Option<String> {
    match payload {
        "g" => Some("00".repeat(16)), // 16 Register-Dummies (wird durch echten Dump ersetzt)
        "?" => Some("S05".to_string()), // SIGTRAP
        "qSupported" | "qAttached" => Some("OK".to_string()),
        _ if payload.starts_with('q') => Some(String::new()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(handle_query("?"), Some("S05".to_string()));
        assert_eq!(handle_query("qSupported"), Some("OK".to_string()));
        assert_eq!(handle_query("qUnknown"), Some(String::new()));
        assert_eq!(handle_query("Z0"), None);
    }
}
