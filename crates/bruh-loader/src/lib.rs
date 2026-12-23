//! Package-Erkennung/Inspektion (read-only). Keine Keys/Firmware/Spiele im Repo.
//! Nutzer stellt Dateien/Keys lokal bereit.

use std::path::{Path, PathBuf};

use bruh_core::{Error, Result};

pub mod block;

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

/// Ergebnis einer reinen Header/Magic-Inspektion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderInfo {
    pub format: Option<PackageFormat>,
    pub magic: Option<[u8; 4]>,
    pub notes: Vec<String>,
}

/// Abstraktion für nutzerbereitgestellte Schlüssel (nie im Repo).
pub trait KeyProvider {
    fn locate(&self, format: PackageFormat) -> Result<KeyLocation>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyLocation {
    Missing,
    /// Pfad wurde vom Nutzer bereitgestellt (Inhalt wird nicht gelesen/logged).
    Path(PathBuf),
}

#[derive(Debug, Clone, Default)]
pub struct EnvKeyProvider {
    pub xex_key_path: Option<PathBuf>,
    pub xvc_key_path: Option<PathBuf>,
}

impl EnvKeyProvider {
    /// Liest nur Pfad-Variablen aus der Umgebung (keine Key-Inhalte).
    pub fn from_env() -> Self {
        Self {
            xex_key_path: std::env::var_os("BRUH_XEX_KEY").map(PathBuf::from),
            xvc_key_path: std::env::var_os("BRUH_XVC_KEY").map(PathBuf::from),
        }
    }
}

impl KeyProvider for EnvKeyProvider {
    fn locate(&self, format: PackageFormat) -> Result<KeyLocation> {
        let p = match format {
            PackageFormat::Xex => self.xex_key_path.clone(),
            PackageFormat::Xvc => self.xvc_key_path.clone(),
            PackageFormat::RawHomebrew => return Ok(KeyLocation::Missing),
        };
        Ok(match p {
            Some(path) => KeyLocation::Path(path),
            None => KeyLocation::Missing,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPurpose {
    XexDecrypt,
    XvcDecrypt,
}

impl KeyPurpose {
    pub fn for_format(format: PackageFormat) -> Option<Self> {
        match format {
            PackageFormat::Xex => Some(Self::XexDecrypt),
            PackageFormat::Xvc => Some(Self::XvcDecrypt),
            PackageFormat::RawHomebrew => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::XexDecrypt => "xex-decrypt",
            Self::XvcDecrypt => "xvc-decrypt",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyAuditEvent {
    pub purpose: &'static str,
    pub source: &'static str,
    pub status: &'static str,
    pub path_redacted: String,
    pub file_size: Option<u64>,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct KeyVault {
    pub xex_key_path: Option<PathBuf>,
    pub xvc_key_path: Option<PathBuf>,
    pub source_xex: &'static str,
    pub source_xvc: &'static str,
}

impl KeyVault {
    pub fn from_env() -> Self {
        let xex = std::env::var_os("BRUH_XEX_KEY").map(PathBuf::from);
        let xvc = std::env::var_os("BRUH_XVC_KEY").map(PathBuf::from);
        Self {
            source_xex: if xex.is_some() {
                "env:BRUH_XEX_KEY"
            } else {
                "none"
            },
            source_xvc: if xvc.is_some() {
                "env:BRUH_XVC_KEY"
            } else {
                "none"
            },
            xex_key_path: xex,
            xvc_key_path: xvc,
        }
    }

    pub fn with_paths(xex_key_path: Option<PathBuf>, xvc_key_path: Option<PathBuf>) -> Self {
        Self {
            source_xex: if xex_key_path.is_some() {
                "explicit"
            } else {
                "none"
            },
            source_xvc: if xvc_key_path.is_some() {
                "explicit"
            } else {
                "none"
            },
            xex_key_path,
            xvc_key_path,
        }
    }

    fn locate_purpose(&self, purpose: KeyPurpose) -> (Option<PathBuf>, &'static str) {
        match purpose {
            KeyPurpose::XexDecrypt => (self.xex_key_path.clone(), self.source_xex),
            KeyPurpose::XvcDecrypt => (self.xvc_key_path.clone(), self.source_xvc),
        }
    }

    pub fn status(&self, purpose: KeyPurpose) -> KeyAuditEvent {
        let (path, source) = self.locate_purpose(purpose);
        match path {
            None => KeyAuditEvent {
                purpose: purpose.as_str(),
                source,
                status: "missing",
                path_redacted: "<none>".into(),
                file_size: None,
                note: "kein Nutzer-Key konfiguriert (erwartet; keine Keys im Repo)".into(),
            },
            Some(p) => {
                let redacted = redact_path(&p);
                match std::fs::metadata(&p) {
                    Ok(meta) => KeyAuditEvent {
                        purpose: purpose.as_str(),
                        source,
                        status: "present",
                        path_redacted: redacted,
                        file_size: Some(meta.len()),
                        note: "Key-Datei vorhanden (Inhalt nicht gelesen)".into(),
                    },
                    Err(_) => KeyAuditEvent {
                        purpose: purpose.as_str(),
                        source,
                        status: "configured-but-unreadable",
                        path_redacted: redacted,
                        file_size: None,
                        note: "Pfad konfiguriert, aber Datei nicht lesbar".into(),
                    },
                }
            }
        }
    }

    pub fn audit_all(&self) -> Vec<KeyAuditEvent> {
        vec![
            self.status(KeyPurpose::XexDecrypt),
            self.status(KeyPurpose::XvcDecrypt),
        ]
    }
}

impl KeyProvider for KeyVault {
    fn locate(&self, format: PackageFormat) -> Result<KeyLocation> {
        let p = match format {
            PackageFormat::Xex => self.xex_key_path.clone(),
            PackageFormat::Xvc => self.xvc_key_path.clone(),
            PackageFormat::RawHomebrew => return Ok(KeyLocation::Missing),
        };
        Ok(match p {
            Some(path) => KeyLocation::Path(path),
            None => KeyLocation::Missing,
        })
    }
}

fn redact_path(path: &Path) -> String {
    // Keine vollständigen Nutzerpfade im Audit-Log erzwingen: nur Dateiname + Elternmarker.
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("<key>");
    format!("<redacted>/{}", name)
}

pub fn append_audit_log(path: &Path, events: &[KeyAuditEvent]) -> Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|_| Error::Io("Audit-Log nicht schreibbar"))?;
    for e in events {
        let line = format!(
            "{{\"purpose\":\"{}\",\"source\":\"{}\",\"status\":\"{}\",\"path_redacted\":\"{}\",\"file_size\":{},\"note\":\"{}\"}}\n",
            e.purpose,
            e.source,
            e.status,
            e.path_redacted.replace('\\', "/").replace('"', "'"),
            e.file_size
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into()),
            e.note.replace('"', "'")
        );
        f.write_all(line.as_bytes())
            .map_err(|_| Error::Io("Audit-Log nicht schreibbar"))?;
    }
    Ok(())
}

/// Reine Endungserkennung (fuzzbar, kein IO).
pub fn detect_format_from_extension(ext: &str) -> Result<(PackageFormat, KeySource)> {
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        "xex" => Ok((PackageFormat::Xex, KeySource::Missing)),
        "xvc" => Ok((PackageFormat::Xvc, KeySource::Missing)),
        "bin" | "elf" => Ok((PackageFormat::RawHomebrew, KeySource::NotRequired)),
        _ => Err(Error::Unsupported("unbekannte Package-Endung")),
    }
}

/// Reine Magic-Erkennung aus den ersten Bytes (fuzzbar, kein IO).
pub fn detect_format_from_magic(bytes: &[u8]) -> HeaderInfo {
    let mut notes = Vec::new();
    let magic = bytes.get(0..4).and_then(|s| <[u8; 4]>::try_from(s).ok());
    let format = match magic {
        Some(m) if &m == b"XEX2" => {
            notes.push("XEX2-Magic erkannt".to_string());
            Some(PackageFormat::Xex)
        }
        Some(m) if &m == b"XEX1" => {
            notes.push("XEX1-Magic erkannt (alt)".to_string());
            Some(PackageFormat::Xex)
        }
        Some(m) if &m == b"XVCP" || &m == b"XVC2" => {
            notes.push("XVC-Magic erkannt (vorläufig)".to_string());
            Some(PackageFormat::Xvc)
        }
        Some(m) if &m == b"\x7fELF" => {
            notes.push("ELF-Magic erkannt".to_string());
            Some(PackageFormat::RawHomebrew)
        }
        Some(_) => {
            notes.push("unbekannte Magic".to_string());
            None
        }
        None => {
            notes.push("zu wenige Bytes für Magic".to_string());
            None
        }
    };
    HeaderInfo {
        format,
        magic,
        notes,
    }
}

/// Liest die ersten N Bytes (read-only).
pub fn read_header_bytes(path: &Path, max_len: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|_| Error::Io("Datei nicht lesbar"))?;
    let mut buf = vec![0u8; max_len];
    let n = f
        .read(&mut buf)
        .map_err(|_| Error::Io("Datei nicht lesbar"))?;
    buf.truncate(n);
    Ok(buf)
}

/// Erkennt Format über Magic (wenn möglich), sonst Endung. Keine Keys gelesen.
pub fn inspect(path: &Path) -> Result<TitlePackage> {
    let metadata = std::fs::metadata(path).map_err(|_| Error::Io("Datei nicht lesbar"))?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");

    let magic_info = read_header_bytes(path, 64)
        .map(|b| detect_format_from_magic(&b))
        .unwrap_or_else(|_| HeaderInfo {
            format: None,
            magic: None,
            notes: vec![],
        });

    let (format, mut key_source) = if let Some(fmt) = magic_info.format {
        let ks = match fmt {
            PackageFormat::RawHomebrew => KeySource::NotRequired,
            PackageFormat::Xex | PackageFormat::Xvc => KeySource::Missing,
        };
        (fmt, ks)
    } else {
        detect_format_from_extension(ext)?
    };

    // KeyProvider-Hook (nur Lokalisierung, kein Lesen)
    if matches!(format, PackageFormat::Xex | PackageFormat::Xvc) {
        let vault = KeyVault::from_env();
        if let Ok(KeyLocation::Path(_)) = vault.locate(format) {
            key_source = KeySource::UserProvided;
        }
    }

    Ok(TitlePackage {
        format,
        key_source,
        size: metadata.len(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImageSummary {
    pub image_type: Option<String>,
    pub entry: Option<u64>,
    pub header_size: Option<u32>,
    pub image_size: Option<u32>,
    pub sections: Vec<String>,
    pub imports: Vec<String>,
    pub warnings: Vec<String>,
}

/// Strukturierter XEX2-Header (read-only, best-effort, keine Entschlüsselung).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Xex2Header {
    pub magic: [u8; 4],
    pub module_flags: u32,
    pub pe_data_offset: u32,
    pub security_offset: u32,
    pub optional_header_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XexSecurityInfo {
    pub header_size: Option<u32>,
    pub image_size: Option<u32>,
    pub rsa_signature_size: Option<u32>,
    pub image_info_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XexOptionalHeaderEntry {
    pub key_raw: u32,
    pub id: u32,
    pub value_u32: u32,
    pub value_u64: Option<u64>,
    pub annotation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XexIndex {
    pub header: Option<Xex2Header>,
    pub security: Option<XexSecurityInfo>,
    pub optional_headers: Vec<XexOptionalHeaderEntry>,
    pub imports: Vec<String>,
    pub libraries: Vec<String>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XvcRegion {
    pub index: u32,
    pub offset: u64,
    pub size: u64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XvcIndex {
    pub magic: Option<[u8; 4]>,
    pub file_size: u64,
    pub raw_header_u32: Vec<(u32, u32)>, // (offset, value)
    pub regions: Vec<XvcRegion>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    pub recognized_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ImageIndex {
    Xex2(XexIndex),
    Xvc(XvcIndex),
    Elf {
        summary: ImageSummary,
    },
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsMount {
    pub kind: String,
    pub source: String,
    pub target: String,
    pub read_only: bool,
    pub requires_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MountPlan {
    pub mounts: Vec<VfsMount>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStubResolution {
    pub name: String,
    pub status: &'static str,
    pub note: &'static str,
    pub ordinal: u32,
    pub name_hash: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportThunkStub {
    pub import_index: u32,
    pub name: String,
    pub status: &'static str,
    /// Synthetische Stub-Adresse im Gast-Adressraum (nur Metadaten/Log, kein Patch).
    pub stub_addr: u64,
    pub ordinal: u32,
    pub name_hash: u32,
}

pub fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

pub fn resolve_import_stubs(imports: &[String]) -> Vec<ImportStubResolution> {
    imports
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let lower = name.to_ascii_lowercase();
            let (status, note) = if lower.contains("xboxkrnl") {
                ("stub", "kernel import stub (kein echtes XboxOS)")
            } else if lower.contains("xam") {
                ("stub", "xam import stub (kein echtes XAM)")
            } else if lower.contains("xbdm") {
                ("stub", "debug monitor stub")
            } else if lower.contains("xapi") {
                ("stub", "xapi stub")
            } else {
                ("unknown", "kein Stub bekannt")
            };
            ImportStubResolution {
                name: name.clone(),
                status,
                note,
                ordinal: i as u32,
                name_hash: fnv1a32(name.as_bytes()),
            }
        })
        .collect()
}

/// Baut eine deterministische Import-Thunk-Stub-Tabelle (nur Metadaten, kein Code-Patch).
pub fn build_import_thunk_stub_table(
    imports: &[String],
    stub_base: u64,
    stub_stride: u64,
) -> Vec<ImportThunkStub> {
    resolve_import_stubs(imports)
        .into_iter()
        .map(|r| ImportThunkStub {
            import_index: r.ordinal,
            name: r.name,
            status: r.status,
            stub_addr: stub_base.saturating_add((r.ordinal as u64).saturating_mul(stub_stride)),
            ordinal: r.ordinal,
            name_hash: r.name_hash,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BootPlan {
    pub format: Option<PackageFormat>,
    pub entry: Option<u64>,
    pub image_base: Option<u64>,
    pub image_size: Option<u64>,
    pub requires_key: bool,
    pub imports: Vec<String>,
    pub segments: Vec<LoadSegment>,
    pub mount_plan: MountPlan,
    pub blockers: Vec<String>,
    pub notes: Vec<String>,
    pub pe_reloc_rva: u32,
    pub pe_reloc_size: u32,
    pub pe_format: Option<u16>,
    pub pe_machine: Option<u16>,
    pub pe_subsystem: Option<u16>,
    pub pe_timestamp: u32,
    pub pe_sizeof_headers: u32,
    pub pe_section_count: u32,
    pub pe_import_count: u32,
    pub pe_export_count: u32,
}

impl BootPlan {
    pub fn import_stub_resolutions(&self) -> Vec<ImportStubResolution> {
        resolve_import_stubs(&self.imports)
    }
}

fn _read_u16_be(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}
fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}
fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}
fn read_u64_le(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(off..off + 8)?.try_into().ok()?))
}
fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn extract_ascii_strings_bounded(bytes: &[u8], max_scan: usize, max_items: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let scan = bytes.len().min(max_scan);
    for &b in &bytes[..scan] {
        let printable = b.is_ascii_graphic() || b == b' ' || b == b'.' || b == b'-' || b == b'_';
        if printable {
            if cur.len() < 64 {
                cur.push(b);
            }
        } else {
            if cur.len() >= 4
                && let Ok(s) = std::str::from_utf8(&cur)
            {
                let s = s.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                    if out.len() >= max_items {
                        return out;
                    }
                }
            }
            cur.clear();
        }
    }
    if out.len() < max_items
        && cur.len() >= 4
        && let Ok(s) = std::str::from_utf8(&cur)
    {
        let s = s.trim().to_string();
        if !s.is_empty() {
            out.push(s);
        }
    }
    out
}

fn xex_optional_id_name(id: u32) -> &'static str {
    match id {
        0x0002 => "resource_info",
        0x0003 => "file_format_info",
        0x0005 => "delta_patch_reference",
        0x0080 => "bounding_path",
        0x0081 => "device_id",
        0x0100 => "original_base_address",
        0x0101 => "entry_point",
        0x0102 => "image_base_address",
        0x0103 => "import_libraries",
        0x0105 => "execution_id",
        0x00FF => "original_pe_name",
        0x0407 => "static_libraries",
        0x0408 => "tls_info",
        0x0409 => "default_stack_size",
        _ => "unknown",
    }
}

pub fn parse_xex2_index(bytes: &[u8]) -> Result<XexIndex> {
    if bytes.get(0..4) != Some(b"XEX2") && bytes.get(0..4) != Some(b"XEX1") {
        return Err(Error::Parse("kein XEX-Magic"));
    }
    let mut idx = XexIndex::default();
    let magic = <[u8; 4]>::try_from(&bytes[0..4]).unwrap();
    let module_flags = read_u32_be(bytes, 0x04).unwrap_or(0);
    let pe_data_offset = read_u32_be(bytes, 0x08).unwrap_or(0);
    let security_offset = read_u32_be(bytes, 0x10).unwrap_or(0);
    let optional_header_count = read_u32_be(bytes, 0x14).unwrap_or(0);
    idx.header = Some(Xex2Header {
        magic,
        module_flags,
        pe_data_offset,
        security_offset,
        optional_header_count,
    });

    let so = security_offset as usize;
    if security_offset == 0 {
        idx.warnings.push("security_offset ist 0".into());
    } else if so < 0x18 || so.saturating_add(0x108) > bytes.len() {
        idx.warnings.push(format!(
            "SecurityInfo ausserhalb des Buffers (offset=0x{security_offset:x}, len=0x{:x})",
            bytes.len()
        ));
    }
    let sec = XexSecurityInfo {
        header_size: read_u32_be(bytes, so),
        image_size: read_u32_be(bytes, so + 0x04),
        rsa_signature_size: read_u32_be(bytes, so + 0x08),
        image_info_size: read_u32_be(bytes, so + 0x104),
    };
    if sec.header_size.is_none() || sec.image_size.is_none() {
        idx.notes
            .push("SecurityInfo unvollstaendig (mehr Headerbytes noetig)".into());
    }
    if let (Some(hs), Some(isz)) = (sec.header_size, sec.image_size) {
        if hs as usize > bytes.len() {
            idx.warnings
                .push(format!("header_size groesser als Datei (0x{hs:x})"));
        }
        if isz < hs {
            idx.warnings
                .push(format!("image_size < header_size (0x{isz:x} < 0x{hs:x})"));
        }
    }
    idx.security = Some(sec);

    const MAX_OPTIONAL_HEADERS: u32 = 4096;
    if optional_header_count > MAX_OPTIONAL_HEADERS {
        idx.warnings.push(format!(
            "optional_header_count zu gross ({optional_header_count}), begrenzt auf {MAX_OPTIONAL_HEADERS}"
        ));
    }
    let max_count = optional_header_count.min(MAX_OPTIONAL_HEADERS);
    let dir_start = 0x18usize;
    let dir_end = dir_start.saturating_add((max_count as usize).saturating_mul(8));
    if dir_end > bytes.len() {
        idx.warnings.push(format!(
            "Optional-Header-Verzeichnis abgeschnitten (need_end=0x{dir_end:x}, len=0x{:x})",
            bytes.len()
        ));
    }

    let mut dir_off = dir_start;
    for _ in 0..max_count {
        let key_raw = match read_u32_be(bytes, dir_off) {
            Some(v) => v,
            None => {
                idx.notes
                    .push("Optional-Header-Verzeichnis abgeschnitten".into());
                break;
            }
        };
        let value_u32 = read_u32_be(bytes, dir_off + 4).unwrap_or(0);
        let id = key_raw >> 8;
        let kind = key_raw & 0xFF;
        let mut annotation = format!("{} (kind=0x{kind:02x})", xex_optional_id_name(id));
        // best-effort value interpretation
        let mut value_u64 = None;
        if kind == 0x01 {
            value_u64 = Some(value_u32 as u64);
        } else {
            // many entries store an offset to a data block; first u32 often is size (best-effort)
            let off = value_u32 as usize;
            if off >= bytes.len() {
                idx.warnings.push(format!(
                    "optional header id=0x{id:04x} zeigt ausserhalb (off=0x{value_u32:x})"
                ));
                annotation.push_str(&format!(", ptr_out_of_bounds=0x{value_u32:x}"));
            } else if let Some(sz) = read_u32_be(bytes, off) {
                let end = off.saturating_add(sz as usize);
                if end > bytes.len() {
                    idx.warnings.push(format!(
                        "optional header id=0x{id:04x} data_size ausserhalb (off=0x{off:x}, size=0x{sz:x})"
                    ));
                }
                annotation.push_str(&format!(", data@0x{value_u32:x}, data_size=0x{sz:x}"));

                // Bounded metadata stub: nur Namenskandidaten, keine Semantik/Keys/Signatur.
                if id == 0x0103 || id == 0x0407 || id == 0x00ff {
                    let scan_end = end.min(bytes.len()).min(off.saturating_add(4096));
                    if off + 4 <= scan_end {
                        let names =
                            extract_ascii_strings_bounded(&bytes[off + 4..scan_end], 4096, 32);
                        if !names.is_empty() {
                            annotation.push_str(&format!(", name_candidates={}", names.len()));
                            match id {
                                0x0103 => idx.imports.extend(names),
                                0x0407 => idx.libraries.extend(names),
                                _ => idx.libraries.extend(names),
                            }
                        }
                    }
                }
            } else {
                annotation.push_str(&format!(", ptr_or_value=0x{value_u32:x}"));
            }
        }
        idx.optional_headers.push(XexOptionalHeaderEntry {
            key_raw,
            id,
            value_u32,
            value_u64,
            annotation,
        });
        dir_off += 8;
    }
    idx.notes.push(
        "Best-effort XEX-Index: nur Strukturfelder, keine Entschluesselung/keine Keys".into(),
    );
    Ok(idx)
}
/// POC-Ladeplan fuer synthetische, unverschluesselte Homebrew-XEX2-Dateien.
/// Keine Keys, keine Entschluesselung, keine Signaturpruefung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xex2LoadImage {
    pub entry: u64,
    pub image_base: u64,
    pub load_addr: u64,
    pub image: Vec<u8>,
    pub pe_reloc_rva: u32,
    pub pe_reloc_size: u32,
    pub pe_format: Option<u16>,
    pub pe_imports: Vec<PeImport>,
    pub pe_exports: Vec<PeExport>,
}

/// Baut eine synthetische, unverschluesselte XEX2-POC-Datei (nur fuer Tests/Demo).
/// Layout (POC): [XEX2-Header+Optional+Security] + Padding + Payload.
/// Keine Keys, keine Signatur, keine echte XEX2-Semantik.
pub fn make_synthetic_unencrypted_xex2_poc(
    payload: &[u8],
    image_base: u32,
    entry_offset: u32,
) -> Vec<u8> {
    let header_size: u32 = 0x200;
    let image_size = header_size as usize + payload.len();
    let mut buf = vec![0u8; image_size];
    buf[0..4].copy_from_slice(b"XEX2");
    buf[0x04..0x08].copy_from_slice(&0u32.to_be_bytes()); // module_flags (POC)
    buf[0x08..0x0C].copy_from_slice(&0u32.to_be_bytes()); // pe_data_offset (unused POC)
    buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
    buf[0x14..0x18].copy_from_slice(&2u32.to_be_bytes()); // optional_header_count

    let k1 = (0x0101u32 << 8) | 0x01; // entry_point
    buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    buf[0x1C..0x20].copy_from_slice(&(image_base.wrapping_add(entry_offset)).to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01; // image_base
    buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    buf[0x24..0x28].copy_from_slice(&image_base.to_be_bytes());

    // SecurityInfo (minimal)
    buf[0x80..0x84].copy_from_slice(&header_size.to_be_bytes());
    buf[0x84..0x88].copy_from_slice(&(image_size as u32).to_be_bytes());

    let payload_off = header_size as usize;
    buf[payload_off..payload_off + payload.len()].copy_from_slice(payload);
    buf
}

/// Wendet PE-Base-Relocations auf ein gemapptes Image an (POC, bounded).
/// Unterstuetzt ABSOLUTE(0), HIGHLOW(3, PE32), DIR64(10, PE32+).
pub fn apply_pe_base_relocs(
    image: &mut [u8],
    image_base: u64,
    actual_base: u64,
    reloc_rva: u32,
    reloc_size: u32,
    pe_format: Option<u16>,
) -> Result<u32> {
    if image_base == actual_base || reloc_rva == 0 || reloc_size == 0 {
        return Ok(0);
    }
    let delta = actual_base.wrapping_sub(image_base);
    let mut off = reloc_rva as usize;
    let end = off.saturating_add(reloc_size as usize).min(image.len());
    let mut applied: u32 = 0;
    while off + 8 <= end {
        let page_rva =
            read_u32_le(image, off).ok_or(Error::Parse("reloc page rva fehlt"))? as usize;
        let block_size =
            read_u32_le(image, off + 4).ok_or(Error::Parse("reloc block size fehlt"))? as usize;
        if block_size < 8 || off + block_size > end {
            break;
        }
        let entries = (block_size - 8) / 2;
        for i in 0..entries {
            let eoff = off + 8 + i * 2;
            let entry = read_u16_le(image, eoff).ok_or(Error::Parse("reloc entry fehlt"))?;
            let typ = (entry >> 12) & 0xF;
            let delta_off = (entry & 0x0FFF) as usize;
            let target = page_rva.saturating_add(delta_off);
            match typ {
                0 => {} // ABSOLUTE
                3 => {
                    if pe_format != Some(0x10b) && pe_format.is_some() {
                        return Err(Error::Unsupported("HIGHLOW reloc nur fuer PE32"));
                    }
                    if target + 4 > image.len() {
                        return Err(Error::OutOfBounds {
                            addr: target as u64,
                            len: 4,
                        });
                    }
                    let v = read_u32_le(image, target).ok_or(Error::Parse("reloc target fehlt"))?;
                    let patched = (v as u64).wrapping_add(delta) as u32;
                    image[target..target + 4].copy_from_slice(&patched.to_le_bytes());
                    applied += 1;
                }
                10 => {
                    if pe_format != Some(0x20b) && pe_format.is_some() {
                        return Err(Error::Unsupported("DIR64 reloc nur fuer PE32+"));
                    }
                    if target + 8 > image.len() {
                        return Err(Error::OutOfBounds {
                            addr: target as u64,
                            len: 8,
                        });
                    }
                    let v = read_u64_le(image, target).ok_or(Error::Parse("reloc target fehlt"))?;
                    let patched = v.wrapping_add(delta);
                    image[target..target + 8].copy_from_slice(&patched.to_le_bytes());
                    applied += 1;
                }
                _ => return Err(Error::Unsupported("unbekannter PE reloc type")),
            }
            if applied > 65536 {
                return Err(Error::Unsupported("zu viele PE relocs"));
            }
        }
        off += block_size;
    }
    Ok(applied)
}

/// Wendet (falls vorhanden) PE-Base-Relocs fuer die gewaehlte Load-Adresse an.
pub fn relocate_xex2_poc_image(img: &Xex2LoadImage, load_addr: u64) -> Result<(Vec<u8>, u32)> {
    let mut image = img.image.clone();
    let applied = apply_pe_base_relocs(
        &mut image,
        img.image_base,
        load_addr,
        img.pe_reloc_rva,
        img.pe_reloc_size,
        img.pe_format,
    )?;
    Ok((image, applied))
}

/// Berechnet eine deterministische Gast-Abbildung fuer den synthetischen POC-Pfad.
/// Liefert (load_addr, entry_addr). Keine Relocs/Imports/Signatur.
pub fn plan_xex2_poc_guest_mapping(
    img: &Xex2LoadImage,
    guest_ram_len: u64,
    fallback_load_addr: u64,
) -> Result<(u64, u64)> {
    let image_len = img.image.len() as u64;
    if image_len > guest_ram_len {
        return Err(Error::OutOfBounds {
            addr: fallback_load_addr,
            len: image_len,
        });
    }

    // Bevorzuge image_base nur wenn komplett im Gast-RAM abbildbar.
    let base_ok = img
        .image_base
        .checked_add(image_len)
        .is_some_and(|end| end <= guest_ram_len);
    let load_addr = if base_ok {
        img.image_base
    } else {
        fallback_load_addr
    };

    let end = load_addr.checked_add(image_len).ok_or(Error::OutOfBounds {
        addr: load_addr,
        len: image_len,
    })?;
    if end > guest_ram_len {
        return Err(Error::OutOfBounds {
            addr: load_addr,
            len: image_len,
        });
    }

    let entry_off = img.entry.checked_sub(img.image_base).ok_or(Error::Parse(
        "XEX2 entry liegt vor image_base (POC nicht unterstuetzt)",
    ))?;
    let entry_addr = load_addr
        .checked_add(entry_off)
        .ok_or(Error::Parse("XEX2 entry overflow"))?;
    if entry_addr < load_addr || entry_addr >= end {
        return Err(Error::Parse("XEX2 entry ausserhalb des geladenen Images"));
    }
    Ok((load_addr, entry_addr))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PeSectionMap {
    name: String,
    virtual_address: u32,
    virtual_size: u32,
    raw_ptr: u32,
    raw_size: u32,
    characteristics: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PeImagePlan {
    image_base: u64,
    entry_rva: u32,
    size_of_image: u32,
    reloc_rva: u32,
    reloc_size: u32,
    sections: Vec<PeSectionMap>,
}

fn pe_rva_to_file_offset(plan: &PeImagePlan, pe_off: usize, rva: u32) -> Option<usize> {
    for s in &plan.sections {
        let va = s.virtual_address;
        let span = std::cmp::max(s.virtual_size, s.raw_size);
        if rva >= va && (rva as u64) < (va as u64) + (span as u64) {
            let delta = (rva - va) as usize;
            let raw = s.raw_ptr as usize;
            if delta <= s.raw_size as usize {
                return pe_off.checked_add(raw)?.checked_add(delta);
            }
        }
    }
    // fallback: header/raw area
    pe_off.checked_add(rva as usize)
}

fn read_cstring(bytes: &[u8], off: usize, max: usize) -> Option<String> {
    let mut out = Vec::new();
    for i in 0..max {
        let b = *bytes.get(off + i)?;
        if b == 0 {
            break;
        }
        if !(b.is_ascii_graphic() || b == b' ' || b == b'.' || b == b'-' || b == b'_') {
            return None;
        }
        out.push(b);
    }
    if out.is_empty() {
        return None;
    }
    String::from_utf8(out).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeImport {
    pub dll: String,
    pub name: Option<String>,
    pub ordinal: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeExport {
    pub name: String,
    pub ordinal: u16,
}

pub fn parse_pe_imports(bytes: &[u8], pe_off: usize) -> Result<Vec<PeImport>> {
    let plan = parse_pe_image_plan(bytes, pe_off)?;
    // data dir 1 = import table
    let coff = pe_off + 4;
    let opt_size =
        read_u16_le(bytes, coff + 16).ok_or(Error::Parse("PE opt header size fehlt"))? as usize;
    let opt = coff + 20;
    let magic = read_u16_le(bytes, opt).ok_or(Error::Parse("PE optional magic fehlt"))?;
    let data_dirs_off = match magic {
        0x10b => opt + 96,
        0x20b => opt + 112,
        _ => return Err(Error::Unsupported("PE optional header magic unbekannt")),
    };
    let _ = opt_size;
    let import_rva = read_u32_le(bytes, data_dirs_off + 8).unwrap_or(0);
    let import_size = read_u32_le(bytes, data_dirs_off + 12).unwrap_or(0);
    if import_rva == 0 || import_size == 0 {
        return Ok(Vec::new());
    }
    let mut imports = Vec::new();
    let mut desc_off =
        pe_rva_to_file_offset(&plan, pe_off, import_rva).ok_or(Error::Parse("import dir rva"))?;
    for _ in 0..256 {
        if desc_off + 20 > bytes.len() {
            return Err(Error::Parse("import descriptor truncated"));
        }
        let oft = read_u32_le(bytes, desc_off).unwrap_or(0);
        let name_rva = read_u32_le(bytes, desc_off + 12).unwrap_or(0);
        let ft = read_u32_le(bytes, desc_off + 16).unwrap_or(0);
        if oft == 0 && name_rva == 0 && ft == 0 {
            break;
        }
        let dll = if name_rva != 0 {
            pe_rva_to_file_offset(&plan, pe_off, name_rva)
                .and_then(|noff| read_cstring(bytes, noff, 128))
                .unwrap_or_else(|| "<invalid>".to_string())
        } else {
            "<unknown>".to_string()
        };
        let thunk_rva = if oft != 0 { oft } else { ft };
        if thunk_rva == 0 {
            imports.push(PeImport {
                dll,
                name: None,
                ordinal: None,
            });
            desc_off += 20;
            continue;
        }
        let mut toff = pe_rva_to_file_offset(&plan, pe_off, thunk_rva)
            .ok_or(Error::Parse("import thunk rva"))?;
        let mut count = 0usize;
        loop {
            if count >= 512 {
                break;
            }
            count += 1;
            if magic == 0x20b {
                let Some(v) = read_u64_le(bytes, toff) else {
                    break;
                };
                if v == 0 {
                    break;
                }
                let ordinal_flag = (v & 0x8000_0000_0000_0000) != 0;
                if ordinal_flag {
                    imports.push(PeImport {
                        dll: dll.clone(),
                        name: None,
                        ordinal: Some((v & 0xFFFF) as u16),
                    });
                } else {
                    let hint_name_rva = (v & 0x7FFF_FFFF) as u32;
                    let n = pe_rva_to_file_offset(&plan, pe_off, hint_name_rva)
                        .and_then(|noff| read_cstring(bytes, noff + 2, 128));
                    imports.push(PeImport {
                        dll: dll.clone(),
                        name: n,
                        ordinal: None,
                    });
                }
                toff += 8;
            } else {
                let Some(v) = read_u32_le(bytes, toff) else {
                    break;
                };
                if v == 0 {
                    break;
                }
                let ordinal_flag = (v & 0x8000_0000) != 0;
                if ordinal_flag {
                    imports.push(PeImport {
                        dll: dll.clone(),
                        name: None,
                        ordinal: Some((v & 0xFFFF) as u16),
                    });
                } else {
                    let hint_name_rva = v & 0x7FFF_FFFF;
                    let n = pe_rva_to_file_offset(&plan, pe_off, hint_name_rva)
                        .and_then(|noff| read_cstring(bytes, noff + 2, 128));
                    imports.push(PeImport {
                        dll: dll.clone(),
                        name: n,
                        ordinal: None,
                    });
                }
                toff += 4;
            }
        }
        if count == 1 && imports.last().is_none() {
            // nothing
        }
        desc_off += 20;
    }
    Ok(imports)
}

fn parse_pe_image_plan(bytes: &[u8], pe_off: usize) -> Result<PeImagePlan> {
    if bytes.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        return Err(Error::Parse("PE signature fehlt"));
    }
    let coff = pe_off + 4;
    let _machine = read_u16_le(bytes, coff).ok_or(Error::Parse("PE machine fehlt"))?;
    let num_sections =
        read_u16_le(bytes, coff + 2).ok_or(Error::Parse("PE section count fehlt"))? as usize;
    let opt_size =
        read_u16_le(bytes, coff + 16).ok_or(Error::Parse("PE opt header size fehlt"))? as usize;
    let opt = coff + 20;
    if bytes.len() < opt + opt_size {
        return Err(Error::OutOfBounds {
            addr: opt as u64,
            len: opt_size as u64,
        });
    }
    let magic = read_u16_le(bytes, opt).ok_or(Error::Parse("PE optional magic fehlt"))?;
    let (image_base, entry_rva, size_of_image, data_dirs_off) = match magic {
        0x10b => {
            let entry = read_u32_le(bytes, opt + 16).ok_or(Error::Parse("PE32 entry fehlt"))?;
            let ib =
                read_u32_le(bytes, opt + 28).ok_or(Error::Parse("PE32 image base fehlt"))? as u64;
            let soi =
                read_u32_le(bytes, opt + 56).ok_or(Error::Parse("PE32 size_of_image fehlt"))?;
            (ib, entry, soi, opt + 96)
        }
        0x20b => {
            let entry = read_u32_le(bytes, opt + 16).ok_or(Error::Parse("PE32+ entry fehlt"))?;
            let ib = read_u64_le(bytes, opt + 24).ok_or(Error::Parse("PE32+ image base fehlt"))?;
            let soi =
                read_u32_le(bytes, opt + 56).ok_or(Error::Parse("PE32+ size_of_image fehlt"))?;
            (ib, entry, soi, opt + 112)
        }
        _ => return Err(Error::Unsupported("PE optional header magic unbekannt")),
    };
    if size_of_image == 0 || size_of_image as usize > 16 * 1024 * 1024 {
        return Err(Error::Unsupported("PE size_of_image ungueltig/zu gross"));
    }
    let reloc_rva = read_u32_le(bytes, data_dirs_off + 5 * 8).unwrap_or(0);
    let reloc_size = read_u32_le(bytes, data_dirs_off + 5 * 8 + 4).unwrap_or(0);

    let sect_table = opt + opt_size;
    let mut sections = Vec::new();
    for i in 0..num_sections {
        let off = sect_table + i * 40;
        if off + 40 > bytes.len() {
            return Err(Error::OutOfBounds {
                addr: off as u64,
                len: 40,
            });
        }
        let virtual_size =
            read_u32_le(bytes, off + 8).ok_or(Error::Parse("PE section vsize fehlt"))?;
        let virtual_address =
            read_u32_le(bytes, off + 12).ok_or(Error::Parse("PE section va fehlt"))?;
        let raw_size =
            read_u32_le(bytes, off + 16).ok_or(Error::Parse("PE section raw size fehlt"))?;
        let raw_ptr =
            read_u32_le(bytes, off + 20).ok_or(Error::Parse("PE section raw ptr fehlt"))?;
        let characteristics =
            read_u32_le(bytes, off + 36).ok_or(Error::Parse("PE section characteristics fehlt"))?;
        let name_bytes = bytes.get(off..off + 8).unwrap_or(&[0; 8]);
        let name_len = name_bytes.iter().position(|b| *b == 0).unwrap_or(8);
        let name = String::from_utf8_lossy(&name_bytes[..name_len]).to_string();
        let name = if name.is_empty() {
            format!("sec{i}")
        } else {
            name
        };
        sections.push(PeSectionMap {
            name,
            virtual_address,
            virtual_size,
            raw_ptr,
            raw_size,
            characteristics,
        });
    }
    Ok(PeImagePlan {
        image_base,
        entry_rva,
        size_of_image,
        reloc_rva,
        reloc_size,
        sections,
    })
}

fn map_pe_image(bytes: &[u8], pe_off: usize) -> Result<(PeImagePlan, Vec<u8>)> {
    let plan = parse_pe_image_plan(bytes, pe_off)?;
    let mut image = vec![0u8; plan.size_of_image as usize];
    let header_copy = plan
        .sections
        .iter()
        .map(|s| s.raw_ptr)
        .filter(|p| *p > 0)
        .min()
        .unwrap_or(plan.size_of_image)
        .min(plan.size_of_image) as usize;
    let header_copy = header_copy
        .min(bytes.len().saturating_sub(pe_off))
        .min(image.len());
    if pe_off + header_copy <= bytes.len() {
        image[..header_copy].copy_from_slice(&bytes[pe_off..pe_off + header_copy]);
    }
    for s in &plan.sections {
        let dst = s.virtual_address as usize;
        let copy = (s.virtual_size as usize).min(s.raw_size as usize);
        if copy == 0 {
            continue;
        }
        // raw_ptr ist relativ zum PE-Start innerhalb des Containers (synthetischer POC).
        let src = pe_off
            .checked_add(s.raw_ptr as usize)
            .ok_or(Error::OutOfBounds {
                addr: pe_off as u64,
                len: s.raw_ptr as u64,
            })?;
        if src.checked_add(copy).is_none_or(|e| e > bytes.len()) {
            return Err(Error::OutOfBounds {
                addr: src as u64,
                len: copy as u64,
            });
        }
        if dst.checked_add(copy).is_none_or(|e| e > image.len()) {
            return Err(Error::OutOfBounds {
                addr: dst as u64,
                len: copy as u64,
            });
        }
        image[dst..dst + copy].copy_from_slice(&bytes[src..src + copy]);
    }
    Ok((plan, image))
}

fn pe_data_directory_name(index: usize) -> &'static str {
    match index {
        0 => "export",
        1 => "import",
        2 => "resource",
        3 => "exception",
        4 => "security",
        5 => "basereloc",
        6 => "debug",
        7 => "arch",
        8 => "globalptr",
        9 => "tls",
        10 => "loadconfig",
        11 => "boundimport",
        12 => "iat",
        13 => "delayimport",
        14 => "clr",
        _ => "other",
    }
}

fn parse_pe_data_directories(bytes: &[u8], pe_off: usize) -> Result<Vec<(String, u32, u32)>> {
    let coff = pe_off + 4;
    let opt = coff + 20;
    let magic = read_u16_le(bytes, opt).ok_or(Error::Parse("PE optional magic fehlt"))?;
    let (data_dirs_off, count) = match magic {
        0x10b => (opt + 96, 16usize),
        0x20b => (opt + 112, 16usize),
        _ => return Err(Error::Unsupported("PE optional header magic unbekannt")),
    };
    let mut out = Vec::new();
    for i in 0..count {
        let off = data_dirs_off + i * 8;
        let rva = read_u32_le(bytes, off).unwrap_or(0);
        let size = read_u32_le(bytes, off + 4).unwrap_or(0);
        if rva == 0 && size == 0 {
            continue;
        }
        out.push((pe_data_directory_name(i).to_string(), rva, size));
    }
    Ok(out)
}

pub fn parse_pe_exports(bytes: &[u8], pe_off: usize) -> Result<Vec<PeExport>> {
    let plan = parse_pe_image_plan(bytes, pe_off)?;
    let coff = pe_off + 4;
    let opt = coff + 20;
    let magic = read_u16_le(bytes, opt).ok_or(Error::Parse("PE optional magic fehlt"))?;
    let data_dirs_off = match magic {
        0x10b => opt + 96,
        0x20b => opt + 112,
        _ => return Err(Error::Unsupported("PE optional header magic unbekannt")),
    };
    let export_rva = read_u32_le(bytes, data_dirs_off).unwrap_or(0);
    let export_size = read_u32_le(bytes, data_dirs_off + 4).unwrap_or(0);
    if export_rva == 0 || export_size == 0 {
        return Ok(Vec::new());
    }
    let dir_off =
        pe_rva_to_file_offset(&plan, pe_off, export_rva).ok_or(Error::Parse("export dir rva"))?;
    if dir_off + 40 > bytes.len() {
        return Err(Error::Parse("export dir out of bounds"));
    }
    let ordinal_base = read_u32_le(bytes, dir_off + 16).unwrap_or(0) as u16;
    let number_of_names = read_u32_le(bytes, dir_off + 24).unwrap_or(0).min(512);
    let names_rva = read_u32_le(bytes, dir_off + 32).unwrap_or(0);
    let ordinals_rva = read_u32_le(bytes, dir_off + 36).unwrap_or(0);
    if number_of_names == 0 || names_rva == 0 || ordinals_rva == 0 {
        return Ok(Vec::new());
    }
    let names_off =
        pe_rva_to_file_offset(&plan, pe_off, names_rva).ok_or(Error::Parse("export names rva"))?;
    let ords_off = pe_rva_to_file_offset(&plan, pe_off, ordinals_rva)
        .ok_or(Error::Parse("export ordinals rva"))?;
    let mut out = Vec::new();
    for i in 0..(number_of_names as usize) {
        let name_rva = read_u32_le(bytes, names_off + i * 4).unwrap_or(0);
        let ord_index = read_u16_le(bytes, ords_off + i * 2).unwrap_or(0);
        if name_rva == 0 {
            continue;
        }
        let Some(name_off) = pe_rva_to_file_offset(&plan, pe_off, name_rva) else {
            continue;
        };
        let Some(name) = read_cstring(bytes, name_off, 128) else {
            continue;
        };
        out.push(PeExport {
            name,
            ordinal: ordinal_base.wrapping_add(ord_index),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.ordinal.cmp(&b.ordinal)));
    out.dedup();
    Ok(out)
}

pub fn load_unencrypted_xex2_poc(bytes: &[u8]) -> Result<Xex2LoadImage> {
    let idx = parse_xex2_index(bytes)?;
    let header = idx
        .header
        .as_ref()
        .ok_or(Error::Parse("XEX2 header fehlt"))?;
    let sec = idx
        .security
        .as_ref()
        .ok_or(Error::Parse("XEX2 security fehlt"))?;
    let header_size = sec
        .header_size
        .ok_or(Error::Parse("XEX2 header_size fehlt"))? as usize;
    let image_size = sec
        .image_size
        .ok_or(Error::Parse("XEX2 image_size fehlt"))? as usize;
    if header_size == 0 || image_size == 0 {
        return Err(Error::Parse("XEX2 image/header size ist 0"));
    }
    if header_size > image_size {
        return Err(Error::Parse("XEX2 header_size > image_size"));
    }
    if image_size > bytes.len() {
        return Err(Error::Parse("XEX2 image_size ausserhalb der Datei"));
    }
    if image_size > 16 * 1024 * 1024 {
        return Err(Error::Unsupported("XEX2 POC image zu gross"));
    }

    let mut entry = None;
    let mut image_base = None;
    for oh in &idx.optional_headers {
        if oh.id == 0x0101 {
            entry = Some(oh.value_u32 as u64);
        }
        if oh.id == 0x0102 {
            image_base = Some(oh.value_u32 as u64);
        }
    }
    let entry = entry.ok_or(Error::Parse("XEX2 entry_point fehlt"))?;
    let image_base = image_base.ok_or(Error::Parse("XEX2 image_base fehlt"))?;

    // Wenn pe_data_offset auf plain PE zeigt: Section-Mapping (unverschluesselt, POC).
    let pe_off = header.pe_data_offset as usize;
    if bytes.get(pe_off..pe_off + 4) == Some(b"PE\0\0") {
        let (plan, image) = map_pe_image(bytes, pe_off)?;
        let pe_entry = plan
            .image_base
            .checked_add(plan.entry_rva as u64)
            .ok_or(Error::Parse("PE entry overflow"))?;
        let entry = if pe_entry != 0 { pe_entry } else { entry };
        let image_base = if plan.image_base != 0 {
            plan.image_base
        } else {
            image_base
        };
        let pe_format = Some(match bytes.get(pe_off + 24..pe_off + 26) {
            Some(b) => u16::from_le_bytes([b[0], b[1]]),
            None => 0,
        });
        let pe_imports = parse_pe_imports(bytes, pe_off).unwrap_or_default();
        let pe_exports = parse_pe_exports(bytes, pe_off).unwrap_or_default();
        return Ok(Xex2LoadImage {
            entry,
            image_base,
            load_addr: image_base,
            image,
            pe_reloc_rva: plan.reloc_rva,
            pe_reloc_size: plan.reloc_size,
            pe_format,
            pe_imports,
            pe_exports,
        });
    }

    // Synthetischer POC-Contract: das unverschluesselte Image liegt direkt im File
    // (kein PE-Entpacken, keine Imports/Relocs, keine Signaturpruefung).
    let image = bytes[..image_size].to_vec();
    let _ = header;
    Ok(Xex2LoadImage {
        entry,
        image_base,
        load_addr: image_base,
        image,
        pe_reloc_rva: 0,
        pe_reloc_size: 0,
        pe_format: None,
        pe_imports: Vec::new(),
        pe_exports: Vec::new(),
    })
}

pub fn parse_xvc_index(bytes: &[u8]) -> Result<XvcIndex> {
    let magic = bytes.get(0..4).and_then(|s| <[u8; 4]>::try_from(s).ok());
    let mut idx = XvcIndex {
        magic,
        file_size: bytes.len() as u64,
        raw_header_u32: vec![],
        regions: vec![],
        notes: vec![],
        warnings: vec![],
        recognized_fields: vec![],
    };
    match magic {
        Some(m) if &m == b"XVCP" || &m == b"XVC2" || &m == b"XVD0" => {
            idx.recognized_fields
                .push(format!("magic={}", String::from_utf8_lossy(&m)));
            idx.notes.push(
                "XVC/XVD-Container erkannt (vorlaeufig, read-only). Struktur nicht vollstaendig verifiziert.".into(),
            );
        }
        _ => return Err(Error::Parse("kein XVC/XVD-Magic")),
    }

    // Bounded raw header dwords (keine Semantikannahmen ohne verifizierte Spec).
    let max_off = bytes.len().min(0x100);
    let mut off = 0usize;
    while off + 4 <= max_off {
        if let Some(v) = read_u32_be(bytes, off) {
            idx.raw_header_u32.push((off as u32, v));
            if off <= 0x20 {
                idx.recognized_fields
                    .push(format!("hdr_u32@0x{off:02x}=0x{v:08x}"));
            }
        }
        off += 4;
    }

    if bytes.len() < 0x200 {
        idx.warnings.push(format!(
            "Containerdatei sehr klein ({} bytes) - Header moeglicherweise unvollstaendig",
            bytes.len()
        ));
    }

    // Region-Metadaten: ohne verifizierte Spec/Keys nur als leerer, expliziter Stub.
    idx.notes.push(
        "Region-Metadaten nicht geparst: benoetigt verifizierte XVD-Spec/Keys; keine Entschluesselung."
            .into(),
    );
    idx.notes
        .push("Keine Entschluesselung/keine Keys; nur read-only Container-Metadaten".into());
    Ok(idx)
}
pub fn build_mount_plan(format: PackageFormat, source_name: &str) -> MountPlan {
    match format {
        PackageFormat::RawHomebrew => MountPlan {
            mounts: vec![
                VfsMount { kind: "host-file".into(), source: source_name.into(), target: "/homebrew/image".into(), read_only: true, requires_key: false },
                VfsMount { kind: "host-dir".into(), source: ".".into(), target: "/host".into(), read_only: true, requires_key: false },
            ],
            notes: vec!["POC-Mountplan: nur Host-Pfade, kein Container-Decrypt".into()],
        },
        PackageFormat::Xex => MountPlan {
            mounts: vec![
                VfsMount { kind: "xex-image".into(), source: source_name.into(), target: "/title/image.xex".into(), read_only: true, requires_key: true },
                VfsMount { kind: "title-root".into(), source: "<unresolved>".into(), target: "/title".into(), read_only: true, requires_key: true },
            ],
            notes: vec!["XEX-Mountplan vorläufig: echter Inhalt benötigt nutzerbereitgestellte Keys/Entschlüsselung (nicht im Repo)".into()],
        },
        PackageFormat::Xvc => MountPlan {
            mounts: vec![
                VfsMount { kind: "xvc-container".into(), source: source_name.into(), target: "/pkg".into(), read_only: true, requires_key: true },
                VfsMount { kind: "xvc-content".into(), source: "<unresolved>".into(), target: "/title".into(), read_only: true, requires_key: true },
            ],
            notes: vec!["XVC-Mountplan vorläufig: Container-Metadaten only; Mount erst nach verifizierter Struktur + nutzerseitigen Keys".into()],
        },
    }
}

pub fn build_boot_plan(format: PackageFormat, bytes: &[u8], source_name: &str) -> BootPlan {
    match format {
        PackageFormat::RawHomebrew => {
            let mut plan = BootPlan {
                format: Some(format),
                requires_key: false,
                mount_plan: build_mount_plan(format, source_name),
                ..Default::default()
            };
            match parse_elf_load_plan(bytes) {
                Ok(lp) => {
                    plan.entry = lp.entry;
                    plan.segments = lp.segments;
                    plan.notes = lp.notes;
                    plan.notes.push("Homebrew ELF Load-Plan (POC)".into());
                }
                Err(e) => {
                    plan.blockers.push("elf-load-plan-unavailable".into());
                    plan.notes.push(format!("ELF load plan unavailable: {e}"));
                }
            }
            if plan.entry.is_none() {
                plan.blockers.push("missing-entry".into());
            }
            if plan.segments.is_empty() {
                plan.blockers.push("missing-load-segments".into());
            }
            plan
        }
        PackageFormat::Xex => {
            let mut plan = BootPlan {
                format: Some(format),
                requires_key: true,
                mount_plan: build_mount_plan(format, source_name),
                ..Default::default()
            };
            match parse_xex2_index(bytes) {
                Ok(idx) => {
                    if let Some(sec) = &idx.security {
                        plan.image_size = sec.image_size.map(|v| v as u64);
                    }
                    for oh in &idx.optional_headers {
                        if oh.id == 0x0101 {
                            plan.entry = Some(oh.value_u32 as u64);
                        }
                        if oh.id == 0x0102 {
                            plan.image_base = Some(oh.value_u32 as u64);
                        }
                        if oh.id == 0x0103 && idx.imports.is_empty() {
                            plan.imports
                                .push(format!("import_libraries@0x{:x}", oh.value_u32));
                        }
                    }
                    if !idx.imports.is_empty() {
                        plan.imports = idx.imports.clone();
                    }
                    if !idx.libraries.is_empty() {
                        plan.notes.push(format!(
                            "library_name_candidates={}",
                            idx.libraries.join(",")
                        ));
                    }
                    if !idx.warnings.is_empty() {
                        plan.notes
                            .push(format!("xex-index-warnings={}", idx.warnings.len()));
                    }
                    plan.notes.extend(idx.notes.clone());
                    // POC: plain-PE Reloc/Import-Report (nur wenn unverschluesseltes PE im Container liegt)
                    let pe_off = idx.header.as_ref().map(|h| h.pe_data_offset as usize);
                    match pe_off {
                        Some(0) => {
                            plan.notes
                                .push("pe-image: not-mapped (pe_data_offset is zero)".into());
                        }
                        Some(pe_off) if bytes.get(pe_off..pe_off + 4) == Some(b"PE\0\0") => {
                            match parse_pe_image_plan(bytes, pe_off) {
                                Ok(pe) => {
                                    plan.pe_reloc_rva = pe.reloc_rva;
                                    plan.pe_reloc_size = pe.reloc_size;
                                    plan.pe_format =
                                        Some(match bytes.get(pe_off + 24..pe_off + 26) {
                                            Some(b) => u16::from_le_bytes([b[0], b[1]]),
                                            None => 0,
                                        });
                                    let coff = pe_off + 4;
                                    let machine = read_u16_le(bytes, coff).unwrap_or(0);
                                    let timestamp = read_u32_le(bytes, coff + 4).unwrap_or(0);
                                    let characteristics =
                                        read_u16_le(bytes, coff + 18).unwrap_or(0);
                                    let opt = coff + 20;
                                    let subsystem = read_u16_le(bytes, opt + 68).unwrap_or(0);
                                    let sizeof_headers = read_u32_le(bytes, opt + 60).unwrap_or(0);
                                    plan.pe_machine = Some(machine);
                                    plan.pe_subsystem = Some(subsystem);
                                    plan.pe_timestamp = timestamp;
                                    plan.pe_sizeof_headers = sizeof_headers;
                                    plan.pe_section_count = pe.sections.len() as u32;
                                    plan.notes.push(format!(
                                "pe-header: machine=0x{machine:x} subsystem=0x{subsystem:x} timestamp=0x{timestamp:x} characteristics=0x{characteristics:x} sizeof_headers=0x{sizeof_headers:x}"
                            ));
                                    plan.notes.push(format!(
                                        "pe-reloc: rva=0x{:x} size=0x{:x} format=0x{:x}",
                                        plan.pe_reloc_rva,
                                        plan.pe_reloc_size,
                                        plan.pe_format.unwrap_or(0)
                                    ));
                                    for (i, s) in pe.sections.iter().enumerate() {
                                        let mut flags = String::new();
                                        if s.characteristics & 0x4000_0000 != 0 {
                                            flags.push('R');
                                        }
                                        if s.characteristics & 0x8000_0000 != 0 {
                                            flags.push('W');
                                        }
                                        if s.characteristics & 0x2000_0000 != 0 {
                                            flags.push('X');
                                        }
                                        if flags.is_empty() {
                                            flags.push('-');
                                        }
                                        plan.notes.push(format!(
                                    "pe-section[{}]: name={} va=0x{:x} vsize=0x{:x} raw=0x{:x} flags={}",
                                    i, s.name, s.virtual_address, s.virtual_size, s.raw_size, flags
                                ));
                                    }
                                    if let Ok(dd) = parse_pe_data_directories(bytes, pe_off) {
                                        if !dd.is_empty() {
                                            let preview: Vec<String> = dd
                                                .iter()
                                                .take(8)
                                                .map(|(n, rva, sz)| {
                                                    format!("{n}@0x{rva:x}+0x{sz:x}")
                                                })
                                                .collect();
                                            plan.notes.push(format!(
                                                "pe-datadirs: {}",
                                                preview.join(",")
                                            ));
                                        }
                                        for (name, rva, size) in &dd {
                                            if *rva == 0 || *size == 0 {
                                                continue;
                                            }
                                            let end = (*rva as u64).saturating_add(*size as u64);
                                            let in_section = pe.sections.iter().any(|s| {
                                                let span = std::cmp::max(s.virtual_size, s.raw_size)
                                                    as u64;
                                                let sec_start = s.virtual_address as u64;
                                                let sec_end = sec_start.saturating_add(span);
                                                (*rva as u64) >= sec_start && end <= sec_end
                                            });
                                            let in_image = end <= pe.size_of_image as u64;
                                            if matches!(
                                                name.as_str(),
                                                "import" | "export" | "basereloc" | "debug"
                                            ) && !in_section
                                                && !in_image
                                            {
                                                plan.notes.push(format!(
                                            "pe-datadir-warning: {name} rva=0x{rva:x} size=0x{size:x} outside-image"
                                        ));
                                            } else if matches!(
                                                name.as_str(),
                                                "import" | "export" | "basereloc" | "debug"
                                            ) && !in_section
                                                && in_image
                                            {
                                                plan.notes.push(format!(
                                            "pe-datadir-note: {name} rva=0x{rva:x} size=0x{size:x} header-range"
                                        ));
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    plan.notes.push(format!("pe-image: parse-failed ({e})"));
                                }
                            }
                            match parse_pe_imports(bytes, pe_off) {
                                Ok(pe_imports) => {
                                    plan.pe_import_count = pe_imports.len() as u32;
                                    if !pe_imports.is_empty() {
                                        let dlls: Vec<String> = {
                                            let mut v: Vec<String> =
                                                pe_imports.iter().map(|i| i.dll.clone()).collect();
                                            v.sort();
                                            v.dedup();
                                            v
                                        };
                                        plan.notes
                                            .push(format!("pe-import-dlls: {}", dlls.join(",")));
                                        let mut names = Vec::new();
                                        for imp in &pe_imports {
                                            if let Some(name) = &imp.name {
                                                names.push(format!("{}!{}", imp.dll, name));
                                            } else if let Some(ord) = imp.ordinal {
                                                names.push(format!("{}#{}", imp.dll, ord));
                                            } else {
                                                names.push(imp.dll.clone());
                                            }
                                        }
                                        let named =
                                            pe_imports.iter().filter(|i| i.name.is_some()).count();
                                        let ordinal = pe_imports
                                            .iter()
                                            .filter(|i| i.ordinal.is_some())
                                            .count();
                                        let dllonly = pe_imports
                                            .iter()
                                            .filter(|i| i.name.is_none() && i.ordinal.is_none())
                                            .count();
                                        plan.notes.push(format!(
                                            "pe-import-kinds: named={} ordinal={} dllonly={}",
                                            named, ordinal, dllonly
                                        ));
                                        names.sort();
                                        names.dedup();
                                        if !names.is_empty() && plan.imports.is_empty() {
                                            plan.imports = names.clone();
                                        }
                                        let preview: Vec<String> =
                                            names.iter().take(16).cloned().collect();
                                        plan.notes
                                            .push(format!("pe-imports: {}", preview.join(",")));
                                        if names.len() > 16 {
                                            plan.notes.push(format!(
                                                "pe-imports-truncated: {} more",
                                                names.len() - 16
                                            ));
                                        }
                                    }
                                }
                                Err(e) => {
                                    plan.notes.push(format!("pe-imports: parse-failed ({e})"));
                                }
                            }
                            match parse_pe_exports(bytes, pe_off) {
                                Ok(exports) => {
                                    plan.pe_export_count = exports.len() as u32;
                                    if !exports.is_empty() {
                                        let preview: Vec<String> = exports
                                            .iter()
                                            .take(16)
                                            .map(|e| format!("{}@{}", e.name, e.ordinal))
                                            .collect();
                                        plan.notes
                                            .push(format!("pe-exports: {}", preview.join(",")));
                                        if exports.len() > 16 {
                                            plan.notes.push(format!(
                                                "pe-exports-truncated: {} more",
                                                exports.len() - 16
                                            ));
                                        }
                                    }
                                }
                                Err(e) => {
                                    plan.notes.push(format!("pe-exports: parse-failed ({e})"));
                                }
                            }
                        }
                        Some(pe_off) => {
                            plan.notes.push(format!(
                                "pe-image: not-mapped (no PE magic at pe_data_offset 0x{pe_off:x})"
                            ));
                        }
                        None => {
                            plan.notes
                                .push("pe-image: not-mapped (no xex header)".into());
                        }
                    }
                    if plan.pe_format.is_some() {
                        plan.notes.push("pe-image: mapped".into());
                        plan.notes.push(format!(
                            "pe-summary: machine=0x{:x} subsys=0x{:x} sections={} imports={} exports={} relocs(rva=0x{:x},size=0x{:x})",
                            plan.pe_machine.unwrap_or(0),
                            plan.pe_subsystem.unwrap_or(0),
                            plan.pe_section_count,
                            plan.pe_import_count,
                            plan.pe_export_count,
                            plan.pe_reloc_rva,
                            plan.pe_reloc_size,
                        ));
                    } else if !plan.notes.iter().any(|n| n.starts_with("pe-image:")) {
                        plan.notes.push(
                            "pe-image: not-mapped (no plain PE at pe_data_offset or parse failed)"
                                .into(),
                        );
                    }
                    let stubs = plan.import_stub_resolutions();
                    let stub_known = stubs.iter().filter(|s| s.status == "stub").count();
                    let stub_unknown = stubs.iter().filter(|s| s.status != "stub").count();
                    if !stubs.is_empty() {
                        plan.notes.push(format!(
                            "import-stubs: known={} unknown={} (no-link)",
                            stub_known, stub_unknown
                        ));
                        for s in &stubs {
                            plan.notes.push(format!(
                                "import-stub: ordinal={} name={} status={} hash=0x{:08x}",
                                s.ordinal, s.name, s.status, s.name_hash
                            ));
                        }
                    }
                    plan.notes.push("Boot-Plan ohne Entschlüsselung: Imports/Segmente nur teilweise aus Header ableitbar".into());
                }
                Err(e) => {
                    plan.blockers.push("xex-index-parse-failed".into());
                    plan.notes.push(format!("XEX index parse failed: {e}"));
                }
            }
            plan.blockers.push("key-required".into());
            plan.blockers.push("encrypted-image-unavailable".into());
            if plan.entry.is_none() {
                plan.blockers.push("entry-unknown".into());
            }
            plan
        }
        PackageFormat::Xvc => {
            let mut plan = BootPlan {
                format: Some(format),
                requires_key: true,
                mount_plan: build_mount_plan(format, source_name),
                ..Default::default()
            };
            match parse_xvc_index(bytes) {
                Ok(idx) => {
                    plan.notes = idx.notes;
                }
                Err(e) => {
                    plan.blockers.push("xvc-index-parse-failed".into());
                    plan.notes.push(format!("XVC index parse failed: {e}"));
                }
            }
            plan.blockers.push("key-required".into());
            plan.blockers.push("container-not-verified".into());
            plan.notes
                .push("XVC Boot-Plan vorläufig (Container-Metadaten only)".into());
            plan
        }
    }
}

/// Best-effort XEX2-Header (read-only, ohne Entschlüsselung).
pub fn parse_xex2_header(bytes: &[u8]) -> Result<ImageSummary> {
    if bytes.get(0..4) != Some(b"XEX2") {
        return Err(Error::Parse("kein XEX2-Magic"));
    }
    let mut s = ImageSummary {
        image_type: Some("XEX2".into()),
        ..Default::default()
    };
    if let Some(flags) = read_u32_be(bytes, 0x04) {
        s.sections.push(format!("module_flags=0x{flags:08x}"));
    }
    if let Some(pe_off) = read_u32_be(bytes, 0x08) {
        s.sections.push(format!("pe_data_offset=0x{pe_off:x}"));
    }
    if let Some(sec_off) = read_u32_be(bytes, 0x10) {
        s.sections.push(format!("security_offset=0x{sec_off:x}"));
    }
    if let Some(count) = read_u32_be(bytes, 0x14) {
        s.sections.push(format!("header_count={count}"));
    }
    if let Some(sec_off) = read_u32_be(bytes, 0x10) {
        let so = sec_off as usize;
        if let Some(hs) = read_u32_be(bytes, so) {
            s.header_size = Some(hs);
        }
        if let Some(isz) = read_u32_be(bytes, so + 0x04) {
            s.image_size = Some(isz);
        }
    }
    if s.header_size.is_none() || s.image_size.is_none() {
        s.warnings
            .push("SecurityInfo unvollständig (benötigt vollständigen Header vom Nutzer)".into());
    }
    s.warnings
        .push("Keine Entschlüsselung/keine Keys gelesen; nur strukturelle Basisfelder".into());
    Ok(s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadSegment {
    pub vaddr: u64,
    pub file_offset: u64,
    pub file_size: u64,
    pub mem_size: u64,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadPlan {
    pub entry: Option<u64>,
    pub segments: Vec<LoadSegment>,
    pub notes: Vec<String>,
}

/// Minimaler ELF PT_LOAD-Parser (read-only).
pub fn parse_elf_load_plan(bytes: &[u8]) -> Result<LoadPlan> {
    if bytes.get(0..4) != Some(b"\x7fELF") {
        return Err(Error::Parse("kein ELF-Magic"));
    }
    let class = *bytes.get(4).ok_or(Error::Parse("ELF class fehlt"))?;
    let data = *bytes.get(5).ok_or(Error::Parse("ELF data fehlt"))?;
    if data != 1 {
        return Err(Error::Unsupported("nur little-endian ELF unterstützt"));
    }
    let mut plan = LoadPlan::default();
    match class {
        2 => {
            plan.entry = read_u64_le(bytes, 0x18);
            let phoff = read_u64_le(bytes, 0x20).unwrap_or(0) as usize;
            let phentsz = read_u16_le(bytes, 0x36).unwrap_or(0) as usize;
            let phnum = read_u16_le(bytes, 0x38).unwrap_or(0) as usize;
            for i in 0..phnum {
                let off = phoff + i * phentsz;
                let p_type = read_u32_le(bytes, off).unwrap_or(0);
                if p_type != 1 {
                    continue;
                } // PT_LOAD
                let p_flags = read_u32_le(bytes, off + 4).unwrap_or(0);
                let p_offset = read_u64_le(bytes, off + 8).unwrap_or(0);
                let p_vaddr = read_u64_le(bytes, off + 16).unwrap_or(0);
                let p_filesz = read_u64_le(bytes, off + 32).unwrap_or(0);
                let p_memsz = read_u64_le(bytes, off + 40).unwrap_or(0);
                plan.segments.push(LoadSegment {
                    vaddr: p_vaddr,
                    file_offset: p_offset,
                    file_size: p_filesz,
                    mem_size: p_memsz,
                    flags: p_flags,
                });
            }
        }
        1 => {
            plan.entry = read_u32_le(bytes, 0x18).map(|v| v as u64);
            let phoff = read_u32_le(bytes, 0x1C).unwrap_or(0) as usize;
            let phentsz = read_u16_le(bytes, 0x2A).unwrap_or(0) as usize;
            let phnum = read_u16_le(bytes, 0x2C).unwrap_or(0) as usize;
            for i in 0..phnum {
                let off = phoff + i * phentsz;
                let p_type = read_u32_le(bytes, off).unwrap_or(0);
                if p_type != 1 {
                    continue;
                }
                let p_flags = read_u32_le(bytes, off + 24).unwrap_or(0);
                let p_offset = read_u32_le(bytes, off + 4).unwrap_or(0) as u64;
                let p_vaddr = read_u32_le(bytes, off + 8).unwrap_or(0) as u64;
                let p_filesz = read_u32_le(bytes, off + 16).unwrap_or(0) as u64;
                let p_memsz = read_u32_le(bytes, off + 20).unwrap_or(0) as u64;
                plan.segments.push(LoadSegment {
                    vaddr: p_vaddr,
                    file_offset: p_offset,
                    file_size: p_filesz,
                    mem_size: p_memsz,
                    flags: p_flags,
                });
            }
        }
        _ => return Err(Error::Unsupported("unbekannte ELF class")),
    }
    if plan.segments.is_empty() {
        plan.notes.push("keine PT_LOAD-Segmente gefunden".into());
    }
    Ok(plan)
}

/// Minimaler ELF-Header-Parser (read-only).
pub fn parse_elf_header(bytes: &[u8]) -> Result<ImageSummary> {
    if bytes.get(0..4) != Some(b"\x7fELF") {
        return Err(Error::Parse("kein ELF-Magic"));
    }
    let class = *bytes.get(4).ok_or(Error::Parse("ELF class fehlt"))?;
    let data = *bytes.get(5).ok_or(Error::Parse("ELF data fehlt"))?;
    if data != 1 {
        return Err(Error::Unsupported("nur little-endian ELF unterstützt"));
    }
    let mut s = ImageSummary {
        image_type: Some("ELF".into()),
        ..Default::default()
    };
    match class {
        1 => {
            s.image_type = Some("ELF32".into());
            s.entry = read_u32_le(bytes, 0x18).map(|v| v as u64);
            let phoff = read_u32_le(bytes, 0x1C).unwrap_or(0) as usize;
            let shoff = read_u32_le(bytes, 0x20).unwrap_or(0) as usize;
            let phnum = read_u16_le(bytes, 0x2C).unwrap_or(0) as usize;
            let shnum = read_u16_le(bytes, 0x30).unwrap_or(0) as usize;
            s.sections
                .push(format!("program_headers={phnum}@0x{phoff:x}"));
            s.sections
                .push(format!("section_headers={shnum}@0x{shoff:x}"));
        }
        2 => {
            s.image_type = Some("ELF64".into());
            s.entry = read_u64_le(bytes, 0x18);
            let phoff = read_u64_le(bytes, 0x20).unwrap_or(0) as usize;
            let shoff = read_u64_le(bytes, 0x28).unwrap_or(0) as usize;
            let phnum = read_u16_le(bytes, 0x38).unwrap_or(0) as usize;
            let shnum = read_u16_le(bytes, 0x3C).unwrap_or(0) as usize;
            s.sections
                .push(format!("program_headers={phnum}@0x{phoff:x}"));
            s.sections
                .push(format!("section_headers={shnum}@0x{shoff:x}"));
        }
        _ => return Err(Error::Unsupported("unbekannte ELF class")),
    }
    Ok(s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub package: TitlePackage,
    pub header: HeaderInfo,
    pub summary: ImageSummary,
    pub index: ImageIndex,
    pub boot_plan: BootPlan,
}

fn json_str(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}
fn json_opt_u64(v: Option<u64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "null".into())
}
fn json_arr_str(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&json_str(it));
    }
    out.push(']');
    out
}

impl Inspection {
    pub fn to_json(&self) -> String {
        let fmt = format!("{:?}", self.package.format);
        let ks = format!("{:?}", self.package.key_source);
        let magic = self
            .header
            .magic
            .map(|m| format!("\"{:02x}{:02x}{:02x}{:02x}\"", m[0], m[1], m[2], m[3]))
            .unwrap_or_else(|| "null".into());
        let mut mounts = String::from("[");
        for (i, m) in self.boot_plan.mount_plan.mounts.iter().enumerate() {
            if i > 0 {
                mounts.push(',');
            }
            let blocked_reason = if m.requires_key {
                "key_required"
            } else {
                "none"
            };
            mounts.push_str(&format!("{{\"kind\":{},\"source\":{},\"target\":{},\"read_only\":{},\"requires_key\":{},\"blocked_reason\":{}}}",
                json_str(&m.kind), json_str(&m.source), json_str(&m.target), m.read_only, m.requires_key, json_str(blocked_reason)));
        }
        mounts.push(']');
        let mut segs = String::from("[");
        for (i, seg) in self.boot_plan.segments.iter().enumerate() {
            if i > 0 {
                segs.push(',');
            }
            segs.push_str(&format!(
                "{{\"vaddr\":{},\"file_offset\":{},\"file_size\":{},\"mem_size\":{},\"flags\":{}}}",
                seg.vaddr, seg.file_offset, seg.file_size, seg.mem_size, seg.flags
            ));
        }
        segs.push(']');
        let notes = json_arr_str(&self.boot_plan.notes);
        let blockers = json_arr_str(&self.boot_plan.blockers);
        let mount_notes = json_arr_str(&self.boot_plan.mount_plan.notes);
        let key_status = match self.package.key_source {
            KeySource::Missing => "missing",
            KeySource::UserProvided => "user_provided",
            KeySource::NotRequired => "not_required",
        };
        format!(
            "{{\"format\":{},\"key_source\":{},\"key_status\":{},\"size\":{},\"magic\":{},\"entry\":{},\"image_base\":{},\"image_size\":{},\"requires_key\":{},\"blockers\":{},\"segments\":{},\"mounts\":{},\"mount_notes\":{},\"notes\":{}}}",
            json_str(&fmt),
            json_str(&ks),
            json_str(key_status),
            self.package.size,
            magic,
            json_opt_u64(self.boot_plan.entry),
            json_opt_u64(self.boot_plan.image_base),
            json_opt_u64(self.boot_plan.image_size),
            self.boot_plan.requires_key,
            blockers,
            segs,
            mounts,
            mount_notes,
            notes
        )
    }
}

/// Ausführliche Inspektion für CLI/Diagnose (vollständiger Index + Boot-Plan).
pub fn inspect_full(path: &Path) -> Result<Inspection> {
    let metadata = std::fs::metadata(path).map_err(|_| Error::Io("Datei nicht lesbar"))?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let bytes = read_header_bytes(path, 64 * 1024).unwrap_or_default();
    let header = detect_format_from_magic(&bytes);
    let (format, mut key_source) = if let Some(fmt) = header.format {
        let ks = match fmt {
            PackageFormat::RawHomebrew => KeySource::NotRequired,
            PackageFormat::Xex | PackageFormat::Xvc => KeySource::Missing,
        };
        (fmt, ks)
    } else {
        detect_format_from_extension(ext)?
    };
    if matches!(format, PackageFormat::Xex | PackageFormat::Xvc) {
        let vault = KeyVault::from_env();
        if let Ok(KeyLocation::Path(_)) = vault.locate(format) {
            key_source = KeySource::UserProvided;
        }
    }
    let summary = match format {
        PackageFormat::Xex => parse_xex2_header(&bytes).unwrap_or_else(|e| ImageSummary {
            warnings: vec![format!("XEX-Parse: {e}")],
            ..Default::default()
        }),
        PackageFormat::RawHomebrew => parse_elf_header(&bytes).unwrap_or_else(|e| ImageSummary {
            warnings: vec![format!("ELF-Parse: {e}")],
            ..Default::default()
        }),
        PackageFormat::Xvc => ImageSummary {
            image_type: Some("XVC".into()),
            warnings: vec![
                "XVC-Parsing noch nicht verifiziert; nur Magic/Container-Metadaten".into(),
            ],
            ..Default::default()
        },
    };
    let index = match format {
        PackageFormat::Xex => parse_xex2_index(&bytes)
            .map(ImageIndex::Xex2)
            .unwrap_or(ImageIndex::Unknown),
        PackageFormat::Xvc => parse_xvc_index(&bytes)
            .map(ImageIndex::Xvc)
            .unwrap_or(ImageIndex::Unknown),
        PackageFormat::RawHomebrew => ImageIndex::Elf {
            summary: summary.clone(),
        },
    };
    let source_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("<image>");
    let boot_plan = build_boot_plan(format, &bytes, source_name);
    Ok(Inspection {
        package: TitlePackage {
            format,
            key_source,
            size: metadata.len(),
        },
        header,
        summary,
        index,
        boot_plan,
    })
}

/// Ausführliche Inspektion für CLI/Diagnose.
pub fn inspect_detailed(path: &Path) -> Result<(TitlePackage, HeaderInfo, ImageSummary)> {
    let i = inspect_full(path)?;
    Ok((i.package, i.header, i.summary))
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

    #[test]
    fn magic_erkennt_xex2_und_elf() {
        let xex = detect_format_from_magic(b"XEX2xxxx");
        assert_eq!(xex.format, Some(PackageFormat::Xex));
        assert_eq!(xex.magic, Some(*b"XEX2"));
        let elf = detect_format_from_magic(b"\x7fELFxxxx");
        assert_eq!(elf.format, Some(PackageFormat::RawHomebrew));
        let unk = detect_format_from_magic(b"????");
        assert_eq!(unk.format, None);
    }

    #[test]
    fn inspect_nutzt_magic_ohne_endung() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("bruh_magic_{nanos}.bin"));
        fs::write(&path, b"XEX2\0\0\0\0").unwrap();
        let (pkg, hdr, _summary) = inspect_detailed(&path).unwrap();
        assert_eq!(pkg.format, PackageFormat::Xex);
        assert_eq!(hdr.magic, Some(*b"XEX2"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn env_key_provider_meldet_nur_pfad() {
        let p = EnvKeyProvider {
            xex_key_path: Some(PathBuf::from("C:/keys/xex.key")),
            xvc_key_path: None,
        };
        assert_eq!(
            p.locate(PackageFormat::Xex).unwrap(),
            KeyLocation::Path(PathBuf::from("C:/keys/xex.key"))
        );
        assert_eq!(p.locate(PackageFormat::Xvc).unwrap(), KeyLocation::Missing);
    }

    #[test]
    fn xex2_index_parst_optionale_header_und_bootplan() {
        let mut buf = vec![0u8; 0x200];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x04..0x08].copy_from_slice(&1u32.to_be_bytes());
        buf[0x08..0x0C].copy_from_slice(&0x2000u32.to_be_bytes());
        buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
        buf[0x14..0x18].copy_from_slice(&2u32.to_be_bytes()); // opt count
        let k1 = (0x0101u32 << 8) | 0x01;
        buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0x90000000u32.to_be_bytes());
        let k2 = (0x0102u32 << 8) | 0x01;
        buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        buf[0x24..0x28].copy_from_slice(&0x82000000u32.to_be_bytes());
        buf[0x80..0x84].copy_from_slice(&0x1000u32.to_be_bytes());
        buf[0x84..0x88].copy_from_slice(&0x20000u32.to_be_bytes());

        let idx = parse_xex2_index(&buf).unwrap();
        assert_eq!(idx.header.as_ref().unwrap().optional_header_count, 2);
        assert_eq!(idx.security.as_ref().unwrap().image_size, Some(0x20000));
        assert_eq!(idx.optional_headers.len(), 2);
        assert_eq!(idx.optional_headers[0].id, 0x0101);

        let plan = build_boot_plan(PackageFormat::Xex, &buf, "sample.xex");
        assert!(plan.requires_key);
        assert_eq!(plan.entry, Some(0x90000000));
        assert_eq!(plan.image_base, Some(0x82000000));
        assert_eq!(plan.image_size, Some(0x20000));
    }

    #[test]
    fn xvc_index_erkennt_magic_und_felder() {
        let mut buf = vec![0u8; 32];
        buf[0..4].copy_from_slice(b"XVCP");
        buf[0x04..0x08].copy_from_slice(&0x11223344u32.to_be_bytes());
        let idx = parse_xvc_index(&buf).unwrap();
        assert_eq!(idx.magic, Some(*b"XVCP"));
        assert!(
            idx.recognized_fields
                .iter()
                .any(|s| s.contains("hdr_u32@0x04"))
        );
    }

    #[test]
    fn key_vault_audit_redacted_und_kein_inhalt() {
        let vault = KeyVault::with_paths(Some(PathBuf::from("C:/secret/xex.key")), None);
        let events = vault.audit_all();
        assert_eq!(events[0].purpose, "xex-decrypt");
        assert_eq!(events[0].status, "configured-but-unreadable");
        assert_eq!(events[0].path_redacted, "<redacted>/xex.key");
        assert_eq!(events[1].status, "missing");
    }

    #[test]
    fn xex2_index_haertet_bounds_und_zaehlt_warnungen() {
        let mut buf = vec![0u8; 0x60];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x40u32.to_be_bytes()); // security_offset
        buf[0x14..0x18].copy_from_slice(&3u32.to_be_bytes()); // opt count
        // entry 1: kind=1 value
        let k1 = (0x0101u32 << 8) | 0x01;
        buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0x1111u32.to_be_bytes());
        // entry 2: data pointer out of bounds
        let k2 = (0x0103u32 << 8) | 0x00;
        buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        buf[0x24..0x28].copy_from_slice(&0xFFFFu32.to_be_bytes());
        // entry 3: truncated (declared but dir cut by file? here fits)
        let k3 = (0x00FFu32 << 8) | 0x01;
        buf[0x28..0x2C].copy_from_slice(&k3.to_be_bytes());
        buf[0x2C..0x30].copy_from_slice(&0x2222u32.to_be_bytes());
        // security info
        buf[0x40..0x44].copy_from_slice(&0x100u32.to_be_bytes()); // header_size
        buf[0x44..0x48].copy_from_slice(&0x80u32.to_be_bytes()); // image_size < header_size => warning

        let idx = parse_xex2_index(&buf).unwrap();
        assert_eq!(idx.optional_headers.len(), 3);
        assert!(
            idx.warnings
                .iter()
                .any(|w| w.contains("image_size < header_size"))
        );
        assert!(
            idx.warnings
                .iter()
                .any(|w| w.contains("optional header id=0x0103 zeigt ausserhalb"))
        );
    }

    #[test]
    fn xex2_index_begrenzt_absurde_optional_count() {
        let mut buf = vec![0u8; 0x40];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x30u32.to_be_bytes());
        buf[0x14..0x18].copy_from_slice(&5000u32.to_be_bytes()); // absurd
        let idx = parse_xex2_index(&buf).unwrap();
        assert!(
            idx.warnings
                .iter()
                .any(|w| w.contains("optional_header_count zu gross"))
        );
        assert!(idx.optional_headers.len() <= 4096);
    }

    #[test]
    fn xvc_index_sammelt_raw_header_und_warnungen() {
        let mut buf = vec![0u8; 0x80];
        buf[0..4].copy_from_slice(b"XVD0");
        buf[0x04..0x08].copy_from_slice(&0x01020304u32.to_be_bytes());
        buf[0x08..0x0C].copy_from_slice(&0x11223344u32.to_be_bytes());
        let idx = parse_xvc_index(&buf).unwrap();
        assert_eq!(idx.magic, Some(*b"XVD0"));
        assert_eq!(idx.file_size, 0x80);
        assert!(
            idx.raw_header_u32
                .iter()
                .any(|(o, v)| *o == 0x04 && *v == 0x01020304)
        );
        assert!(idx.warnings.iter().any(|w| w.contains("sehr klein")));
        assert!(idx.regions.is_empty());
        assert!(
            idx.notes
                .iter()
                .any(|n| n.contains("Keine Entschluesselung"))
        );
    }

    #[test]
    fn xvc_index_lehnt_unbekannte_magic_ab() {
        let buf = b"NOPE0000";
        let err = parse_xvc_index(buf).unwrap_err();
        assert_eq!(err, Error::Parse("kein XVC/XVD-Magic"));
    }

    #[test]
    fn xex2_index_extrahiert_import_namenskandidaten_stub() {
        let mut buf = vec![0u8; 0x120];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
        buf[0x14..0x18].copy_from_slice(&1u32.to_be_bytes()); // opt count
        // import_libraries id=0x0103, kind 0x00 (data pointer)
        let k = (0x0103u32 << 8) | 0x00;
        buf[0x18..0x1C].copy_from_slice(&k.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0xA0u32.to_be_bytes()); // data offset
        // data block at 0xA0: size + fake strings
        buf[0xA0..0xA4].copy_from_slice(&0x40u32.to_be_bytes());
        buf[0xA4..0xB4].copy_from_slice(b"xboxkrnl.exe\0\0\0\0");
        buf[0xB4..0xC4].copy_from_slice(b"amuser32.dll\0\0\0\0");
        // security
        buf[0x80..0x84].copy_from_slice(&0x100u32.to_be_bytes());
        buf[0x84..0x88].copy_from_slice(&0x200u32.to_be_bytes());

        let idx = parse_xex2_index(&buf).unwrap();
        assert!(idx.imports.iter().any(|s| s.contains("xboxkrnl")));
        assert!(
            idx.optional_headers[0]
                .annotation
                .contains("name_candidates=")
        );

        let plan = build_boot_plan(PackageFormat::Xex, &buf, "sample.xex");
        assert!(plan.imports.iter().any(|s| s.contains("xboxkrnl")));
    }

    #[test]
    fn load_unencrypted_xex2_poc_liefert_image_und_entry() {
        let mut buf = vec![0u8; 0x120];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
        buf[0x14..0x18].copy_from_slice(&2u32.to_be_bytes()); // opt count
        let k1 = (0x0101u32 << 8) | 0x01; // entry
        buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0x00001000u32.to_be_bytes());
        let k2 = (0x0102u32 << 8) | 0x01; // image_base
        buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        buf[0x24..0x28].copy_from_slice(&0x00100000u32.to_be_bytes());
        // security
        buf[0x80..0x84].copy_from_slice(&0x100u32.to_be_bytes()); // header_size
        buf[0x84..0x88].copy_from_slice(&0x120u32.to_be_bytes()); // image_size
        buf[0x100..0x104].copy_from_slice(&[0xC3, 0x90, 0x90, 0x90]); // payload bytes

        let img = load_unencrypted_xex2_poc(&buf).unwrap();
        assert_eq!(img.entry, 0x0000_1000);
        assert_eq!(img.image_base, 0x0010_0000);
        assert_eq!(img.load_addr, 0x0010_0000);
        assert_eq!(img.image.len(), 0x120);
        assert_eq!(&img.image[0x100..0x104], &[0xC3, 0x90, 0x90, 0x90]);
    }

    #[test]
    fn load_unencrypted_xex2_poc_lehnt_unvollstaendige_daten_ab() {
        let mut buf = vec![0u8; 0x90];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
        buf[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
        let k1 = (0x0101u32 << 8) | 0x01;
        buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0x1000u32.to_be_bytes());
        let k2 = (0x0102u32 << 8) | 0x01;
        buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        buf[0x24..0x28].copy_from_slice(&0x2000u32.to_be_bytes());
        buf[0x80..0x84].copy_from_slice(&0x100u32.to_be_bytes());
        buf[0x84..0x88].copy_from_slice(&0x200u32.to_be_bytes()); // > file
        let err = load_unencrypted_xex2_poc(&buf).unwrap_err();
        assert_eq!(err, Error::Parse("XEX2 image_size ausserhalb der Datei"));
    }

    #[test]
    fn xex2_poc_mapping_nutzt_image_base_wenn_im_ram() {
        let img = Xex2LoadImage {
            entry: 0x1200,
            image_base: 0x1000,
            load_addr: 0x1000,
            image: vec![0u8; 0x300],
            pe_reloc_rva: 0,
            pe_reloc_size: 0,
            pe_format: None,
            pe_imports: Vec::new(),
            pe_exports: Vec::new(),
        };
        let (load, entry) = plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
        assert_eq!(load, 0x1000);
        assert_eq!(entry, 0x1200);
    }

    #[test]
    fn xex2_poc_mapping_faellt_auf_fallback_zurueck() {
        let img = Xex2LoadImage {
            entry: 0x0010_0080,
            image_base: 0x0010_0000,
            load_addr: 0x0010_0000,
            image: vec![0u8; 0x100],
            pe_reloc_rva: 0,
            pe_reloc_size: 0,
            pe_format: None,
            pe_imports: Vec::new(),
            pe_exports: Vec::new(),
        };
        let (load, entry) = plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
        assert_eq!(load, 0x7000);
        assert_eq!(entry, 0x7080);
    }

    #[test]
    fn xex2_poc_mapping_lehnt_entry_ausserhalb_ab() {
        let img = Xex2LoadImage {
            entry: 0x2000,
            image_base: 0x1000,
            load_addr: 0x1000,
            image: vec![0u8; 0x100],
            pe_reloc_rva: 0,
            pe_reloc_size: 0,
            pe_format: None,
            pe_imports: Vec::new(),
            pe_exports: Vec::new(),
        };
        let err = plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap_err();
        assert_eq!(
            err,
            Error::Parse("XEX2 entry ausserhalb des geladenen Images")
        );
    }

    fn make_min_pe32_x64(image_base: u32, entry_rva: u32, text_bytes: &[u8]) -> Vec<u8> {
        // Minimal PE32 with one .text section. raw_ptr values are relative to PE start.
        let mut pe = vec![0u8; 0x400];
        pe[0..4].copy_from_slice(b"PE\0\0");
        // COFF
        pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes()); // machine i386
        pe[6..8].copy_from_slice(&1u16.to_le_bytes()); // sections
        pe[20..22].copy_from_slice(&224u16.to_le_bytes()); // optional header size
        pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes()); // characteristics
        // Optional header PE32
        let opt = 24;
        pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        pe[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
        pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
        pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // section align
        pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // file align
        pe[opt + 56..opt + 60].copy_from_slice(&0x2000u32.to_le_bytes()); // size_of_image
        pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes()); // size_of_headers
        // Section .text at opt+224
        let sh = opt + 224;
        pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
        pe[sh + 8..sh + 12].copy_from_slice(&(text_bytes.len() as u32).to_le_bytes()); // virtual size
        pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // va
        pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes()); // raw size
        pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes()); // raw ptr (relative to PE start)
        let dst = 0x200usize;
        pe[dst..dst + text_bytes.len()].copy_from_slice(text_bytes);
        pe
    }

    #[test]
    fn load_unencrypted_xex2_poc_maps_plain_pe_sections() {
        // Payload: mov al,'P'; out 0xE9,al; hlt
        let payload: &[u8] = &[0xB0, b'P', 0xE6, 0xE9, 0xF4];
        let pe = make_min_pe32_x64(0x0040_0000, 0x1000, payload);
        // Build an XEX2 container with pe_data_offset pointing at appended PE.
        let pe_off: u32 = 0x200;
        let mut buf = vec![0u8; pe_off as usize + pe.len()];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
        buf[0x14..0x18].copy_from_slice(&2u32.to_be_bytes()); // optional_header_count
        buf[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes()); // pe_data_offset
        let k1 = (0x0101u32 << 8) | 0x01; // entry_point
        buf[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        buf[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
        let k2 = (0x0102u32 << 8) | 0x01; // image_base
        buf[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        buf[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
        // security
        buf[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
        buf[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
        buf[pe_off as usize..].copy_from_slice(&pe);
        let img = load_unencrypted_xex2_poc(&buf).unwrap();
        assert_eq!(img.image_base, 0x0040_0000);
        assert_eq!(img.entry, 0x0040_1000);
        assert!(img.image.len() >= 0x1000 + payload.len());
        assert_eq!(&img.image[0x1000..0x1000 + payload.len()], payload);
    }

    #[test]
    fn resolve_import_stubs_classifies_known_and_unknown() {
        let imports = vec![
            "xboxkrnl.exe".to_string(),
            "xam.xex".to_string(),
            "custom.dll".to_string(),
        ];
        let res = resolve_import_stubs(&imports);
        assert_eq!(res.len(), 3);
        assert_eq!(res[0].status, "stub");
        assert_eq!(res[1].status, "stub");
        assert_eq!(res[2].status, "unknown");
        assert!(res[0].name.contains("xboxkrnl"));
    }

    #[test]
    fn pe_base_reloc_highlow_patches_image() {
        // PE32 with one DWORD at RVA 0x1000 pointing to image_base+0x1000.
        // .reloc points to that DWORD (HIGHLOW).
        let image_base: u32 = 0x0040_0000;
        let mut pe = vec![0u8; 0x600];
        pe[0..4].copy_from_slice(b"PE\0\0");
        pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes()); // i386
        pe[6..8].copy_from_slice(&2u16.to_le_bytes()); // 2 sections
        pe[20..22].copy_from_slice(&224u16.to_le_bytes());
        pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
        let opt = 24;
        pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // entry rva
        pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
        pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // section align
        pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // file align
        pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes()); // size_of_image
        pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes()); // headers size
        // data dir 5 (base reloc) at opt+96 + 5*8
        let dd5 = opt + 96 + 5 * 8;
        pe[dd5..dd5 + 4].copy_from_slice(&0x2000u32.to_le_bytes()); // reloc rva
        pe[dd5 + 4..dd5 + 8].copy_from_slice(&0x0Cu32.to_le_bytes()); // reloc size

        // .text section
        let sh = opt + 224;
        pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
        pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
        pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // va
        pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes()); // raw size
        pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes()); // raw ptr
        // .reloc section
        let sh2 = sh + 40;
        pe[sh2..sh2 + 8].copy_from_slice(b".reloc\0\0");
        pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
        pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes()); // va
        pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes()); // raw size
        pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x400u32.to_le_bytes()); // raw ptr

        // .text contains pointer at RVA 0x1000
        let text_off = 0x200usize;
        let ptr = (image_base as u32 + 0x1000).to_le_bytes();
        pe[text_off..text_off + 4].copy_from_slice(&ptr);

        // .reloc block: page RVA 0x1000, block size 0x0C, one HIGHLOW entry for offset 0x000
        let reloc_off = 0x400usize;
        pe[reloc_off..reloc_off + 4].copy_from_slice(&0x1000u32.to_le_bytes());
        pe[reloc_off + 4..reloc_off + 8].copy_from_slice(&0x0Cu32.to_le_bytes());
        let entry: u16 = (3u16 << 12) | 0x000; // HIGHLOW, offset 0
        pe[reloc_off + 8..reloc_off + 10].copy_from_slice(&entry.to_le_bytes());
        // padding entry ABSOLUTE
        pe[reloc_off + 10..reloc_off + 12].copy_from_slice(&0u16.to_le_bytes());

        // wrap in XEX2
        let pe_off: u32 = 0x200;
        let mut xex = vec![0u8; pe_off as usize + pe.len()];
        xex[0..4].copy_from_slice(b"XEX2");
        xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
        xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
        xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
        let k1 = (0x0101u32 << 8) | 0x01;
        xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
        xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
        let k2 = (0x0102u32 << 8) | 0x01;
        xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
        xex[0x24..0x28].copy_from_slice(&image_base.to_be_bytes());
        xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
        xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
        xex[pe_off as usize..].copy_from_slice(&pe);

        let img = load_unencrypted_xex2_poc(&xex).unwrap();
        let (patched, count) = relocate_xex2_poc_image(&img, 0x0050_0000).unwrap();
        assert_eq!(count, 1);
        let v = u32::from_le_bytes(patched[0x1000..0x1004].try_into().unwrap());
        assert_eq!(v, 0x0050_1000);
    }

    #[test]
    fn build_import_thunk_stub_table_is_deterministic() {
        let imports = vec![
            "xboxkrnl.exe".to_string(),
            "xam.xex".to_string(),
            "foo.dll".to_string(),
        ];
        let t = build_import_thunk_stub_table(&imports, 0xFFFF_0000, 0x10);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].import_index, 0);
        assert_eq!(t[0].status, "stub");
        assert_eq!(t[0].stub_addr, 0xFFFF_0000);
        assert_eq!(t[1].stub_addr, 0xFFFF_0010);
        assert_eq!(t[2].status, "unknown");
        assert_eq!(t[2].stub_addr, 0xFFFF_0020);
    }
}

#[test]
fn parse_pe_import_names_reads_dll_names() {
    // Minimal PE32 with .rdata containing one import descriptor pointing to "xboxkrnl.exe"
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x400];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes()); // 1 section
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // section align
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // file align
    pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes()); // size_of_image
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes()); // headers size
    // data dir 1 (import) at opt+96 + 1*8
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes()); // import rva
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x28u32.to_le_bytes());
    // section .rdata at VA 0x2000 raw 0x200
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    // rdata: import descriptor (20 bytes) + zero descriptor + dll name
    let r = 0x200usize;
    // descriptor: OriginalFirstThunk=0, TimeDateStamp=0, ForwarderChain=0, NameRVA=0x2028, FirstThunk=0
    pe[r + 12..r + 16].copy_from_slice(&0x2028u32.to_le_bytes());
    // second descriptor all zero (terminator) already
    let name_off = r + 0x28;
    let name = b"xboxkrnl.exe\0";
    pe[name_off..name_off + name.len()].copy_from_slice(name);

    let imports = parse_pe_imports(&pe, 0).unwrap();
    let mut names: Vec<String> = imports.into_iter().map(|i| i.dll).collect();
    names.sort();
    names.dedup();
    assert_eq!(names, vec!["xboxkrnl.exe".to_string()]);
}

#[test]
fn boot_plan_plain_pe_xex2_reports_import_names_and_ordinals() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // entry rva
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x400u32.to_le_bytes());
    let r = 0x400usize;
    // descriptor: OFT=0x2040, NameRVA=0x2060
    pe[r..r + 4].copy_from_slice(&0x2040u32.to_le_bytes());
    pe[r + 12..r + 16].copy_from_slice(&0x2060u32.to_le_bytes());
    // OFT entries: hint/name RVA 0x2080, ordinal 0x80000005, 0
    pe[r + 0x40..r + 0x44].copy_from_slice(&0x2080u32.to_le_bytes());
    pe[r + 0x44..r + 0x48].copy_from_slice(&0x8000_0005u32.to_le_bytes());
    let dll = b"xam.xex\0";
    pe[r + 0x60..r + 0x60 + dll.len()].copy_from_slice(dll);
    pe[r + 0x80..r + 0x82].copy_from_slice(&0u16.to_le_bytes());
    let fnn = b"XamInputGetState\0";
    pe[r + 0x82..r + 0x82 + fnn.len()].copy_from_slice(fnn);

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes()); // pe_data_offset
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(plan.imports.iter().any(|s| s == "xam.xex!XamInputGetState"));
    assert!(plan.imports.iter().any(|s| s == "xam.xex#5"));
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-import-dlls: xam.xex"))
    );
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-imports:") && n.contains("XamInputGetState"))
    );
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-import-kinds: named=1 ordinal=1 dllonly=0"))
    );
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-section[0]:") && n.contains("flags="))
    );
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-datadirs:") && n.contains("import@"))
    );
    assert!(plan.notes.iter().any(|n| n.contains("pe-header: machine=")));
    assert!(
        plan.notes.iter().any(|n| n.contains("pe-summary:")
            && n.contains("imports=2")
            && n.contains("exports=0"))
    );
    assert_eq!(plan.pe_machine, Some(0x014c));
    assert_eq!(plan.pe_import_count, 2);
    assert_eq!(plan.pe_export_count, 0);
    assert!(plan.notes.iter().any(|n| n == "pe-image: mapped"));
}

#[test]
fn parse_pe_exports_reads_names() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    // export dir (data dir 0) at RVA 0x2000
    let dd0 = opt + 96;
    pe[dd0..dd0 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd0 + 4..dd0 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x400u32.to_le_bytes());
    let r = 0x400usize;
    // export directory
    pe[r + 16..r + 20].copy_from_slice(&1u32.to_le_bytes()); // ordinal base
    pe[r + 20..r + 24].copy_from_slice(&1u32.to_le_bytes()); // number of functions
    pe[r + 24..r + 28].copy_from_slice(&2u32.to_le_bytes()); // number of names
    pe[r + 28..r + 32].copy_from_slice(&0x2100u32.to_le_bytes()); // addr of functions
    pe[r + 32..r + 36].copy_from_slice(&0x2104u32.to_le_bytes()); // addr of names
    pe[r + 36..r + 40].copy_from_slice(&0x210Cu32.to_le_bytes()); // addr of name ordinals
    // functions table (1 entry)
    pe[r + 0x100..r + 0x104].copy_from_slice(&0x1111u32.to_le_bytes());
    // names RVA table (2 entries)
    pe[r + 0x104..r + 0x108].copy_from_slice(&0x2120u32.to_le_bytes());
    pe[r + 0x108..r + 0x10C].copy_from_slice(&0x2130u32.to_le_bytes());
    // ordinals table
    pe[r + 0x10C..r + 0x10E].copy_from_slice(&0u16.to_le_bytes());
    pe[r + 0x10E..r + 0x110].copy_from_slice(&0u16.to_le_bytes());
    // names
    let n1 = b"DoThing\0";
    pe[r + 0x120..r + 0x120 + n1.len()].copy_from_slice(n1);
    let n2 = b"AddThing\0";
    pe[r + 0x130..r + 0x130 + n2.len()].copy_from_slice(n2);

    let exports = parse_pe_exports(&pe, 0).unwrap();
    assert_eq!(exports.len(), 2);
    assert_eq!(exports[0].name, "AddThing");
    assert_eq!(exports[1].name, "DoThing");
    assert_eq!(exports[0].ordinal, 1);

    // same PE wrapped in synthetic XEX2 should surface export notes in boot plan
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);
    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-exports:") && n.contains("AddThing@1"))
    );
}

#[test]
fn parse_pe_imports_reads_names_and_ordinals() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x400u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x400u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x400u32.to_le_bytes());
    let r = 0x400usize;
    // descriptor: OFT=0x2040, NameRVA=0x2060, FT=0
    pe[r..r + 4].copy_from_slice(&0x2040u32.to_le_bytes());
    pe[r + 12..r + 16].copy_from_slice(&0x2060u32.to_le_bytes());
    // OFT entries at 0x2040: hint/name RVA 0x2080, ordinal 0x80000005, 0
    pe[r + 0x40..r + 0x44].copy_from_slice(&0x2080u32.to_le_bytes());
    pe[r + 0x44..r + 0x48].copy_from_slice(&0x8000_0005u32.to_le_bytes());
    // DLL name at 0x2060
    let dll = b"xam.xex\0";
    pe[r + 0x60..r + 0x60 + dll.len()].copy_from_slice(dll);
    // hint/name at 0x2080
    pe[r + 0x80..r + 0x82].copy_from_slice(&0u16.to_le_bytes());
    let fnn = b"XamInputGetState\0";
    pe[r + 0x82..r + 0x82 + fnn.len()].copy_from_slice(fnn);

    let imports = parse_pe_imports(&pe, 0).unwrap();
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].dll, "xam.xex");
    assert_eq!(imports[0].name.as_deref(), Some("XamInputGetState"));
    assert_eq!(imports[1].ordinal, Some(5));
}

#[test]
fn boot_plan_plain_pe_xex2_reports_parse_failure_note() {
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; 0x240];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    // PE magic present but header is invalid/truncated
    xex[pe_off as usize..pe_off as usize + 4].copy_from_slice(b"PE\0\0");

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-image: parse-failed"))
    );
    assert!(
        !plan
            .notes
            .iter()
            .any(|n| n == "pe-image: not-mapped (no plain PE at pe_data_offset or parse failed)")
    );
}

#[test]
fn boot_plan_plain_pe_xex2_reports_export_parse_failure_note() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x220]; // truncated: export dir will be out of bounds
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    // export dir (data dir 0) points into .rdata but file is truncated
    let dd0 = opt + 96;
    pe[dd0..dd0 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd0 + 4..dd0 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes()); // raw_size
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes()); // raw_ptr

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(plan.notes.iter().any(|n| n == "pe-image: mapped"));
    assert!(plan.notes.iter().any(|n| n.contains("pe-summary:")));
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-exports: parse-failed"))
    );
}
#[test]
fn boot_plan_plain_pe_xex2_reports_not_mapped_when_pe_data_offset_is_zero() {
    let mut xex = vec![0u8; 0x240];
    xex[0..4].copy_from_slice(b"XEX2");
    // pe_data_offset at 0x08 left as 0
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        plan.notes
            .iter()
            .any(|n| n == "pe-image: not-mapped (pe_data_offset is zero)")
    );
    assert!(!plan.notes.iter().any(|n| n.contains("pe-summary:")));
}

#[test]
fn boot_plan_plain_pe_xex2_reports_not_mapped_when_pe_offset_out_of_range() {
    let pe_off: u32 = 0xFFFF_F000;
    let mut xex = vec![0u8; 0x240];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        plan.notes
            .iter()
            .any(|n| n == "pe-image: not-mapped (no PE magic at pe_data_offset 0xfffff000)")
    );
    assert!(!plan.notes.iter().any(|n| n.contains("pe-summary:")));
}

#[test]
fn boot_plan_plain_pe_xex2_reports_not_mapped_when_no_pe_magic() {
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; 0x240];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    // no PE\0\0 at pe_data_offset
    xex[pe_off as usize..pe_off as usize + 4].copy_from_slice(b"NOPE");

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        plan.notes
            .iter()
            .any(|n| n == "pe-image: not-mapped (no PE magic at pe_data_offset 0x200)")
    );
    assert!(
        !plan
            .notes
            .iter()
            .any(|n| n.contains("pe-image: parse-failed"))
    );
    assert!(!plan.notes.iter().any(|n| n.contains("pe-summary:")));
}

#[test]
fn boot_plan_plain_pe_xex2_mapped_minimal_pe_reports_summary_no_parse_failed() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x240];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x100u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 36..sh + 40].copy_from_slice(&0x6000_0020u32.to_le_bytes());
    pe[0x200..0x206].copy_from_slice(&[0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3]);

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(plan.notes.iter().any(|n| n == "pe-image: mapped"));
    assert!(plan.notes.iter().any(|n| n.contains("pe-summary:")));
    assert!(!plan.notes.iter().any(|n| n.contains("parse-failed")));
}

#[test]
fn boot_plan_plain_pe_xex2_reports_import_parse_failure_note() {
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x210]; // truncated: import descriptor will be out of bounds
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    // import dir (data dir 1) points into .rdata but descriptor is truncated
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x28u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".rdata\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let plan = build_boot_plan(PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(plan.notes.iter().any(|n| n == "pe-image: mapped"));
    assert!(plan.notes.iter().any(|n| n.contains("pe-summary:")));
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("pe-imports: parse-failed"))
    );
}
