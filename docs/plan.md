# Bruh — Plan für einen Xbox-One/Series-Emulator (Voll-Emulation)

> Codename: **Bruh**. Ziel: systemnahe Emulation der Xbox-One-Familie inkl. Hypervisor, Kernel,
> CPU, GPU, Audio und Devices — nicht nur ein HLE-Demo. Stand: 2026-12-19.
>
> **Fortschritt:** **Phase 0 abgeschlossen.** **Phase 1 abgeschlossen (POC, Windows/WHPX).**
> **Phase 2 abgeschlossen (POC).** **Phase 3 abgeschlossen (POC, Software-GPU).** **Phase 4 POC abgeschlossen (synthetischer unverschluesselter Homebrew-XEX2-Pfad auf WHPX)**. **Phase 5 POC + Real-Exit-Block (POC) abgeschlossen**. **Phase 6-Vorbereitung (Loader/Kernel-POC) 5/5 abgeschlossen**. **Nächster Loader/Kernel-POC-Block 5/5 abgeschlossen** (Relocs, Import-Thunk-Metadaten, Syscall-Trace pro Thread-ID, XEX2+VFS+XAM Demo/Golden); reales Exit-Kriterium bleibt offen.
> Offene Findings/Quellenpflicht: `docs/research.md`.

---

## 0. Realitätscheck & Annahmen

| Punkt | Annahme |
|---|---|
| Ziel-Hardware | Xbox One / One S / One X **und** Series X / Series S |
| Host (primär) | Windows 11 → WHPX (Virtualisierung) + D3D12 |
| Host (sekundär) | Linux → KVM + Vulkan; macOS → Hypervisor.framework + MoltenVK |
| Sprache | Rust für Core/Device-Model; C++/HLSL nur dort, wo Shader-Tooling zwingend ist |
| Vorbild | Xenia (Xenos-GPU), RPCS3, vkd3d-proton (DXIL→SPIR-V), QEMU (Device-Modelle) |
| Aufwand | **3–5 Personenjahre** für breite Kompatibilität; erste einfache Titel realistisch nach 6–12 Monaten mit erfahrenem Team |

**Ehrlichkeit vorweg:** „Voll-Emulation" bei dieser Plattform ist ein Mehrjahresprojekt. Der Plan
ist so gebaut, dass jede Phase ein *belegbares* Exit-Kriterium hat — es gibt keinen Punkt, an dem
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
| `cpu` | Near-native x86_64-Ausführung, VM-Exit-Handling | WHPX / KVM / Hypervisor.framework; Debug-Interpreter nur als Fallback |
| `mmu` | Guest-Physical-Memory, SLAT/EPT, TLB-Semantik, ESRAM/Flash-Fenster | Host-SLAT + Shadow-Strukturen |
| `hv` | Xenon-Hypervisor-Semantik: Partitionen, Hypercalls, Objects, Events | Rust, explizites Dispatch-Table |
| `kernel` | Game-OS-Kernel: Threads, Scheduler, Heap, File/Object-Namespaces | Rust, Capability/Handle-Modell |
| `devices` | Southbridge, PCI, USB3, SATA, Network, Audio-DSP, HDMI, Controller | Trait-basierte Device-Modelle, MMIO-Register-Maps |
| `gpu` | PM4-Ringbuffer, Command-Processor, Shader-Übersetzung, Ressourcen | DXBC/DXIL → SPIR-V (vkd3d-Ansatz), GCN/RDNA detailgenau |
| `gfx-backend` | Present, Swapchain, Sync, Frame-Capture | D3D12 (Windows), Vulkan (Linux) |
| `audio` | Audio-DSP + XAudio-ähnliche HLE | Rust + WASAPI/PipeWire |
| `debug` | gdbstub, Instruktions-/Syscall-/GPU-Trace, UI | Rust, optional egui/eframe |
| `compat` | Testmatrix, Golden-Frames, Issue-Tracker-Schema | JSON/SQLite + CI |

**Wichtige Designentscheidung:** Host-Virtualisierung statt reinterpretierender CPU. Guest und Host
sind beide x86_64; mit WHPX/KVM erreichen wir nahe native Geschwindigkeit und müssen nur
privilegierte Operationen, MMIO und Hypercalls abfangen. Ein reiner Interpreter bleibt als
Debug-/Fallback-Backend erhalten.

---

## 3. Phasen & Exit-Kriterien

### Phase 0 — Research & Fundament (2–4 Wochen) ✅ abgeschlossen
- Öffentliche Quellen sammeln: Hypervisor/Durango-Doku, XDK-API-Signaturen, PM4-Format,
  DXBC/DXIL-Extensions, Controller-Protokoll, ESRAM-/Flash-Management.
- Zielgeräte festlegen: **zuerst Xbox One (Durango)**, Series X|S später (siehe Phase 6).
- Repo-Struktur, CI, License (Apache-2.0/MIT), Contribution-Regeln, Compat-DB-Schema.
- Lizenzcheck für wiederverwendeten Code (vkd3d-proton = LGPL, MESA = MIT, Xenia = BSD-2).

**Exit:** Research-Doc + entschiedene Host-Backends + CI läuft grün.

**Status:** ✅ abgeschlossen. Repo/Workspace/Docs/Compat-Schema, CI (.github/workflows/ci.yml), LICENSE (Apache-2.0), THIRD_PARTY.md, CONTRIBUTING.md, Research-Doc und Host-Backend-Entscheidung vorhanden. fmt/test/clippy lokal grün.

### Phase 1 — CPU & Boot (1–3 Monate) ✅ abgeschlossen (POC)

**Exit-Kriterium (erfüllt):** Ein selbstgebautes Test-Binary bootet, schreibt in den Framebuffer und löst einen kontrollierten Hypercall/Debugcall aus; Trace reproduzierbar.

**Nachweis (Windows 11 25H2, Build 26200, WHPX):**
- `bruh smoke` (real): Flat32-MMIO+HLT, Long64-MMIO+HLT (Identity-Paging), Flat32-IO+HLT, Flat32-Debugcall, Flat32-Framebuffer+Present.
- `bruh run framebuffer` (real, Machine+Bus/Raw): Gast zeichnet 32x32-RGBA in `0x4000`, programmiert Scanout-MMIO-Register, triggert Present; Host dump’t PPM; Trace/Exit-Sequenz reproduzierbar.
- `bruh run debugcall-abi` (real): kontrollierter Debugcall (`OUT 0xFD`/Readback/`OUT 0xE9`) mit reproduzierbarer Trace-Sequenz.
- `bruh run framebuffer-readback` (real): MMIO-Readback (present_count/pitch/width) + DebugCon-Ausgabe beweist Read-Injektion end-to-end.
- `cargo test --offline -p bruh-cpu --test golden_whpx -- --ignored --nocapture`: Golden-WHPX-Tests laufen auf WHPX-Host (bootinfo/kernel-hello/gpu-mmio/mount-smokes); ein Lauf zeigte WHPX-Resource-Flake bei paralleler Ausführung, Einzel-Repro grün.
- `cargo test --workspace --offline` grün; `cargo clippy --workspace --offline -- -D warnings` grün.

**Implementiert:**
- WHPX-Backend (`bruh-cpu::whpx`): Partition + 1 vCPU + 64 KiB RAM, dynamisches Laden von `winhvplatform.dll`.
- Gastmodi: Flat32/Long64 MMIO, IO, Debugcall, Framebuffer (auch padded/bad-pitch/readback), BootInfo/Kernel/SDK-Gäste.
- Debug/Trace: `read_guest`/`write_guest`, Register-Snapshot, `step()`, JSONL-Trace, HTML/Report-Helfer.
- GDB-Stub (RSP): `? g m M s c D qSupported/qAttached p P Z0/z0` über `Backend`-Trait; `bruh gdb` läuft über `Machine+Bus`.
- Instruktions-Decoder (`x86_decode`) für MMIO/IO-Dispatch-Pfad (erweiterbar, getestet).

**Bewusst als Carry-over nach Phase 2 (nicht Exit-blockierend für POC):**
- KVM-Backend (Linux) und Hypervisor.framework (macOS) über gemeinsames `Backend`-Trait.
- Voller APIC/LAPIC/Interrupt-Timer.
- Echter VMCALL/Hypercall-Exit auf nackter WHPX-Partition (aktuell kontrollierter Debugcall über IO/MMIO-Portprotokoll; VMCALL liefert `UnrecoverableException`).
- Noch breiterer x86-Decoder/Instruktionsabdeckung (SIB/REX-Kantenfälle weiter ausbauen).

### Phase 2 — Hypervisor & Kernel-Syscalls (2–4 Monate, gestartet)
- Objektmodell (Threads, Events, Semaphores, File-Handles, Address-Spaces).
- Syscall-Dispatch mit ABI-konformen Strukturen; Heap- und Thread-Management.
- Host-OS-/System-OS-/Game-OS-Partitionen modellieren (mindestens Game-OS Äquivalent).
- Syscall-Fuzzing gegen die Spec, Regression-Suite.

**Exit:** Ein Homebrew-Programm nutzt Threads, Events, Dateien und Allokation — ohne echte GPU.

**Status (POC-Exit erfuellt, 2026-12-19, WHPX):**
- `bruh-core::bus`: `MmioDevice`/`IoDevice`/`Bus`/`BusResult`, `DebugPort` (0xFD), `DebugCon` (0xE9), `PresentMmio` (0x10000) inkl. Scanout-Metadaten + Present-Events.
- `bruh-cpu::machine`: `Machine<B>` steppt Backend, dispatcht MMIO/IO-Exits an Bus, injiziert Read-Ergebnisse (IO/MMIO) und avanciert RIP bei Raw-Mode.
- `Machine<B>` implementiert `Backend` (Delegation + Bus-Dispatch) → gemeinsame Laufbahn für `run`/`gdb`/Smokes.
- WHPX-Backend Raw-Mode: `set_auto_handle(false)`; Exit liefert `instruction_len`/Werte; MMIO-Read/Store-Decode für Dispatch.
- Debugcall-ABI (POC): `OUT 0xFD,AL` Call-ID, `IN 0xFD` Result, `OUT/IN 0xFC` arg0, `OUT 0xE9` DebugCon; Calls `Nop/Ping/GetApiVersion/EchoArg`.
- GDB-Stub: Paket-Framing + TCP-Server (`serve`) mit `?`,`g`,`G`,`m`,`M`,`s`,`c`,`D`,`qSupported/qAttached`,`p`,`P`,`Z0/z0`; `bruh gdb` über `Machine+Bus`.
- MMIO/IO-Read-Exits liefern im Trace den tatsächlich injizierten Wert.
- HV/Syscall-Grundlagen vorhanden (`bruh-hv`: object/heap/syscall/device, VFS-Mount-Syscalls/BootInfo-Pfad im neuen Stand).
- KVM-Backend-Skeleton (`bruh-cpu::kvm`, compile-gated) als zweiter Backend-Pfad angelegt.
- Syscall/Objektmodell gehaertet: Handle-Reuse, Event-Reset/Auto-Reset-Poll, Semaphore-Wait/Release/Overflow, ExitThread-Status (Unit-Tests) + WHPX-Goldens `golden_kernel_objects_alloc_event_semaphore_thread`, `golden_kernel_thread_info_and_stats`, `golden_mount_file_read_smoke`, `golden_homebrew_kernel_demo`, `golden_syscall_error_paths`.
- CLI: `run <guest>`, `machine-smoke`, `gdb`, `gpu-demo`, `boot-run`/Report-Pfade (neuer Stand).

### Phase 3 - Erste Grafik (3-6 Monate)

**Phase 3 Rest (in 5 Kleinteile):**
1. **[x] PM4/Command-Buffer Determinismus (POC):** Clear/Rect/Present ueber Software-GPU + Golden-Hash-Test (CI, ruh-gpu).
2. **[x] Textur/Surface-Basis (POC):** RGBA8-Texturobjekt + nearest Sample/Blit-Pfad + Golden-Frame (`golden_textured_blit_frame_hash`).
3. **[x] Minimal-Shader-Stages (POC):** internes Shader-IR (`Solid`/`Textured`) + `DRAW_RECT_SHADER`-POC-Opcode + Golden-Frame (`golden_shader_ir_textured_and_solid`).
4. **[x] DXBC/IL-Eingabegrenze (POC):** DXBC-Magic/Header-Miniparse + expliziter Unsupported-Translate-Pfad; Toy-IL (`0xB1/0xB2`) -> `ShaderIr` nur fuer POC-Tests (`bruh-gpu::dxbc`).
5. **[x] GPU-Homebrew-Demo + CI-Golden (POC):** `bruh gpu-homebrew-demo` + `golden_homebrew_gpu_demo_shader_texture` (Toy-IL->ShaderIr + Textur, fnv1a64 stabil).

**Exit:** Ein Homebrew-Demo rendert ein stabil gezeichnetes Bild mit Shader + Textur;
Golden-Frame-Vergleich im CI.

**Vorarbeit vorhanden:** ruh-gpu hat RGBA8-Framebuffer, PPM-Dump, Scanout, PM4-Parser/Ring/Software-GPU-POC, Present-MMIO-Registerlayout, Golden-Hash-Tests.
### Phase 4 - Dateisysteme & echter Loader (4-8 Monate)

**Phase 4 Rest (in 5 Kleinteile):**
1. **[x] XEX2-Index haerten (POC):** Bounds/Count-Limits + Security/Optional-Header-Warnungen + synthetische Tests (ohne Keys).
2. **[x] XVD/XVC-Container-Index (read-only, POC):** Magic/Raw-Header-Dwords/Dateigroesse/Warnungen sicher geparst; Region-Metadaten als expliziter Stub (benoetigt verifizierte Spec/Keys), keine Entschluesselung.
3. **[x] Block-Device/VFS-Basis (POC):** read-only `BlockDevice`-Trait + `HostFileBlockDevice` + Bounds-Checks/Tests (`bruh-loader::block`).
4. **[x] XEX2-Bootplan/Imports-Grenze (POC):** Import/Library-Namenskandidaten bounded aus Optional-Header-Datenbloecken extrahiert (Stub, best-effort), in Index/Boot-Plan verdrahtet; keine Signatur/Keys.
5. **[x] Phase-4 Exit-Pack (POC):** inspect zeigt XEX/XVD-Metadaten/Warnings/Import-Kandidaten reproduzierbar; synthetische Tests; kein kommerzieller Inhalt/keine Keys.

**Phase 4 Fortsetzung (realer Exit, 5 Kleinteile):**
1. **[x] Unverschluesseltes XEX2-POC-Lademodell:** `load_unencrypted_xex2_poc` (bounded, synthetisch, keine Keys/keine Signatur-Umgehung) + Tests.
2. **[x] XEX2-Image-Mapping (POC):** `plan_xex2_poc_guest_mapping` (Load-Addr/Entry deterministisch, Fallback/Bounds) + Tests; WHPX-RAM-Copy folgt im Startpfad.
3. **[ ] Gast-Startpfad (POC):** ruh run xex-homebrew-poc/Bootpfad startet synthetische XEX2-Fixture bis Debugcon/Exit-Marker.
4. **[x] WHPX-Golden/Trace:** `golden_xex2_homebrew_poc_load_and_run` (WHPX, ignored) bestaetigt Load+Map+Run+Debugcon.
5. **[x] Phase-4 Real-Exit-Pack (POC):** Doku/Plan aktualisiert. Limitierung: nur synthetische unverschluesselte XEX2-POC-Fixture, keine Relocs/Imports/Signatur/echte Titel.

**Exit:** Ein legaler, unverschluesselter Homebrew-XEX laedt, mapped und startet im Hypervisor.
### Phase 5 - Kernel-Syscalls & Nutzer-Mode-Runtime (6-12 Monate)

**Phase 5 POC-Grundlagen (in 5 Kleinteile):**
1. **[x] Scheduler-POC:** deterministische Ready/Blocked/Exited-Queue + `sched_enqueue/yield/block/unblock/select_next` (kein echter CPU-Kontextswitch), Tests.
2. **[x] Memory-Manager-POC:** `GuestMemoryManager` (Regionen, Seitengroesse, Protect/Query, Overlap-Checks) + Tests.
3. **[x] VFS/Device-Surface POC:** `GetFileStat` (size+read-only) ergaenzt vorhandene Open/Read/Close/List(GetMountFileCount/GetMountFileInfo), Host-Backend read-only.
4. **[x] XAM-aehnliche Service-Stubs:** `GetXamInfo` (Version/TitleId/User/Profile/Online/Input Stubs), deterministisch, keine echten Xbox-Live-Services.
5. **[x] Integrationsdemo + Golden:** `phase5-demo` Guest + `golden_phase5_xam_vfs_alloc_event_yield_demo` (XAM/VFS/Alloc/Event/Yield + Host-Scheduler/Memory-POC).

**Phase 5 Real-Exit-Block (naechster, in 5 Kleinteile):**
1. **[x] ABI/SDK-Syscalls:** `MmReserve/MmQueryProtect/SchedNext` (Ops 29-31) in Kernel/Device/Guest-SDK + Tests.
2. **[x] Kooperatives Scheduling im Machine-Loop:** Yield/ExitThread rotieren Ready-Queue/Current-Thread-Metadaten (kein echter CPU-Register-Switch); sched-demo + WHPX-Golden.
3. **[x] VFS List/Dir-Surface:** GetMountFileName (chunked) + bestehender Count/Info/Open-by-Index-Flow; Unit-Test + WHPX-Golden (fs-list-demo).
4. **[x] XAM/Title-Info aus Boot/Loader:** BootInfo erweitert (title_id/import_count) + GetXamInfo Felder 6-9; xex-homebrew-poc speist Loader-Metadaten in KernelState.
5. **[x] End-to-End-Golden:** golden_xex2_phase5_demo_end_to_end laedt synthetische XEX2-POC, mappt nach RAM, startet auf WHPX und bestaetigt XAM/Alloc/Event/VFS/Mm/Sched-Syscalls deterministisch.

**Phase 6 Vorbereitung / nächster Loader-Block (5 Kleinteile):**
1. **[x] XEX2-PE/Section-Mapping (POC):** `load_unencrypted_xex2_poc` mappt plain-PE-Sections (unverschluesselt, bounded, raw_ptr relativ zu PE-Start) + Test.
2. **[x] Import-Stub-Tabelle/Resolver-Skelett:** `resolve_import_stubs`/`BootPlan::import_stub_resolutions` (xboxkrnl/xam/xbdm/xapi=stub, sonst unknown) + Test.
3. **[x] Thread-Kontext-Metadaten + Suspend/Resume:** `SuspendThread`/`ResumeThread` (Ops 34/35) + Dispatch/Ready-Queue-Konsistenz, Test; kein echter CPU-Register-Switch.
4. **[x] VFS Read-Golden über XEX2-geladenen Gast:** `golden_xex2_vfs_read_end_to_end` (synthetischer XEX2-POC liest gemountete Host-Datei via Syscalls).
5. **[x] End-to-End:** `golden_xex2_plain_pe_import_stub_end_to_end` (plain-PE XEX2 mapped + import-stub resolver + Start bis Debugcon).

**Nächster 5er-Block (Loader/Kernel-POC, in Arbeit):**
1. **[x] PE-Relocation-POC:** HIGHLOW/DIR64 Base-Relocs (bounded) + `relocate_xex2_poc_image` + Test; xex-homebrew-poc wendet Relocs an.
2. **[x] Import-Thunk-Tabelle als Stub-Log/Dispatch-Metadaten:** `build_import_thunk_stub_table` (Name/Status/synthetische Stub-Adresse, deterministisch) + Test; kein Link/Patch.
3. **[x] Syscall/Kernel-Dispatch-Tracing pro Thread-ID:** `SyscallDevice` loggt bounded Trace (op/status/current_thread) + Test.
4. **[x] XEX2+Mount+FileRead+XAM in einem Gast-Demo-Flow:** `Flat32Xex2ComboDemo` (XAM+MountFileRead+Mm).
5. **[x] Golden für PE-mapped XEX2 + VFS + XAM:** `golden_xex2_plain_pe_vfs_xam_combo_end_to_end` (PE-gemapptes XEX2 + VFS-Read + XAM/Mm auf WHPX).

**Nächster 5er-Block (Kernel/Loader/Observability POC, in Arbeit):**
1. **[x] Import-Stub-Dispatch im Kernel:** `CallImportStub` (Op 36) loggt (index,thread) und liefert stub/unknown-Fehler deterministisch; Test.
2. **[x] Import/Reloc-Report in Inspect/BootPlan:** BootPlan traegt PE-Reloc-Felder + Notes (`pe-reloc`, `import-stubs known/unknown`); `inspect` druckt Reloc/ImportStub-Report.
3. **[x] Thread-Wait/Timeout-Metadaten-POC:** `SleepTicks`/`PumpTicks`/`GetThreadWaitTicks` (Ops 37-39), `wait_ticks_remaining` Thread-Metadaten, Test; kein echtes Timing/Preemption.
4. **[x] Read-only-VFS-Blockade:** `WriteFile` (Op 40) lehnt read-only deterministisch ab; Test deckt Schreibversuch + ungueltigen Pfad.
5. **[x] Kombinierter Golden:** `golden_xex2_plain_pe_reloc_sched_vfs_xam_combo_end_to_end` (PE-mapped XEX2 + Reloc + VFS + Thread/Sched-Wait + XAM + Syscall-Trace).

**Nächster 5er-Block (Kernel/Loader/Observability POC, abgeschlossen):**
1. **[x] Import-Stub-Tabelle per Syscall abfragbar:** `GetImportStubCount`/`GetImportStubInfo` (Ops 41/42), `ImportStubEntry.stub_addr`, Test `import_stub_table_query_metadata`.
2. **[x] `run xex-homebrew-poc` CLI-Report:** gibt Reloc-/PE-Reloc-/Import-Stub-Report aus und seedet Stub-Metadaten in Kernel-State.
3. **[x] Thread-Wait-Reason/Status-Codes:** `GetThreadWaitReason` (Op 43, none/suspended/sleep_ticks/exited) + Test.
4. **[x] WHPX-Golden VFS-Read-only-Blockade:** `golden_xex2_vfs_readonly_blockade_end_to_end` (XEX2-Gast: WriteFile read-only + invalid index -> deterministische Statuscodes).
5. **[x] Kombi-Golden:** `golden_xex2_importstub_reloc_vfs_wait_xam_combo_end_to_end` (ImportStub-Dispatch + Reloc + VFS + WaitTicks + XAM).

**Nächster 5er-Block (Kernel/Loader/Observability POC, abgeschlossen):**
1. **[x] Import-Stub Name-Hash/Ordinal-Metadaten:** `ImportStubEntry`/Loader-Stub-Table tragen `ordinal+name_hash` (fnv1a32); `CallImportStubByHash` (Op 44) + Info-Felder 4/5; Inspect/CLI zeigen hash/ordinal.
2. **[x] Syscall-Trace Ringpuffer-Metadaten im Kernel:** `KernelState.syscall_trace` (bounded) + `GetTraceCount`/`GetTraceEntry` (Ops 45/46) + Test.
3. **[x] Wait-Reason im Gast sichtbar:** `Flat32RelocSchedVfsXamDemo` gibt Wait-Reason aus; Golden aktualisiert.
4. **[x] VFS-Mount-Handle + Read-Only-Blockade im selben XEX2-Gast:** `Flat32VfsWriteBlockDemo` nutzt `OpenMount` + WriteFile-Blockade + invalid index; Golden aktualisiert.
5. **[x] End-to-End Kombi-Golden:** `golden_xex2_importstub_reloc_vfs_wait_xam_combo_end_to_end` erweitert um ImportStub-Count-Query (ImportStub-Query/Dispatch + Reloc + VFS + WaitTicks + XAM).

**Nächster 5er-Block (Kernel/Loader/Observability POC, abgeschlossen):**
1. **[x] Guest-Payload StubByHash + Trace-Query:** `Flat32StubHashTraceDemo` (CallImportStubByHash + GetTraceCount/GetTraceEntry -> Debugcon) + WHPX-Golden `golden_stub_hash_and_trace_query`.
2. **[x] Syscall-Fehlercode-Determinismus:** Device-Test `syscall_error_status_codes_are_deterministic` (InvalidHandle=2, OutOfBounds=4, UnknownStubHash/Unsupported=5) + Trace-Status.
3. **[x] BootPlan/Inspect Import-Stub Notes:** stabile `import-stub: ordinal/name/status/hash` Notes im BootPlan; Inspect/CLI geben hash/ordinal aus.
4. **[x] Trace-Ringbuffer-Overflow:** Device-Test `trace_ringbuffer_is_bounded_and_drops_oldest` (bounded 1024).
5. **[x] End-to-End Golden erweitert:** `golden_xex2_importstub_reloc_vfs_wait_xam_combo_end_to_end` (+ StubByHash + Trace-Assertion + VFS-RO-Write + WaitReason).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Import-Directory Metadaten (plain-PE POC):** `parse_pe_import_names`/`parse_pe_imports` (DLL + Funktionsname/Ordinal, kein Link/Patch); BootPlan `pe-imports` Note + Tests.
2. **[x] Loader→Kernel Stub-Table Auto-Seed:** `KernelState::set_import_stubs`/`seed_import_stubs_from_names`/`push_import_stub`; `run xex-homebrew-poc` seedet aus BootPlan-Imports.
3. **[x] XEX2-LoadImage/Report Import-Metadaten:** `Xex2LoadImage.pe_imports` trägt geparste PE-Imports (synthetischer POC-Pfad).
4. **[x] Unknown-Stub-Hash + Auto-Seed Golden:** `Flat32UnknownStubHashDemo`/`golden_unknown_stub_hash_error_and_trace`; `golden_xex2_plain_pe_import_table_stubhash_autoseed` (PE-Import-Tabelle -> BootPlan-Imports -> Stub-Autoseed -> StubByHash ok/unknown).
5. **[x] Mini-ABI/Contract-Doku:** `docs/xex2-homebrew-poc-abi.md` (unterstützt/nicht unterstützt, Syscall-Transport/Ops, Grenzen).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] BootPlan PE-Import-Metadaten (Name/Ordinal):** BootPlan übernimmt PE-Imports als stabile IDs (`dll!name` / `dll#ordinal`, bounded Preview + DLL-Liste/Truncation-Note); Test `boot_plan_plain_pe_xex2_reports_import_names_and_ordinals`.
2. **[x] Kernel-Autoseed ordinal-aware:** `seed_import_stubs_from_names` extrahiert `#ordinal`-Suffix als POC-Ordinal (sonst Index); Hash bleibt über volle Display-ID deterministisch.
3. **[x] xex-homebrew-poc Report:** CLI gibt `seeded_import_stubs` zusätzlich zu Trace/Stub-Call-Report aus.
4. **[x] Golden Name+Ordinal-Import-Path:** `Flat32StubHashNamedOrdinalDemo` + WHPX-Golden `golden_xex2_plain_pe_import_name_ordinal_stubhash_autoseed` (PE-Import name+ordinal -> BootPlan IDs -> Kernel-Autoseed -> StubByHash ok/ok/unknown=5).
5. **[x] Doku/Plan-Sync:** `docs/plan.md`/ABI-Notizen konsistent (synthetischer POC, keine echten Imports/Keys/Titel).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Export-Metadaten (read-only):** `PeExport`/`parse_pe_exports` (Name+Ordinal, bounded) + Test `parse_pe_exports_reads_names`; `Xex2LoadImage.pe_exports` befüllt (kein Linking).
2. **[x] BootPlan Import/Export-Report:** `pe-import-kinds` (named/ordinal/dllonly) + `pe-exports` Preview/Truncation-Notes im XEX2-Plain-PE-Pfad.
3. **[x] Guest StubInfo-Demo:** `Flat32StubInfoNamedOrdinalDemo` fragt `GetImportStubCount`/`GetImportStubInfo` (ordinal/hash-low-byte) über Debugcon ab.
4. **[x] WHPX-Golden StubInfo/Autoseed:** `golden_xex2_plain_pe_import_name_ordinal_stubinfo_autoseed` (PE name+ordinal Imports -> BootPlan IDs -> Kernel-Autoseed -> StubInfo count/ordinal/hash sichtbar).
5. **[x] Plan-Sync:** `docs/plan.md` aktualisiert (POC-Grenzen unverändert).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Section-Flags-Metadaten:** `PeSectionMap.characteristics` geparst; BootPlan ergänzt `pe-section[i]: va/vsize/raw/flags=R/W/X/-` (read-only Report, keine Enforcement).
2. **[x] Import-Kind-Summary:** BootPlan ergänzt `pe-import-kinds: named/ordinal/dllonly` für plain-PE-XEX2-Imports.
3. **[x] Export-Report-Test:** `parse_pe_exports_reads_names` prüft auch BootPlan-`pe-exports`-Note beim synthetischen XEX2-PE.
4. **[x] BootPlan-Report-Assertions:** `boot_plan_plain_pe_xex2_reports_import_names_and_ordinals` prüft zusätzlich Import-Kinds + Section-Flags-Note.
5. **[x] Plan-Sync:** `docs/plan.md` aktualisiert (POC-Grenzen unverändert).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Data-Directory-Summary:** `parse_pe_data_directories` + BootPlan-Note `pe-datadirs: ...` (bounded, read-only).
2. **[x] DataDir-Outside-Image-Warnung:** deterministische `pe-datadir-warning`-Note für kritische RVAs (import/export/basereloc/debug) außerhalb Image/Sections (POC).
3. **[x] Section-Flags + Import-Kinds im Report:** BootPlan zeigt `pe-section[...] flags=...` und `pe-import-kinds` (siehe vorherigen Block, hier test-/report-abgesichert).
4. **[x] Device-Test StubInfo-OOB + Unknown-Hash Trace:** `stubinfo_out_of_bounds_and_unknown_hash_are_traced` (Count=0, GetImportStubInfo OOB=4, CallImportStubByHash unknown=5, Trace-Sequenz).
5. **[x] Tests/Plan-Sync:** BootPlan-Test prüft `pe-datadirs`/Import-Kinds/Section-Flags; Trace-Entry-Felder 3..5 (arg0/arg1/result) + ABI-Doku/Test ergänzt; Plan aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Header-Metadaten strukturiert:** BootPlan-Felder `pe_machine/subsystem/timestamp/sizeof_headers/section_count/import_count/export_count` + `pe-header`-Note (plain-PE-XEX2).
2. **[x] PE-Summary-Note/Inspect-Pfad:** `pe-summary`-Note im BootPlan (machine/subsys/sections/imports/exports/relocs) -> erscheint in Inspect/BootPlan-Output.
3. **[x] Trace-Entry Invalid-Index/Field deterministisch:** Device-Test `trace_entry_invalid_index_and_unknown_field_are_deterministic` (OOB=4, unbekanntes Feld -> ok + u64::MAX low32).
4. **[x] WHPX-Trace-Arg/Result-Golden:** `Flat32StubHashTraceDemo` erweitert (fragt Trace arg1/result ab); `golden_stub_hash_and_trace_query` aktualisiert.
5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` + `docs/plan.md` aktualisiert (POC-Grenzen unverändert).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] DataDir-Bounds-Check verschärft:** kritische PE-DataDirs (import/export/basereloc/debug) melden `outside-image` oder `header-range` (RVA+Size, bounded/read-only).
2. **[x] Inspect PE-Summary-Block:** `bruh inspect` gibt für plain-PE-XEX2 eine explizite `PE:`-Zeile aus (machine/subsys/sections/imports/exports/relocs).
3. **[x] Trace arg0/result bei StubByHash:** Device-Test `stubhash_trace_records_args_and_result` prüft arg0(hash)/arg1/result im Trace-Eintrag.
4. **[x] WHPX-Golden Trace-Arg0:** `golden_stub_hash_and_trace_query` prüft zusätzlich Trace-arg0(hash low byte) neben arg1/result.
5. **[x] Doku Layout-Contract:** `docs/xex2-homebrew-poc-abi.md` um minimalen synthetischen PE-in-XEX2-Layout-Contract ergänzt; Plan aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Section-Namen im BootPlan:** Section-Name (`.text`/`.rdata`/Fallback `secN`) wird geparst und in `pe-section[...]` Notes ausgegeben.
2. **[x] Diagnose-Note bei fehlendem PE-Mapping:** Wenn kein Plain-PE an `pe_data_offset` gemappt wurde, setzt BootPlan `pe-image: not-mapped (...)`.
3. **[x] Trace-Args bei Unknown-StubHash (Device):** `stubinfo_out_of_bounds_and_unknown_hash_are_traced` prüft zusätzlich arg0/result (hash/0xffff_ffff) und OutOfBounds-arg0.
4. **[x] WHPX-Golden Unknown-Hash Trace-Args:** `golden_unknown_stub_hash_error_and_trace` prüft zusätzlich `trace[0].arg0==0xDEAD_BEEF` und `trace[0].result==0xffff_ffff`.
5. **[x] Doku Referenzinput:** `docs/xex2-homebrew-poc-abi.md` ergänzt „Homebrew-Referenzinput benötigt (legal)“ (Source/Build-Provenienz, keine Retail/Keys).

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] PE-Parse-Fehlerursache im BootPlan:** bei vorhandenem PE-Magic aber ungültigem PE setzt BootPlan `pe-image: parse-failed (<error>)` (statt nur generisch).
2. **[x] Not-Mapped-Note nicht doppeln:** generische `pe-image: not-mapped` Note nur wenn keine spezifische `pe-image:` Diagnose vorliegt.
3. **[x] Loader-Test Parse-Failure:** `boot_plan_plain_pe_xex2_reports_parse_failure_note` prüft parse-failed Note ohne generisches not-mapped.
4. **[x] Device-Test Trace-Args für StubInfo/TraceQuery:** `trace_records_args_for_stubinfo_and_trace_query` prüft arg0/arg1/result für GetImportStubInfo und GetTraceEntry.
5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` um parse-failed/Report-Semantik ergänzt; Plan aktualisiert.5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` um parse-failed/Report-Semantik ergänzt; Plan aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Loader BootPlan `pe-image: mapped`:** Bei erfolgreichem Plain-PE-Mapping schreibt BootPlan explizit `pe-image: mapped` (symmetrisch zu not-mapped/parse-failed).
2. **[x] Loader-Test mapped-Note:** `boot_plan_plain_pe_xex2_reports_import_names_and_ordinals` prüft `pe-image: mapped`.
3. **[x] Device-Test GetTraceCount-Trace:** `trace_records_zero_args_for_get_trace_count` prüft arg0/arg1/status/result für GetTraceCount-Trace-Eintrag.
4. **[x] Inspect not-mapped Diagnose:** `bruh inspect` zeigt `PE: pe-image: not-mapped` wenn kein Plain-PE gemappt wurde (ohne parse-failed).
5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` präzisiert mapped/not-mapped/parse-failed Report-Semantik; Plan aktualisiert.5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` präzisiert mapped/not-mapped/parse-failed Report-Semantik; Plan aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Loader-Test-Nesting gefixt:** `boot_plan_plain_pe_xex2_reports_export_parse_failure_note` korrekt geschlossen; `not_mapped`/`import_parse_failure` sind top-level und werden gesammelt.
2. **[x] Export-Parse-Failure-Test geschärft:** prüft zusätzlich `pe-image: mapped` (PE gemappt, nur Export-Dir parse-failed).
3. **[x] Import-Parse-Failure-Test geschärft:** prüft zusätzlich `pe-image: mapped` (PE gemappt, nur Import-Descriptor parse-failed).
4. **[x] Not-Mapped-Test geschärft:** prüft zusätzlich, dass keine `pe-summary:` Note emittiert wird.
5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Export-Parse-Failure-Test geschärft:** prüft zusätzlich `pe-summary:` (Mapped-PE-Summary bleibt trotz Export-Dir-Parse-Fail).
2. **[x] Import-Parse-Failure-Test geschärft:** prüft zusätzlich `pe-summary:` (Mapped-PE-Summary bleibt trotz Import-Descriptor-Parse-Fail).
3. **[x] Device-Test Trace invalid-index/unknown-field Args:** `trace_entry_invalid_index_and_unknown_field_are_deterministic` prüft arg0/arg1/status/result (unknown-field result `u64::MAX`).
4. **[x] Device-Test GetAbiVersion Trace-Args:** `trace_records_args_for_get_abi_version` prüft arg0/arg1/status/result für GetAbiVersion.
5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Inspect mapped-Status explizit:** `bruh inspect` gibt bei gemapptem Plain-PE zusätzlich `PE: pe-image: mapped` aus (symmetrisch zu not-mapped/parse-failed).
2. **[x] Loader-Tests Parse-Fail + Summary:** Export-/Import-Parse-Failure-Tests prüfen zusätzlich `pe-summary:` (Mapped-PE-Summary bleibt trotz Dir-Parse-Fail).
3. **[x] Loader-Test Minimal-Mapped-PE:** `boot_plan_plain_pe_xex2_mapped_minimal_pe_reports_summary_no_parse_failed` prüft mapped+summary ohne parse-failed Notes.
4. **[x] Device-Tests Trace-Args:** Invalid/Unknown-Field GetTraceEntry prüft arg0/arg1/status/result; `trace_records_args_for_get_abi_version` prüft GetAbiVersion-Trace-Args.
5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Loader not-mapped Diagnose präzisiert:** BootPlan unterscheidet `no pe_data_offset` vs. `no PE magic at pe_data_offset 0x...` (statt generischer Sammelnote).
2. **[x] Loader-Test no-PE-magic:** `boot_plan_plain_pe_xex2_reports_not_mapped_when_no_pe_magic` erwartet spezifische Reason-Note.
3. **[x] Loader-Test out-of-range Offset:** `boot_plan_plain_pe_xex2_reports_not_mapped_when_pe_offset_out_of_range` prüft spezifische Reason-Note.
4. **[x] ABI-Doku aktualisiert:** `docs/xex2-homebrew-poc-abi.md` nennt die konkreten not-mapped Gründe.
5. **[x] Plan-Sync:** Blockstatus in `docs/plan.md` aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Loader not-mapped Gründe verfeinert:** unterscheidet `pe_data_offset is zero` / `no PE magic at pe_data_offset 0x...` / `no xex header`.
2. **[x] Loader-Test zero-offset:** `boot_plan_plain_pe_xex2_reports_not_mapped_when_pe_data_offset_is_zero`.
3. **[x] Loader-Test out-of-range Offset:** prüft spezifische Reason-Note (`0xfffff000`).
4. **[x] Loader-Test no-PE-magic:** prüft spezifische Reason-Note (`0x200`).
5. **[x] ABI/Plan-Sync:** `docs/xex2-homebrew-poc-abi.md` + `docs/plan.md` aktualisiert.

**Nächster 5er-Block (POC-Härtung, abgeschlossen):**
1. **[x] Import/Export-Parse-Failure Notes:** BootPlan meldet `pe-imports: parse-failed (<error>)` / `pe-exports: parse-failed (<error>)` statt silent drop (best-effort).
2. **[x] Loader-Tests Parse-Failure/Not-Mapped:** `boot_plan_plain_pe_xex2_reports_export_parse_failure_note`, `boot_plan_plain_pe_xex2_reports_import_parse_failure_note`, `boot_plan_plain_pe_xex2_reports_not_mapped_when_no_pe_magic`.
3. **[x] Device-Test Unknown-Hash arg1:** `stubinfo_out_of_bounds_and_unknown_hash_are_traced` prüft zusätzlich `arg1==0` beim Unknown-StubHash Trace-Eintrag.
4. **[x] WHPX-Golden Unknown-Hash Trace-Args sichtbar:** `Flat32UnknownStubHashDemo`/`golden_unknown_stub_hash_error_and_trace` liest Trace arg1 + arg0-low-byte (0xEF) über Debugcon.
5. **[x] Inspect/ABI/Plan-Sync:** `bruh inspect` zeigt `pe-image: parse-failed` explizit; ABI-Doku + Plan aktualisiert.

**Entscheidungen (Update):** Solo-Dev. Series X|S von Anfang an mitdenken (Architektur/Loader/Kernel-Pfade nicht One-only festnageln). Referenz-Homebrew/Titel für Phase 5 bleibt offen (muss legal/user-provided sein).

**Exit (real, weiterhin offen):** Mind. 5 kaufbare Titel laufen spielbar (Menue + Gameplay + Ton + Input), dokumentiert.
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
| Monat 2–3 | Phase 1 ✅ | Text/Framebuffer im Gast, Trace, gdbstub (WHPX-POC) |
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
| Hypervisor-Semantik unvollständig dokumentiert | Hoch | Black-Box-Tracing auf eigener Hardware, Syscall-Fuzzing |
| DX11/12-Kernel-Besonderheiten | Hoch | HLE für API, LLE nur für Geräte; Feature-Flags pro Titel |
| Key-/Package-Formate variieren | Mittel | Loader plugin-artig, Versionen pro SDK-Build |
| Series X|S doppelter Aufwand | Mittel | Gemeinsame CPU/GPU-Basis, getrennte `profile`-Module |
| Leistung bei GCN/RDNA-Übersetzung | Mittel | Shader-Cache, Pipeline-Cache, D3D12-first auf Windows |
| Rechtliche Grauzone | Hoch | Siehe §6; keine Shipping-Assets, transparente Docs |

---

## 8. Nächste Schritte (konkret)

### Phase 2 Rest (in 5 Kleinteile)

1. **[x] Integrierter Homebrew-Kernel-Demo (POC):** Ein Gast nutzt Alloc + Thread + Event + MountFile-Read + Close + ExitThread in einem Lauf.
   - Nachweis: `golden_homebrew_kernel_demo` (WHPX) + Guest `homebrew-kernel-demo`.
2. **[x] ABI/Syscall-Haertung fuer Demo (POC):** Rueckgabecodes/Fehlerpfade/Objektinfo-Felder konsistent dokumentieren (`docs/abi.md`) und mit Goldens absichern.
   - Teilfortschritt: Syscall-Statuscodes dokumentiert + `golden_syscall_error_paths` (WHPX).
3. **[x] Minimaler Thread-/Wait-Fortschritt (POC):** kooperatives POC-Modell (Runnable/Blocked/Exit-Zustand, Yield/Wait-Semantik) fuer "Threads nutzen" ueber Objektmetadaten hinaus.
   - Teilfortschritt: `SetCurrentThread/GetCurrentThread/Yield` (Syscall 24-26), Thread `running`-Flag, `ExitThread` markiert aktuellen Thread exited; Test vorhanden.
4. **[x] Debug/Trace/Decoder fuer Demo (POC):** GDB Ctrl-C/Interrupt + robustere Breakpoints, Decoder-Kantenfaelle fuer Demo-Pfad, reproduzierbare Trace/Golden.
   - Teilfortschritt: GDB `qC/qfThreadInfo/qsThreadInfo` Antworten + Tests; Ctrl-C-Interrupt im Continue-Loop bleibt Carry-over.
5. **[x] Phase-2 Exit-Pack (POC):** stabiler CLI/Demo-Flow (`run homebrew-kernel-demo`/Smoke), Doku/Plan aktualisiert, Exit-Nachweis als reproduzierbarer Test/Trace.
   - Nachweis: `bruh run homebrew-kernel-demo` (WHPX) + `golden_homebrew_kernel_demo` (ignored, WHPX).
### Danach
7. **Loader-Realitätspfad:** XVD/XVC/XEX-Header lesen (nur nutzerbereitgestellte Dateien), keine Keys im Repo.
8. **GPU-Pfad Richtung Phase 3:** PM4-Command-Stream aus Ring/Submit reproduzierbar in Traces/Golden-Frames.

### Offene Entscheidungen
- Teamgröße / Zeitbudget pro Woche?
- Referenztitel für Phase 5 (ein einfacher, legal eigener Titel)?
- Series X|S von Anfang an mitdenken oder erst nach Phase 5?

---

## 9. Warum dieser Plan so aufgebaut ist

Der Reiz an dieser Plattform ist, dass Host und Guest **beide x86_64** sind — das ist der große
Vorteil gegenüber Xenia/RPCS3. Die eigentliche Arbeit liegt nicht in der CPU, sondern im
**Hypervisor-, Kernel- und GPU-API-Abgleich**. Deshalb investieren wir früh in Trace, Debug,
Bus/Device-Modelle und reproduzierbare Test-Gäste statt in einen schnellen, aber undurchsichtigen Pfad.
