# Bruh Debugcall ABI v0.2 (Testgäste / Bring-up)

> Status: **v0.1 ist implementiert** (Port-basiert). **v0.2 erweitert die Spezifikation**
> (Register-Args + strukturierte Return-Codes); die Register-Arg-Übergabe ist als
> Zielvertrag dokumentiert und noch nicht vollständig im Device verdrahtet.

Diese ABI ist ein **interner Bring-up-Vertrag** für eigene Testgäste (Smoke/Trace/GDB).
Sie ist **nicht** die Xbox-Hypercall-/Syscall-ABI und kein stabiler Extern-Vertrag.

## 1. Zweck

- deterministische Test-Gäste ohne echte Xbox-Hypercalls
- schnelle Überprüfung von IO-Exit-Dispatch, Register-Injektion und Trace/GDB
- klarer Platzhalter, bis echte Hypervisor-/Kernel-ABIs modelliert werden

## 2. Transport (implementiert, v0.1)

### IO-Ports

| Port  | Name              | Richtung | Bedeutung |
|------:|-------------------|----------|-----------|
| `0xFC`| `DEBUGCALL_ARG0`  | OUT/IN   | Argument 0 (32-bit) setzen/lesen |
| `0xFD`| `DEBUGCALL`       | OUT/IN   | Call-ID auslösen / letztes Ergebnis lesen |
| `0xE9`| `DEBUGCON`        | OUT      | Debug-Byte ausgeben (Low-Byte) |

### Aufrufsequenz (aktuell)

1. Optional: `OUT 0xFC, EAX` setzt `arg0`.
2. `OUT 0xFD, AL` löst den Call aus (`call_id = AL`).
3. Optional: `IN EAX, 0xFD` liest das letzte Ergebnis.
4. Optional: `IN EAX, 0xFC` liest das aktuelle `arg0`.

Hinweise:
- Writes auf `0xFD` protokolliert das Debug-Port-Device als Call.
- Reads auf `0xFD` liefern `last_result` (kein neuer Call).
- `DEBUGCON` (`0xE9`) sammelt Bytes; die CLI gibt sie als `debugcon bytes` aus.

## 3. Call-IDs (v0.1/v0.2)

| ID   | Name           | arg0 | Ergebnis | Status |
|-----:|----------------|------|----------|--------|
| `0x00` | `Nop`        | ignoriert | `0x00000000` | implementiert |
| `0x01` | `Ping`       | ignoriert | `0xB0000001` (`BRUH` ping ack v1) | implementiert |
| `0x02` | `GetApiVersion` | ignoriert | `0x00000001` | implementiert |
| `0x03` | `EchoArg`    | Echo-Quelle | `arg0` | implementiert |
| andere | `Unknown`  | undefiniert | `0xFFFFFFFF` | implementiert |

## 4. Return-Codes (v0.2 Konvention)

Für neue Calls soll gelten:

- `0x00000000` = `OK` / kein Fehler
- `0xB000xxxx` = Bruh-Debugcall-Erfolgscodes (namespaced)
- `0xFFFF0001` = `ERR_UNKNOWN_CALL` (geplant; aktuell liefert Unknown `0xFFFFFFFF`)
- `0xFFFF0002` = `ERR_BAD_ARG` (geplant)
- `0xFFFF0003` = `ERR_NOT_READY` (geplant)

Bestehende v0.1-Codes bleiben für Kompatibilität der Testgäste erhalten,
bis die Gäste/Smokes gemeinsam migriert sind.

## 5. Register-Konvention (v0.2 Zielvertrag)

Zusätzlich zum Port-Arg (`0xFC`) sollen Calls Register-Argumente unterstützen:

| Register | Rolle |
|----------|-------|
| `AL` / `EAX[7:0]` | Call-ID |
| `EBX` | arg0 |
| `ECX` | arg1 |
| `EDX` | arg2 |
| `EAX` | Rückgabewert (nach Call/Read-Back-Konvention) |

Regeln (Ziel):
- Device liest Register-Args beim `OUT 0xFD`-Dispatch (Raw-Mode/Machine-Pfad).
- Für Übergangskompatibilität gilt: wenn kein Register-Arg gesetzt wurde, darf `0xFC` als arg0 dienen.
- Gäste sollen neue Calls bevorzugt per Register übergeben; Port-Arg bleibt für einfache 32-bit-Smokes.

Hinweis: Diese Register-Übergabe ist in v0.2 **spezifiziert**, aber noch nicht als
vollständige Device-Semantik implementiert (aktueller Code nutzt Port-Arg/last_result).

## 6. DebugCon (0xE9)

- `OUT 0xE9, AL` hängt ein Byte an den DebugCon-Puffer an.
- Nur Low-Byte ist relevant.
- Dient für einfache Textmarker in Smokes (`"Hi"` etc.).

## 7. Kompatibilität / Versionierung

- `GetApiVersion` liefert die Debugcall-ABI-Version (`1` für den aktuellen implementierten Stand).
- Wenn die v0.2-Register-Semantik implementiert und per Testgast abgesichert ist,
  soll `GetApiVersion` auf `2` erhöht werden (oder ein neuer Call `GetAbiCapabilities` eingeführt werden).
- Änderungen an IDs oder Return-Codes nur zusammen mit:
  - aktualisierten Testgästen,
  - aktualisierten Smokes/Traces,
  - aktualisierter Doku in dieser Datei.

## 8. Nicht-Ziele

- keine Sicherheitsschranke / kein Sandbox-Vertrag
- keine ABI-Stabilität gegenüber echten Xbox-Programmen
- keine Verschlüsselung, Keys oder DRM-bezogenen Calls


## 9. BootInfo-Block (POC, ABI v2)

Vom Boot-Pfad (`bruh boot-run`) in Gast-RAM geschrieben, bevor RIP auf den Entry gesetzt wird.

- GPA: `0x0000_6000`
- Magic: `"BRUHBOOT"` (8 Bytes)
- Version: `2` (u32 little-endian)

| Offset | Typ | Feld |
|--------|-----|------|
| 0x00 | u64 | magic (`BRUHBOOT`) |
| 0x08 | u32 | version (`2`) |
| 0x0C | u32 | flags (reserviert, 0) |
| 0x10 | u64 | image_base / load_base |
| 0x18 | u64 | image_size (Bytes) |
| 0x20 | u64 | entry |
| 0x28 | u64 | heap_base |
| 0x30 | u64 | heap_size |
| 0x40 | u64 | gpu_mmio_base (POC: `0x0002_0000`) |
| 0x48 | u64 | fb_mmio_base (POC: `0x0001_0000`) |

Hinweise:
- Felder außerhalb der Tabelle sind reserviert (0).
- v1 war ein frühes POC-Layout; v2 ist die aktuelle stabilisierte POC-ABI.
- Keine Sicherheits-/Authentizitätsgarantie; nur Bring-up-Vertrag für Homebrew-Gäste.

## 10. Syscall-POC-Port (Phase 2, bring-up)

Separater, symbolischer Syscall-Transport fuer Kernel-Objektmodell-Tests (nicht Xbox-ABI).

| Port  | Name | Richtung | Bedeutung |
|------:|------|----------|-----------|
| `0xE0` | `SYSCALL_OP` | OUT/IN | Op-ID ausloesen / letztes Ergebnis lesen (u32 low) |
| `0xE1` | `SYSCALL_ARG0` | OUT/IN | arg0 |
| `0xE2` | `SYSCALL_ARG1` | OUT/IN | arg1 |
| `0xE3` | `SYSCALL_ARG2` | OUT/IN | arg2 (reserviert/teilweise genutzt) |
| `0xE4` | `SYSCALL_STATUS` | IN | 0=ok, 1=error |

Ablauf: ARGs setzen, OP schreiben (dispatch), STATUS lesen, Ergebnis ueber OP lesen.
Op-IDs sind die symbolischen `bruh_hv::SyscallOp`-Werte (siehe `crates/bruh-hv/src/device.rs`).
Rueckgabewerte/Fehlercodes sind POC-spezifisch; Golden-Tests definieren das erwartete Verhalten.
