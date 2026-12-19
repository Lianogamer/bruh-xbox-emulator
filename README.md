# Bruh

Codename für einen systemnahen Xbox-One/Series-Emulator in Rust.

> **Status: Phase 0-4 (POC) abgeschlossen; Phase 5 POC + Real-Exit-Block (POC) abgeschlossen; Loader/Kernel-POC-Bloecke (inkl. Reloc/Stub-Dispatch/Trace/Wait/VFS-RO/Combo-Golden) abgeschlossen.** Noch kein kommerzielles Spiel läuft.
> Ziel ist Voll-Emulation (Hypervisor, Kernel, CPU, GPU, Audio, Devices) — kein HLE-Demo.
> Siehe [`docs/plan.md`](docs/plan.md) und [`docs/research.md`](docs/research.md).

## Schnellstart

```powershell
cargo test --workspace --offline
cargo run -p bruh -- profiles
cargo run -p bruh -- inspect <datei.xex>
cargo run -p bruh -- titles
cargo run -p bruh -- smoke             # WHPX-Payload-Smoketests
cargo run -p bruh -- trace             # JSONL-Trace
cargo run -p bruh -- machine-smoke     # Machine+Bus Raw-Dispatch (WHPX)
cargo run -p bruh -- run debugcall     # einzelner Gast über Machine+Bus
cargo run -p bruh -- run framebuffer   # Gast-Framebuffer -> bruh_framebuffer.ppm
cargo run -p bruh -- gdb debugcall 127.0.0.1:1234
cargo run -p bruh -- gpu-demo out.ppm  # Software-Testpattern
cargo run -p bruh -- gpu-homebrew-demo out.ppm  # Shader+Textur POC-Demo (Golden-Hash)
```

WHPX-Kommandos erfordern Windows mit aktivierter Hypervisor-Plattform.

## Was aktuell verifiziert ist (POC)

- WHPX-Backend (Windows): Partition + 1 vCPU + 64 KiB RAM, dynamisches Laden von `winhvplatform.dll`
- Flat-32- und Long-Mode-Gäste (Paging/Identity-Map)
- MMIO-Write-Exit, IO-Port-Read/Write, HLT
- Gast-seitiger Framebuffer (32x32 RGBA) + MMIO-Present + PPM-Dump
- Debugcall-ABI (POC): Port `0xFD` Call/Result, `0xFC` Arg, `0xE9` DebugCon
- Raw-Mode + `Machine`/`Bus`-Dispatch (Device-seitige Behandlung, RIP-Advance, IO/MMIO-Read-Injektion)
- JSONL-Trace, Register-Snapshot, minimaler GDB-RSP-TCP-Stub
- Software-GPU: RGBA8-Framebuffer, Scanout-Metadaten, Testpattern-PPM
- GPU-POC: PM4-Command-Buffer, Shader-IR (Solid/Textured), Toy-IL->IR-Stub, Golden-Frame-Hash (kein echtes DXBC)

## Struktur

```text
apps/bruh             CLI
crates/bruh-core      Adressen, Bus/Devices, Memory, Profile, Fehlertypen
crates/bruh-cpu       Backend-Trait, WHPX-Backend, Machine, Trace, GDB-Stub
crates/bruh-hv        Hypercall-/Syscall-Modell (IDs pending Research)
crates/bruh-gpu       PM4-Grundlagen + Software-Framebuffer/Scanout/PPM
crates/bruh-loader    Package-Erkennung (XEX/XVC/Homebrew)
crates/bruh-compat    Kompatibilitätsdatenbank (TSV + SQLite-Schema)
compat/               Schema und Beispieldaten
docs/plan.md          Meilensteinplan
docs/research.md      Verifizierte Findings & offene Fragen
```

## POC-Dokumente
- `docs/xex2-homebrew-poc-abi.md` — synthetischer XEX2-Homebrew-POC-Contract/ABI (kein Retail/keine Keys).

## Grundregeln

- Firmware, Keys und Spiele stammen **ausschließlich** vom Nutzer. Keine solchen Dateien im Repo.
- Kein Xbox-Live, kein DRM-Umgehungsziel, kein Phone-Home.
- Alles, was nicht verifiziert ist, wird in `docs/research.md` als Hypothese geführt.

## Lizenz

Apache-2.0. Siehe [`LICENSE`](LICENSE) und [`THIRD_PARTY.md`](THIRD_PARTY.md).
