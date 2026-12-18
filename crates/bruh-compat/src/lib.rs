//! Kompatibilitätsdatenbank. Persistenz ist zunächst TSV (std-only),
//! das SQLite-Schema liegt in compat/schema.sql.

use std::fs;
use std::path::Path;

use bruh_core::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotTested,
    Boots,
    Menu,
    Gameplay,
    Playable,
    Broken,
}

impl Status {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "not_tested" => Some(Self::NotTested),
            "boots" => Some(Self::Boots),
            "menu" => Some(Self::Menu),
            "gameplay" => Some(Self::Gameplay),
            "playable" => Some(Self::Playable),
            "broken" => Some(Self::Broken),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotTested => "not_tested",
            Self::Boots => "boots",
            Self::Menu => "menu",
            Self::Gameplay => "gameplay",
            Self::Playable => "playable",
            Self::Broken => "broken",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub id: u64,
    pub name: String,
    pub profile: String,
    pub status: Status,
    pub notes: String,
}

impl Title {
    /// Eine TSV-Zeile: id, name, profile, status, notizen.
    pub fn from_tsv_line(line: &str) -> Result<Self> {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5 {
            return Err(Error::Parse("TSV braucht genau 5 Felder"));
        }
        let id = fields[0]
            .parse::<u64>()
            .map_err(|_| Error::Parse("id ist keine Zahl"))?;
        let status = Status::parse(fields[3]).ok_or(Error::Parse("unbekannter Status"))?;
        Ok(Self {
            id,
            name: fields[1].to_owned(),
            profile: fields[2].to_owned(),
            status,
            notes: fields[4].to_owned(),
        })
    }
}

/// Liest eine TSV-Datei und überspringt die Kopfzeile.
pub fn load_tsv(path: &Path) -> Result<Vec<Title>> {
    let content = fs::read_to_string(path).map_err(|_| Error::Io("TSV nicht lesbar"))?;
    let mut lines = content.lines();
    let _header = lines.next().ok_or(Error::Parse("leere TSV-Datei"))?;
    lines
        .filter(|line| !line.trim().is_empty())
        .map(Title::from_tsv_line)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_rundtrip() {
        for s in [
            Status::NotTested,
            Status::Boots,
            Status::Menu,
            Status::Gameplay,
            Status::Playable,
            Status::Broken,
        ] {
            assert_eq!(Status::parse(s.as_str()), Some(s));
        }
        assert_eq!(Status::parse("unknown"), None);
    }

    #[test]
    fn tsv_zeile_parsen() {
        let t = Title::from_tsv_line("7\tDemo\tSeries S\tmenu\terster Boot").unwrap();
        assert_eq!(t.id, 7);
        assert_eq!(t.name, "Demo");
        assert_eq!(t.status, Status::Menu);
        assert_eq!(t.notes, "erster Boot");
    }

    #[test]
    fn kaputte_tsv_zeile() {
        assert!(Title::from_tsv_line("7\tDemo\tonly three").is_err());
        assert!(Title::from_tsv_line("x\tDemo\tOne\tmenu\tn").is_err());
        assert!(Title::from_tsv_line("7\tDemo\tOne\tmagic\tn").is_err());
    }
}
