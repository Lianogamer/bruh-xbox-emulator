# Bruh — Research-Notizen (Phase 0)

> Arbeitshypothesen, keine faktenbehaupteten Specs. Jede Zeile mit ⚠ ist gegen Primärquellen
> zu verifizieren, bevor sie in Code übergeht. Keine Annahmen aus fremden Dumps oder Paketen.

## Hardware-Profile (⚠ verifizieren)

| Profil | CPU | GPU | RAM | Scratch-Speicher |
|---|---|---|---|---|
| Xbox One (Durango) | Jaguar, 8C, ~1,75 GHz ⚠ | GCN2, 12 CU, ~853 MHz, ~1,31 TFLOPS ⚠ | 8 GB DDR3-2133, ~68 GB/s ⚠ | 32 MB ESRAM ⚠ |
| Xbox One S | Jaguar, 8C, leicht höher getaktet ⚠ | GCN2, ~1,4 TFLOPS ⚠ | 8 GB DDR3 ⚠ | 32 MB ESRAM ⚠ |
| Xbox One X (Scorpio) | Jaguar, 8C, ~2,3 GHz ⚠ | GCN5-ähnlich, 40 CU, ~6 TFLOPS ⚠ | 12 GB GDDR5, ~326 GB/s ⚠ | 32 MB ESRAM ⚠ |
| Series S (Lockhart) | Zen 2, 8C, ~3,6 GHz ⚠ | RDNA2, 20 CU, ~4 TFLOPS ⚠ | 8 GB GDDR6, ~224 GB/s ⚠ | 16 MB Flash ⚠ |
| Series X (Anaconda) | Zen 2, 8C, ~3,8 GHz ⚠ | RDNA2, 52 CU, ~12 TFLOPS ⚠ | 16 GB GDDR6, ~448 GB/s ⚠ | 16 MB Flash ⚠ |

Diese Werte sind in `bruh-core::profile` als Startpunkte codiert. Sie steuern zunächst nur
Anzeige und Test-Fixtures — **keine Emulationslogik**.

## WHPX-POC-Findings (Phase 1, verifiziert auf Windows 11 25H2 / Build 26200)

- **Partition/VP:** `WHvCreatePartition` → `ProcessorCount=1` → `ExtendedVmExits` → `WHvSetupPartition`
  → RAM per `VirtualAlloc` + `WHvMapGpaRange` (R/W/X, Flags 0x7) → `WHvCreateVirtualProcessor` → Register setzen → `WHvRunVirtualProcessor`.
- **ExtendedVmExits:** Nur `HypercallExit` (Bit 5) gesetzt. `GpaAccessFaultExit` (Bit 14) **nicht** setzen:
  damit meldet WHPX MemoryAccess-Exits für Guest-Page-Table-A/D-Bit-Updates (beobachtet: GPA `0x1000` = PML4,
  Access Write, InstructionLength 0), obwohl die Seite gemappt ist. Ohne Bit 14 löst WHPX das selbst auf.
- **Long Mode funktioniert** (ohne GpaAccessFaultExit): EFER.LME + CR4.PAE + CR0.PG + CR3, Identity-Map
  erste 2 MiB über PML4/PDPT/PD (A/D-Bits vorbesetzt). Smoke: MMIO-Write `0xdeadbeef` an `0x10000`, HLT, RIP `0x7011`.
- **MemoryAccess-Kontext** (`WHV_MEMORY_ACCESS_CONTEXT`, 40 B): `[0]` InstructionByteCount, `[4..20]` InstructionBytes,
  `[20..24]` AccessInfo (Bits 0..1 = AccessType: 0 Read, 1 Write, 2 Execute), `[24..32]` GPA, `[32..40]` GVA.
  Die VP-Exit-Kontext-InstructionLength (4 Bit) kann bei MMIO 0 sein; Länge aus VP-Kontext oder bekanntem Opcode nehmen.
- **IO-Port-Exit** (`WHvRunVpExitReasonX64IoPortAccess = 2`) funktioniert: Port/AccessSize/IsWrite/RAX aus
  `WHV_X64_IO_PORT_ACCESS_CONTEXT` lesbar. Smoke: `out 0x42, al` mit AL=0x7f → Port 0x42, Wert 0x7f, Size 1.
- **VMCALL/Hypercall:** VMCALL auf einer nackten WHPX-Partition liefert aktuell `UnrecoverableException` (Reason 4),
  nicht `WHvRunVpExitReasonHypercall`. Vermutlich fehlt Hyper-V-Hypercall-Enlightenment/Hypercall-Page; für den
  Xbox-Hypervisor-Pfad später separat evaluieren (synthetische Hypercalls vs. echte VMX-Exits).
- **API-Laden:** dynamisch via `LoadLibraryA/GetProcAddress` aus `winhvplatform.dll`; kein Link gegen `winhvplatform.lib` nötig.
  Fehlermeldungen unterscheiden "DLL fehlt / Feature nicht aktiviert" vs. "HypervisorPresent=0".
- **RAM-Layout POC (64 KiB):** Code `0x7000`, Stack-Spitze `0x8000`, MMIO-Ziel `0x10000` (ungemappt).
  Framebuffer-Demos müssen unterhalb von Code/Stack liegen (z. B. `0x4000`, 32x32 RGBA = 4096 B).
- **Trace/Gdbstub:** `bruh trace` gibt JSONL pro Exit aus (Reason + Register-Snapshot). `bruh-cpu::gdbstub`
  enthält nur RSP-Paket-Helfer (Checksum/Decode/Encode) als Skeleton; kein TCP-Server.
- **Debugcall-Konvention (eigene Gäste):** `OUT 0xFD, AL` als kontrollierter Dispatch (funktioniert auf WHPX).
  Port `0xFD` ist für den Bruh-Debug/Hypercall-Pfad reserviert; `bruh-core::bus::DebugPort` matcht ihn.

## Offene Fragen (in Prioritätsreihenfolge)

1. **XHV-Hypercalls:** Numerische IDs und Argument-Strukturen. Ansatz: Black-Box-Trace auf
   eigener Hardware während des Bootvorgangs. Solange unbekannt: `bruh-hv` lehnt jede ID ab.
2. **PM4-Paketformat:** Header-Bits, Opcode-Tabellen für GCN2 und RDNA2. Erst danach Decoder.
3. **Shader-Format:** Xbox-spezifische DXBC-Erweiterungen (One) und DXIL-Varianten (Series).
   Ziel: DXBC/DXIL → SPIR-V über einen vkd3d-artigen Pfad, nicht eigene HLSL-Compiler.
4. **Paketformate:** XEX/XVC-Header, Versionsfelder, Key-Derivation. Nur mit vom Nutzer
   bereitgestellten Keys; kein Key-Material im Repository.
5. **Southbridge/MMIO:** PCI-IDs, BARs, Registerbereiche für USB3/SATA/Audio/Network.
6. **Controller:** USB-HID zuerst, drahtloses Protokoll später (Series nutzt zusätzlich BLE ⚠).
7. **WHPX Hypercall/VMX:** VMCALL-Verhalten auf nackter Partition klären; ggf. Hypercall-Page oder
   anderer Trap-Mechanismus für XHV-Syscall-Dispatch.

## Register

-🔥 Keine externen Binärblobs, keine Dumps, keine Keys einchecken.
- Jede verifizierte Tatsache: Quelle (URL oder Paper) + Datum + Profil ergänzen.
- Unverifiziert bleibt ⚠ und darf keine Code-Entscheidung erzwingen.
