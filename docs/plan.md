# Bruh — Plan für einen Xbox-One/Series-Emulator (Voll-Emulation)

> Codename: **Bruh**. Ziel: systemnahe Emulation der Xbox-One-Familie inkl. Hypervisor, Kernel,
> CPU, GPU, Audio und Devices — nicht nur ein HLE-Demo. Stand: 2026-12-18.
>
> **Fortschritt:** Phase 0 und Phase 1 (POC-Abschluss) stehen unter
> `C:\Users\Liam\Desktop\Bruh - Xbox emulator`: Rust-Workspace, Hardware-Profile,
> CPU-Backend-Trait, Hypercall-/PM4-Platzhalter, Package-Erkennung, Compat-TSV.
> `cargo test --workspace --offline` → 36 Tests grün. WHPX-Smokes laufen auf echter
> Hardware (Windows 11 25H2, Build 26200): Flat-32 MMIO+HLT, Long-64 MMIO+HLT
> (Identity-Mapping/Paging), I/O-Port-Out+HLT, gast-seitig gezeichneter Framebuffer+MMIO-Present.
> Trace als JSONL: `bruh trace`. Offene Findings: `docs/research.md`.

---

## 0. Realitätscheck & Annahmen

| Punkt | Annahme |
|---|---|
| Ziel-Hardware | Xbox One / One S / One X **und** Series X / Series S |
| Host (primär) | Windows 11 → WHPX (Virtualisierung) + D3D12 |
| Host (sekundär) | Linux → KVM + Vulkan; macOS → Hypervisor.framework + MoltenVK |
| Sprache | Rust für Core/Device-Model; C++/HLSL nur dort, wo Shader-Tooling zwingend ist |
| Vorbild | Xenia (Xenos-GPU), RPCS3, vkd3d-proton (DXIL→SPIR-V), QEMU (Device-Modelle) |
| Aufwand | **3–5 Personenjahre** für breite Kompatibilität; ersteeinfache Titel realistisch nach 6–12 Monaten mit erfahrenem Team |

**Ehrlichkeit vorweg:** „Voll-Emulation" bei dieser Plattform ist ein Mehrjahresprojekt. Der Plan
ist so gebaut, dass jeder Phase ein *belegbares* Exit-Kriterium hat — es gibt keinen Punkt, an dem
„fertig" behauptet wird, ohne dass echte Titel laufen.

---

## 1. Ziele / Nicht-Ziele

### Ziele
- Guest läuft mit echter MMU, echten Privilegstufen und Hypercall-/Syscall-Abfang.
- DX11-/DX12-ähnliche Grafikpipelines werden auf D3D12/Vulkan übersetzt.
- Homebrew → einfache Titel → breite Bibliothek, in dieser Reihenfolge.
- Debugger, Trace, Kompatibilitätsdatenbank und reproduzierbare CI von Anfang an.
- Keine Abhängigkeit von fremden Binary-Blobs im Projekt (Firmware/Keys kommen vom Nutzer).

### Nicht-Ziele (bewusst out of scope)
- Xbox Live, Matchmaking, Store, Achievements, Cloud-Saves.
- Kinect, exakte Frame-Timing-Emulation, 100 % Genauigkeit bei jeder Revision.
- Beiliegende BIOS-/Key-/Spieldateien (siehe §6).

---

## 2. Architektur (Modulübersicht)

| Modul | Verantwortung | Technische Richtung |
|---|---|---|
| `loader` | XEX/XVC-Pakete, TOC, Signatur-Checks, Nutzer-Keys | Rust, eigene Parser, kein Key-Material im Repo |
| `cpu` | Near-native x86_64-Ausführung, VM-Exit-Handling | WHPX / KVM / Hypervisor.framework; DBT-Fallback (TCG-ähnlich) für Sonderfälle |
| `mmu` | Guest-Physical-Memory, SLAT/EPT, TLB-Semantik, ESRAM/Flash-Fenster | Host-SLAT + Shadow-Strukturen |
| `hv` | Xenon-Hypervisor-Semantik: Partitionen, Hypercalls, Objects, Events | Rust, explizites Syscall-Dispatch-Table |
| `kernel` | Game-OS-Kernel: Threads, Scheduler, Heap, File/Object-Namespaces | Rust, seL4-artige Capability-Ideen aus `Designat` wiederverwenden |
| `devices` | Southbridge, PCI, USB3, SATA, Network, Audio-DSP, HDMI, Controller | Trait-basierte Device-Modelle, MMIO-Register-Maps |
| `gpu` | PM4-Ringbuffer, Command-Processor, Shader-Übersetzung, Ressourcen | DXBC/DXIL → SPIR-V (vkd3d-Ansatz), GCN/RDNA detailgenau |
| `gfx-backend` | Present, Swapchain, Sync, Frame-Capture | D3D12 (Windows), Vulkan (Linux) |
| `audio` | Audio-DSP + XAudio-ähnliche HLE | Rust + PortAudio/WASAPI |
| `debug` | gdbstub, Instruktions-/Syscall-/GPU-Trace, UI | Rust, optional egui/eframe |
| `compat` | Testmatrix, Golden-Frames, Issue-Tracker-Schema | JSON/SQLite + CI |

**Wichtige Designentscheidung:** Host-Virtualisierung statt reinterpretierender CPU. Guest und Host
sind beide x86_64; mit WHPX/KVM erreichen wir nahe native Geschwindigkeit und müssen nur
privilegierte Operationen, MMIO und Hypercalls abfangen. Ein reiner Interpreter bleibt als
Debug-/Fallback-Backend erhalten.

---

## 3. Phasen & Exit-Kriterien

### Phase 0 — Research & Fundament (2–4 Wochen)
- Öffentliche Quellen sammeln: Hypervisor/Durango-Doku, XDK-API-Signaturen, PM4-Format,
  DXBC/DXIL-Extensions, Controller-Protokoll, ESRAM-/Flash-Management.
- Zielgeräte festlegen: **zuerst Xbox One (Durango)**, Series X|S später (siehe Phase 6).
- Repo-Struktur, CI, License (Apache-2.0/MIT), Contribution-Regeln, Compat-DB-Schema.
- Lizenzcheck für wiederverwendeten Code (vkd3d-proton = LGPL, MESA = MIT, Xenia = BSD-2).

**Exit:** Research-Doc + entschiedene Host-Backends + CI läuft grün.

### Phase 1 — CPU & Boot (1–3 Monate)
- WHPX/KVM-Guest mit 64-Bit-Modus, Page-Tables, Interrupts (APIC/LAPIC).
- Guest-Physischer Adressraum, MMIO-Abfang, erster Framebuffer-Output.
- Minimaler Hypervisor-Shim: Hypercall trappt, RegisterDump, Single-Step.
- Gdbstub, Trace-Format, Golden-Tests für CPU/MMU.

**Exit:** Ein selbstgebautes Test-Binary bootet, schreibt Text in den Framebuffer und
löst einen kontrollierten Hypercall aus; Trace reproduzierbar.

**Stand (2026-12-18): Phase 1 POC abgeschlossen.** `crates/bruh-cpu/src/whpx/` erzeugt eine
WHPX-Partition mit 1 VCPU und 64 KiB RAM, lädt die WHPX-API dynamisch und führt POC-Gäste aus:
- Flat-32 MMIO+HLT: `Exit: Halted`, MMIO-Write `0xdeadbeef` an GPA `0x10000`, `RIP=0x700c`.
- Long-64 MMIO+HLT (Paging/Identity-Map): gleicher MMIO-Write, `RIP=0x7011`.
- Flat-32 I/O-Port+HLT: `out 0x42, al` → IO-Write Port `0x42` Wert `0x7f`, `RIP=0x7005`.
- Flat-32 Framebuffer-Gast: zeichnet selbst RGBA-Balken in `0x4000`, signalisiert Present via MMIO, HLT.

Ebenfalls vorhanden: `read_guest`/`write_guest`, `CpuSnapshot`/Register-Dump, Single-Step (`step()`),
JSONL-Trace (`bruh trace`), gdbstub-RSP-Skeleton (`bruh-cpu::gdbstub`), Framebuffer-PPM-Dump.

**Bewusst offen (Phase 2/Follow-up):** KVM/Hypervisor.framework-Backend, voller APIC/Interrupt-Timer,
vollständiger gdbstub-Server (TCP, Memory-Write, Breakpoints), VMCALL-Hypercall auf nackter
WHPX-Partition (liefert aktuell UnrecoverableException; eigener Gast nutzt IO-Port/MMIO-Protokoll).

### Phase 2 — Hypervisor & Kernel-Syscalls (2–4 Monate)
- Objektmodell (Threads, Events, Semaphores, File-Handles, Address-Spaces).
- Syscall-Dispatch mit ABI-konformen Strukturen; Heap- und Thread-Management.
- Host-OS-/System-OS-/Game-OS-Partitionen modellieren (mindestens Game-OS äquivalent).
- Syscall-Fuzzing gegen die Spec, Regression-Suite.

**Exit:** Ein Homebrew-Programm nutzt Threads, Events, Dateien und Allokation — ohne echte GPU.

### Phase 3 — Erste Grafik (3–6 Monate)
- PM4-Ringbuffer parsen, Command-Buffer-Dekodierung, Draw-Calls nach D3D12/Vulkan.
- Shader: DXBC (One) → SPIR-V; konstante Puffer, Texturen, Vertex-Formate.
- Swapchain/Present, Frame-Capture für Golden-Tests.
- Erst Clear, dann Dreieck, dann Textur.

**Exit:** Ein Homebrew-Demo rendert ein stabil gezeichnetes Bild mit Shader + Textur;
Golden-Frame-Vergleich im CI.

### Phase 4 — Devices, Input, Audio, Storage (2–4 Monate)
- USB-Controller + HID: Xbox-One-Controller (kabelgebunden zuerst, Wireless später).
- Audio-DSP + XAudio-ähnliche APIs, WASAPI/PipeWire-Ausgabe.
- SATA/SSD-/HDD-Image, File-System-Layer des Game-OS.
- Network-Device (Loopback/Host-NAT), Timing-Modell.

**Exit:** Homebrew reagiert auf Controller, spielt Ton, lädt Daten von Image — alles in einem Lauf.

### Phase 5 — Echte Titel (6–18 Monate)
- Package-Loader mit **nutzerbereitgestellten** Keys; XEX/XVC verarbeiten.
- Compatibility-Matrix: 5 einfache Titel → 25 → 100, mit Severity-Klassifikation.
- Pro Titel: Boot → Menü → Gameplay → Audio → Input; Screenshots + Logs.
- HLE-Lücken gezielt durch LLE ersetzen (Priorität nach Häufigkeit).

**Exit:** Mind. 5 kaufbare Titel laufen spielbar (Menü + Gameplay + Ton + Input), dokumentiert.

### Phase 6 — Series X|S (6–12 Monate, ab Phase 4 parallel)
- Zen-2-CPU (weitgehend vom Jaguar-Core inheritable), RDNA2-Shader-Varianten.
- 16 MB Flash-Memory-Fenster statt ESRAM, NVMe-/DirectStorage-ähnliche Pfade.
- DX12-/DXIL-Pfad via vkd3d-artiger Übersetzung, VRS/Raytracing optional.

**Exit:** Ein Series-S-Titel bootet und rendert; Feature-Parität zu Phase 5 ist **nicht** erforderlich.

### Phase 7 — Härtung, UX, Release (laufend ab Phase 3)
- Performance-Profiling, JIT-Cache, Shader-Cache, Frame-Pacing.
- GUI (Spielauswahl, Key-Verwaltung, Settings), Crash-Reporting, Auto-Updates der Compat-DB.
- Security-Review des Loaders (kein Code aus Paketen außerhalb der VM ausführen).

**Exit:** Release-Kandidat mit dokumentierter Kompatibilitätsliste und bekannten Limitierungen.

---

## 4. Teststrategie

- **Unit/Golden:** Pro Syscall, pro PM4-Opcode, pro Shader-Opcode; deterministische VMs.
- **Property/Fuzz:** Decoder, Package-Parser, MMIO-Register — mutierende Eingaben, keine Panics.
- **Frame-Golden:** PNG/Hash-Vergleich pro Test-ROM, Tolerance für D3D12/Vulkan.
- **Compat-Runner:** Automatischer Smoke-Test pro Titel, Logs + Screenshots → SQLite.
- **CI-Matrix:** Windows/WHPX, Linux/KVM, macOS/Hypervisor; Debug + Release.

---

## 5. Meilenstein-Tabelle (komprimiert)

| Zeit | Meilenstein | Sichtbares Ergebnis |
|---|---|---|
| Woche 1–4 | Phase 0 | Research-Doc, Repo, CI |
| Monat 2–3 | Phase 1 | Text im Framebuffer, Trace, gdbstub |
| Monat 4–7 | Phase 2 | Homebrew mit Threads/Dateien |
| Monat 8–13 | Phase 3 | Shader + Textur auf Schirm |
| Monat 14–17 | Phase 4 | Controller + Audio + Storage |
| Monat 18–35 | Phase 5 | Erste echte Spiele spielbar |
| Monat 20–32 | Phase 6 | Series-S läuft |
| laufend | Phase 7 | Releases mit Compat-DB |

---

## 6. Recht & Ethik (harte Linien)

- Emulator-Code ist Open Source; **Firmware, Keys und Spiele müssen vom Nutzer selbst stammen**.
- Keine Key-Dumps, keine BIOS-Images, keine verschlüsselten Titel im Repo oder in Releases.
- Kein Umgehen von DRM als Projektziel; Loader akzeptiert nur vom Nutzer bereitgestellte Daten.
- Reused Code mit License-Dateien führen (LGPL/MIT/BSD) und in `THIRD_PARTY.md` listen.
- Offline-First: Kein Phone-Home, kein Xbox-Live-Emulationsversuch.

---

## 7. Risiken & Mitigation

| Risiko | Impact | Mitigation |
|---|---|---|
| DXBC/DXIL → SPIR-V bei Custom-Extensions | Hoch | Früh tiny Shader-Korpus sammeln; vkd3d-Pfad forken statt neu bauen |
| Hypervisor-Semantik unvollständig dokumentiert | Hoch | Black-Box-Tracing auf echter Konsole (eigene Hardware), Syscall-Fuzzing |
| DX11/12-Kernel-Besonderheiten | Hoch | HLE für API, LLE nur für Geräte; Feature-Flags pro Titel |
| Key-/Package-Formate variieren | Mittel | Loader plugin-artig, Versionen pro SDK-Build |
| Series X|S doppelter Aufwand | Mittel | Gemeinsame CPU/GPU-Basis, getrennte `profile`-Module |
| Leistung bei GCN/RDNA-Übersetzung | Mittel | Shader-Cache, Pipeline-Cache, D3D12-first auf Windows |
| Rechtliche Grauzone | Hoch | Siehe §6; keine Shipping-Assets, transparente Docs |

---

## 8. Nächste Schritte

**Erledigt:** Workspace, Research-Doc, WHPX-POC (Flat/Long/MMIO/IO/Framebuffer-Gast),
Register-Snapshot, JSONL-Trace, gdbstub-Skeleton, Bus/DebugPort-Skeleton, Debugcall-Konvention (Port 0xFD),
Compat-Schema, Windows-first.

**Nächste Schritte (Phase 2):**
1. **Machine/Bus-Dispatch vervollständigen:** WHPX-Raw-Mode existiert (`set_auto_handle(false)`, `Machine` dispatcht + advance RIP; verifiziert mit Debugcall+MMIO). IO/MMIO-Read-Injektion funktioniert (minimaler Decoder). Als Nächstes: Instruktions-Dekodierung generalisieren (mehr Opcodes/ModRM/SIB/Operandgrößen), MMIO-Read für mehr Registerbreiten, Devices nicht nur loggen.
2. **Gast-Hypercall-Protokoll:** Debugcall-Port `0xFD` ist als Konstante/Enum (`DebugCall`) formalisiert (`Ping/GetApiVersion/EchoArg`) inkl. Read-Back (`IN` auf 0xFD), Arg-Port `0xFC` (write/read arg0) und DebugCon (0xE9); `bruh run <guest>`/`machine-smoke` führen Gäste über Machine+Bus aus (WHPX-ABI-Smokes: `debugcall-abi`, `debugcall-arg`). Als Nächstes: Arg-Register-Konvention (EBX/ECX/EDX) statt/zusätzlich Port, strukturierte Return-Codes, DebugCon/Present als Standardgeräte im Run-Pfad.
3. **gdbstub-Server:** Minimaler TCP-GDB-RSP-Stub vorhanden (`serve` + Paket-Framing + `?`,`g`,`m`,`M`,`s`,`c`,`D`,`qSupported`/`qAttached`) über `Backend`-Trait; CLI `bruh gdb <guest> [addr]` (realer TCP-Smoke: Antwort `$S05#b8`). Als Nächstes: Breakpoints/Watchpoints, bessere Register-Map (`p`/`P`), Step/Continue über Machine+Bus, Interrupt/Ctrl-C.
4. **Interrupts/APIC-Minimum + Timer-Tick** für periodische Events.
5. **KVM-Backend (Linux)** parallel zum WHPX-Pfad über dasselbe Backend-Trait.
6. **Syscall-Objektmodell** (Handles, Threads, Events, Heap) mit Test-Gästen.

**Deine Entscheidungen stehen noch aus:**
- Teamgröße / Zeitbudget pro Woche?
- Referenztitel für Phase 5 (ein einfacher, legal eigener Titel)?
- Series X|S von Anfang an mitdenken oder erst nach Phase 5?

---

## 9. Warum dieser Plan so aufgebaut ist

Der Reiz an dieser Plattform ist, dass Host und Guest **beide x86_64** sind — das ist der große
Vorteil gegenüber Xenia/RPCS3. Die eigentliche Arbeit liegt nicht in der CPU, sondern im
**Hypervisor-, Kernel- und GPU-API-Abgleich**. Deshalb investieren wir früh in Trace, Compat-DB
und Shader-Übersetzung statt in einen schnellen CPU-Core, der später alles blockiert.
