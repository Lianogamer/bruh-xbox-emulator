use core::fmt;

/// Fehlertyp für alle Bruh-Crates. Bewusst klein und abhängigkeitsfrei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidAddress(u64),
    InvalidRegion,
    OutOfBounds { addr: u64, len: u64 },
    Unsupported(&'static str),
    Backend(&'static str),
    BackendDetail(String),
    Io(&'static str),
    Parse(&'static str),
    Hresult { api: &'static str, code: i32 },
    InvalidHandle,
    WrongObjectType,
    KeyRequired(&'static str),
}

pub type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAddress(addr) => write!(f, "ungueltige Adresse 0x{addr:x}"),
            Self::InvalidRegion => write!(f, "ungueltige Speicherregion"),
            Self::OutOfBounds { addr, len } => {
                write!(f, "Zugriff 0x{addr:x}+{len} ausserhalb des Bereichs")
            }
            Self::Unsupported(what) => write!(f, "nicht implementiert: {what}"),
            Self::Backend(what) => write!(f, "Backend-Fehler: {what}"),
            Self::BackendDetail(what) => write!(f, "Backend-Fehler: {what}"),
            Self::Io(what) => write!(f, "IO-Fehler: {what}"),
            Self::Parse(what) => write!(f, "Parse-Fehler: {what}"),
            Self::Hresult { api, code } => {
                write!(f, "{api} fehlgeschlagen: HRESULT 0x{:08x}", *code as u32)
            }
            Self::InvalidHandle => write!(f, "ungueltiges Handle"),
            Self::WrongObjectType => write!(f, "falscher Objekttyp"),
            Self::KeyRequired(what) => write!(f, "key required: {what}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_ist_stabil() {
        assert_eq!(
            Error::InvalidAddress(0x1234).to_string(),
            "ungueltige Adresse 0x1234"
        );
        assert!(Error::Unsupported("PM4").to_string().contains("PM4"));
    }
}
