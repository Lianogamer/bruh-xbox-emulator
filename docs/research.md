# Bruh — Research-Notizen (Phase 0 / laufend)

> Arbeitshypothesen, keine faktenbehaupteten Specs. Jede Zeile mit „⚠ verifizieren" ist gegen
> Primärquellen zu verifizieren, bevor sie in Code übergeht. Keine Annahmen aus fremden Dumps oder Paketen.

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

## WHPX-POC-Findings (verifiziert auf Windows 11 25H2 / Build 26200)

### Partition/VM
- `WHvCreatePartition` → `ProcessorCount=1` → `ExtendedVmExits` → `WHvSetupPartition` → RAM per `VirtualAlloc` + `WHvMapGpaRange` (R/W/X, Flags 0x7) → `WHvCreateVirtualProcessor` → Register setzen → `WHvRunVirtualProcessor`.
- API wird dynamisch via `LoadLibraryA/GetProcAddress` aus `winhvplatform.dll` geladen (kein Link gegen `winhvplatform.lib`).
- Fehlermeldungen unterscheiden "DLL fehlt / Feature nicht aktiviert" vs. "HypervisorPresent=0".

### ExtendedVmExits / Paging
- Nur `HypercallExit` (Bit 5) gesetzt.
- `GpaAccessFaultExit` (Bit 14) **nicht** setzen: sonst meldet WHPX MemoryAccess-Exits für Guest-Page-Table-A/D-Bit-Updates (beobachtet: GPA `0x1000` = PML4, Access Write, InstructionLength 0), obwohl die Seite gemappt ist.
- Ohne Bit 14 lässt WHPX das selbst auf; Long Mode funktioniert mit vorbesetzten A/D-Bits.
- Long-Mode-Smoke (Identity-Map erste 2 MiB über PML4/PDPT/PD): MMIO-Write `0xdeadbeef` an `0x10000`, HLT, RIP `0x7011`.

### Exit-Kontexte (SDK 10.0.26100.0 Layout-Annahmen, im Code gespiegelt)
- MemoryAccess-Kontext (`WHV_MEMORY_ACCESS_CONTEXT`, 40 B): `[0]` InstructionByteCount, `[4..20]` InstructionBytes, `[20..24]` AccessInfo (Bits 0..1 = AccessType: 0 Read, 1 Write, 2 Execute), `[24..32]` GPA, `[32..40]` GVA.
- VP-Exit-Kontext-InstructionLength (4 Bit) kann bei MMIO 0 sein; Länge aus VP-Kontext oder Instruktionsbytes/Decoder nehmen.
- IO-Port-Exit (`WHvRunVpExitReasonX64IoPortAccess = 2`) funktioniert: Port/AccessSize/IsWrite/RAX aus `WHV_X64_IO_PORT_ACCESS_CONTEXT` lesbar.
- Smoke: `out 0x42, al` mit AL=0x7f → Port 0x42, Wert 0x7f, Size 1.

### VMCALL / Hypercall
- VMCALL auf einer nackten WHPX-Partition liefert aktuell `UnrecoverableException` (Reason 4), nicht `WHvRunVpExitReasonHypercall`.
- Vermutung: fehlende Hyper-V-Hypercall-Enlightenment/Hypercall-Page; für XHV-Syscall-Dispatch später separat evaluieren (synthetische Hypercalls vs. echte VMX-Exits).
- Eigener Gastpfad nutzt deshalb IO-Port/MMIO-Protokoll statt VMCALL.

## Verifizierte Bruh-ABI (POC, eigene Testgäste)

Diese ABI ist **nur** für Bruh-Testgäste/Debugpfad, nicht Xbox-kompatibel.

| Port/MMIO | Richtung | Bedeutung |
|---|---:|---|
| `0x00FD` | OUT | Debugcall auslösen, AL = Funktions-ID |
| `0x00FD` | IN | letztes Debugcall-Result lesen (AL/AX/EAX) |
| `0x00FC` | OUT/IN | Debugcall-Arg0 setzen/lesen (u32) |
| `0x00E9` | OUT | DebugCon-Byte ausgeben (Low-Byte) |
| `0x0001_0000 + 0x00` | MMIO write/read | Present-Control/Status (bit0 = present trigger, read = present_count) |
| `0x0001_0000 + 0x04..0x14` | MMIO write/read | Scanout-Register (FB_GPA_LO/HI, WIDTH, HEIGHT, PITCH) |

Aktuelle Debugcall-Funktionen:
- `0x00` `Nop` → Result 0
- `0x01` `Ping` → Result `0xB000_0001`
- `0x02` `GetApiVersion` → Result `0x0000_0001`
- `0x03` `EchoArg` → Result = arg0
- unbekannt → `0xffff_ffff`

Realer WHPX-Smoke (`bruh run debugcall-arg`): arg0=0x41 nach `0xFC`, Call `EchoArg` nach `0xFD`, Read-Back von `0xFD`, Emit nach `0xE9` → DebugCon empfängt `0x41`.

## Machine/Bus/Trace/GDB (verifiziert)

- `Machine<B>` kann WHPX im Raw-Mode (`auto_handle=false`) steppen und MMIO/IO-Exits an `Bus` dispatchen.
- IO-Read: Bus-`Handled(value)` wird in AL/AX/EAX injiziert; RIP wird um `instruction_len` avanciert.
- MMIO-Read: Bus-`Handled(value)` wird über minimalen Instruktions-Decoder ins Zielregister injiziert.
- MMIO-Store (Raw-Exit): Wert wird für `C7/C6/88/89/A2/A3`-Formen aus Imm/Reg extrahiert (minimaler Decoder).
- Instruktionslängen-Decode deckt u. a. `A0-A3`, `E4-E7`, `88-8B`, `C6/C7`, `0F B6/B7/BE/BF`, `F4` ab (nicht vollständig x86).
- `bruh trace` / JSONL-Trace und `bruh run`/`bruh machine-smoke` liefern reproduzierbare Exit-Sequenzen.
- GDB-RSP-Stub (`serve` über `Backend`): Paket-Framing/Ack, `?`, `g`, `m`, `M`, `s`, `c`, `D/k`, `qSupported/qAttached`, `p`, `Z0/z0`.
- Realer TCP-Smoke: `bruh gdb debugcall 127.0.0.1:12345` antwortete auf `$?#3f` mit `+$S05#b8`.

## RAM-/Gast-Layout (POC)

- RAM: 64 KiB.
- Code: `0x7000`.
- Stack-Spitze: `0x8000`.
- MMIO-Ziel: `0x10000` (ungemappt).
- Framebuffer-Demo: `0x4000` (32x32 RGBA = 4096 B), unterhalb von Code/Stack.
- Framebuffer-Gast zeichnet RGBA-Balken, triggert Present-MMIO, HLT; Host dump’t PPM.

## Offene Fragen (Priorität)

1. **XHV-Hypercalls:** Numerische IDs und Argument-Strukturen. Ansatz: Black-Box-Trace auf eigener Hardware. Solange unbekannt: `bruh-hv` lehnt jede ID ab.
2. **WHPX Hypercall/VMX:** VMCALL-Verhalten auf nackter Partition klären; ggf. Hypercall-Page oder anderer Trap-Mechanismus für XHV-Syscall-Dispatch.
3. **PM4-Paketformat:** Header-Bits, Opcode-Tabellen für GCN2 und RDNA2. Erst danach Decoder.
4. **Shader-Format:** Xbox-spezifische DXBC-Erweiterungen (One) und DXIL-Varianten (Series). Ziel: DXBC/DXIL → SPIR-V über vkd3d-artigen Pfad.
5. **Paketformate:** XEX/XVC/XVD-Header, Versionsfelder, Key-Derivation. Nur mit vom Nutzer bereitgestellten Keys; kein Key-Material im Repository.
6. **Southbridge/MMIO:** PCI-IDs, BARs, Registerbereiche für USB3/SATA/Audio/Network.
7. **Controller:** USB-HID zuerst, drahtloses Protokoll später (Series nutzt zusätzlich BLE ⚠).

## Regeln

- Keine externen Binärblobs, keine Dumps, keine Keys einchecken.
- Jede verifizierte Tatsache: Quelle (URL oder Paper) + Datum + Profil ergänzen.
- Unverifiziert bleibt ⚠ und darf keine Code-Entscheidung erzwingen.
