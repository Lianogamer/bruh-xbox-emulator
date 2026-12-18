//! Package-Erkennung. Echtes XEX/XVC-Parsing folgt in Phase 5 und benötigt
//! ausschließlich vom Nutzer bereitgestellte Keys.

use std::path::Path;

use bruh_core::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageFormat {
    Xex,
    Xvc,
    RawHomebrew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    NotRequired,
    Missing,
    UserProvided,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitlePackage {
    pub format: PackageFormat,
    pub key_source: KeySource,
    pub size: u64,
}

/// Erkennt das Format allein an der Dateiendung — kein Parsing, keine Keys.
pub fn inspect(path: &Path) -> Result<TitlePackage> {
    let metadata = std::fs::metadata(path).map_err(|_| Error::Io("Datei nicht lesbar"))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let (format, key_source) = match ext.as_str() {
        "xex" => (PackageFormat::Xex, KeySource::Missing),
        "xvc" => (PackageFormat::Xvc, KeySource::Missing),
        "bin" | "elf" => (PackageFormat::RawHomebrew, KeySource::NotRequired),
        _ => return Err(Error::Unsupported("unbekannte Package-Endung")),
    };

    Ok(TitlePackage {
        format,
        key_source,
        size: metadata.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(ext: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("bruh_test_{nanos}.{ext}"));
        fs::write(&path, b"test").unwrap();
        path
    }

    #[test]
    fn erkennt_homebrew() {
        let path = temp_file("elf");
        let pkg = inspect(&path).unwrap();
        assert_eq!(pkg.format, PackageFormat::RawHomebrew);
        assert_eq!(pkg.key_source, KeySource::NotRequired);
        assert_eq!(pkg.size, 4);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn xex_braucht_nutzer_key() {
        let path = temp_file("xex");
        let pkg = inspect(&path).unwrap();
        assert_eq!(pkg.format, PackageFormat::Xex);
        assert_eq!(pkg.key_source, KeySource::Missing);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn unbekannte_endung_wird_abgelehnt() {
        let path = temp_file("zip");
        assert_eq!(
            inspect(&path),
            Err(Error::Unsupported("unbekannte Package-Endung"))
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn fehlende_datei_ist_io_fehler() {
        assert_eq!(
            inspect(Path::new("C:\\definitely\\not\\here\\title.xex")),
            Err(Error::Io("Datei nicht lesbar"))
        );
    }
}
