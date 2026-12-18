# Bruh

Codename für einen systemnahen Xbox-One/Series-Emulator in Rust.

> **Status: Phase 1 POC abgeschlossen, Phase 2 gestartet.** Noch kein kommerzielles Spiel läuft.
> Ziel ist Voll-Emulation (Hypervisor, Kernel, CPU, GPU, Audio, Devices) — kein HLE-Demo.
> Siehe [`docs/plan.md`](docs/plan.md).

## Schnellstart

```powershell
cargo test --workspace --offline
cargo run -p bruh -- profiles
cargo run -p bruh -- inspect <datei.xex>
cargo run -p bruh -- titles
cargo run -p bruh -- smoke   # WHPX, Windows + Hypervisor Platform erforderlich
cargo run -p bruh -- trace   # JSONL-Trace
```

## Was aktuell funktioniert (POC)

- WHPX-Backend (Windows): Partition + 1 vCPU + 64 KiB RAM, dynamisches Laden von `winhvplatform.dll`
- Flat-32- und Long-Mode-Gäste (Paging/Identity-Map)
- MMIO-Write-Exit, IO-Port-Write/Read-Dispatch, HLT
- Gast-seitiger Framebuffer (32x32 RGBA) + MMIO-Present + PPM-Dump
- Debugcall-Konvention für eigene Gäste: `OUT 0xFD, AL`
- Raw-Mode + `Machine`/`Bus`-Dispatch (Device-seitige Behandlung, RIP-Advance)
- JSONL-Trace, Register-Snapshot, gdbstub-RSP-Skeleton

## Struktur

```text
apps/bruh             CLI
crates/bruh-core      Adressen, Bus/Devices, Memory, Profile, Fehlertypen
crates/bruh-cpu       Backend-Trait, WHPX-Backend, Machine, Trace, gdbstub-Skeleton
crates/bruh-hv        Hypercall-/Syscall-Modell (IDs pending Research)
crates/bruh-gpu       PM4-Grundlagen + Software-Framebuffer/PPM
crates/bruh-loader    Package-Erkennung (XEX/XVC/Homebrew)
crates/bruh-compat    Kompatibilitätsdatenbank (TSV + SQLite-Schema)
compat/               Schema und Beispieldaten
docs/plan.md          Meilensteinplan
docs/research.md      Verifizierte Findings & offene Fragen
```

## Grundregeln

- Firmware, Keys und Spiele stammen **ausschließlich** vom Nutzer. Keine solchen Dateien im Repo.
- Kein Xbox-Live, kein DRM-Umgehungsziel, kein Phone-Home.
- Alles, was nicht verifiziert ist, wird in `docs/research.md` als Hypothese geführt.

## Lizenz

Apache-2.0 vorgesehen; finale `LICENSE`-Datei steht noch aus.
