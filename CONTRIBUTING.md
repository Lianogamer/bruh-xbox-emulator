# Contributing to Bruh

## Grundregeln

- Keine Firmware-, Key- oder Spieldateien committen. Nutzer stellen eigene Dumps/Keys lokal bereit.
- Keine DRM-Umgehung als Projektziel. Loader/Key-Handling nur für nutzerbereitgestellte Inhalte.
- Änderungen klein, testbar und nachvollziehbar halten.

## Vor dem PR / Push

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace -- -D warnings
```

## Code-Stil

- Rust-Standardformat (`rustfmt`).
- Keine unnötigen Abhängigkeiten; neue Crates nur mit Begründung.
- Unsicherer Code nur wenn nötig, knapp und dokumentiert.

## Tests

- Unit-Tests für Parser/Decoder/Bus/Syscall-Verhalten.
- Golden-/Trace-Tests für reproduzierbare CPU/GPU/Boot-Pfade.
- WHPX-Golden-Tests sind auf Windows/WHPX-Hosts auszuführen (`--ignored`).

## Recht / Lizenzen

- Projektlizenz: Apache-2.0 (`LICENSE`).
- Drittanbieter-Code nur mit kompatibler Lizenz und Eintrag in `THIRD_PARTY.md`.
- Keine kopierten geschützten Assets/Binaries.
