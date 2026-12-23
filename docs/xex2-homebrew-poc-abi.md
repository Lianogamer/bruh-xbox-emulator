# XEX2 Homebrew POC ABI / Contract (synthetisch)

Status: **POC / nicht kompatibel mit echten Xbox-XEX2-Titeln**.

## Zweck
Deterministischer Bring-up-Pfad für den Loader/Kernel/Gast-Syscall-Stack ohne Keys, ohne Entschlüsselung, ohne Signatur-Bypass.

## Unterstütztes Input-Format (nur dieser POC-Pfad)
- Container beginnt mit `XEX2`.
- `pe_data_offset` zeigt auf ein eingebettetes, **unverschlüsseltes** `PE\0\0`-Image (synthetischer Container).
- Loader mappt PE-Sections in ein Image (raw_ptr relativ zum PE-Start, bounded) und kann bounded Base-Relocs anwenden:
  - `ABSOLUTE(0)`, `HIGHLOW(3/PE32)`, `DIR64(10/PE32+)`.
- Entry = `image_base + entry_rva` (oder XEX2-Header-Fallback im synthetischen Pfad).

Nicht unterstützt: echte XEX2-Verschlüsselung/Kompression, Signaturprüfung, Retail-Keys, echte Import-Thunks/Linking, echte PE-Loader-Semantik, TLS/Exports/Resources, echte Modulabhängigkeiten.

## CLI
- `bruh run xex-homebrew-poc` (Windows/WHPX): lädt synthetisches XEX2, mappt/relociert, seedet Import-Stub-Metadaten aus BootPlan, startet Flat32-Gast bis `HLT`, druckt Debugcon/Trace/Stub-Report.

## Syscall-Transport (POC, IO-Ports)
32-bit IO:
- `0xE1` = ARG0
- `0xE2` = ARG1
- `0xE3` = ARG2
- `0xE0` = OP (write löst Dispatch aus, read liefert letztes Ergebnis-low32)
- `0xE4` = STATUS (`0=OK,1=Generic,2=InvalidHandle,3=WrongObjectType,4=OutOfBounds,5=Unsupported,6=KeyRequired`)

## Syscall-Subset (aktuell)
Siehe `bruh_hv::SyscallOp` / `bruh_cpu::whpx::guest_sdk` Konstanten. Wichtige POC-Ops:
- `0` GetAbiVersion
- `1` Alloc
- `2` CloseHandle
- `3..12` Thread/Event/Semaphore/Exit/BootInfo
- `13..22,27,33` VFS/Mount/FileInfo/Read (read-only)
- `23..26,31,32,34,35,37..39,43` Objekt/Thread/Sched/Wait-Reason (Metadaten, kein echter CPU-Kontextswitch)
- `28` GetXamInfo (Stub-Metadaten)
- `29..30` MmReserve/MmQueryProtect (POC)
- `36,41,42,44` Import-Stub-Dispatch/Query (Metadaten, kein Link)
- `40` WriteFile (deterministisch read-only blockiert)
- `45,46` Trace-Count/Entry (Ringpuffer-Metadaten; Entry-Felder: 0=op,1=status,2=thread,3=arg0,4=arg1,5=result)

## Garantien (POC)
- Deterministische Statuscodes/Trace-Einträge für getestete Fehlerpfade.
- Keine echte OS-Semantik: kein Preemption, keine echten Handles/Objekte des XboxOS, keine echten XAM/Kernel-Imports.

## Minimaler synthetischer PE-in-XEX2 Layout-Contract (POC)
Für `load_unencrypted_xex2_poc` (nur dieser Pfad):
- XEX2-Magic `XEX2` + Header groß genug für gelesene Felder.
- `pe_data_offset` (BE, Header+0x08) zeigt auf ein `PE\0\0`-Image innerhalb der Datei.
- PE: gültiger COFF+Optional-Header (PE32/PE32+), Section-Table im File-Bounds.
- Sections: `raw_ptr/raw_size/virtual_address/virtual_size` müssen in File/Image-Bounds passen (bounded Mapping).
- Data Directories (optional, read-only Report): Import/Export/BaseReloc/Debug werden nur gemeldet/geparst wenn RVA+Size plausibel.
- Optional Header EntryRVA/ImageBase/SizeOfImage werden für Mapping/Entry verwendet.
- BootPlan/Inspect melden Section-Namen/Flags (`R/W/X`) und DataDir-Summaries nur als POC-Report (keine Enforcement).
- Bei PE-Magic ohne parsebares PE liefert BootPlan eine `pe-image: parse-failed (...)` Diagnose-Note.
- Bei erfolgreichem Plain-PE-Mapping liefert BootPlan `pe-image: mapped` plus `pe-summary`.
- Wenn kein Plain-PE gemappt wurde (ohne spezifischen Parse-Fehler), liefert BootPlan eine spezifische Note: `pe-image: not-mapped (pe_data_offset is zero)`, `pe-image: not-mapped (no PE magic at pe_data_offset 0x...)` oder `pe-image: not-mapped (no xex header)`.
- Import/Export-Parse-Fehler werden als `pe-imports: parse-failed (...)` / `pe-exports: parse-failed (...)` gemeldet (best-effort, kein Abbruch des gesamten Reports).
- Nicht unterstützt: Signatur, Verschlüsselung/Kompression, Authenticode, echte Loader-Semantik.

## Homebrew-Referenzinput (benötigt, legal)
Für den nächsten realen Exit-Pfad wird ein **legaler, vom Nutzer bereitgestellter** Homebrew-Referenzinput benötigt (kein Retail, keine Keys, kein geschützter Inhalt).
- Bevorzugt: Source + reproduzierbarer Build (damit Hash/Fixture kontrolliert ist).
- Alternativ: unverschlüsseltes, frei verteilbares XEX2/PE-Testartefakt mit dokumentierter Build-Provenienz.
- Erwartete Metadaten: Entry, ImageBase, Segment/Section-Layout, Import-Namen/Ordinals, erwartete Debugcon/Trace-Ausgabe.
- Zweck: Loader/Stub/Trace-Goldens gegen ein reales, aber legales Artefakt kalibrieren (nicht „5 kaufbare Titel“).

## Nicht-Ziele dieses Contracts
- Retail-XEX/XVC-Kompatibilität
- Netzwerk/Live/DRM
- GPU/Audio-Hardwarepfad über diesen Contract (separate POCs)
