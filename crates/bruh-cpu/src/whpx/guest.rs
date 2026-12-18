//! Minimale Gäste für den Phase-1-WHPX-POC.
//!
//! - `flat32`: flacher Protected Mode ohne Paging (GVA == GPA). Robustester POC.
//! - `long64`: Long Mode mit Identity-Mapping der ersten 2 MiB.
//!
//! Beide führen dieselbe Wirkung aus: schreiben `0xDEADBEEF` an GPA `0x10000`
//! (bewusst nicht gemappt → MMIO-Exit) und führen danach `HLT` aus.

pub(super) const RAM_SIZE: usize = 64 * 1024;
pub(super) const CODE: usize = 0x7000;
pub(super) const RSP: u64 = 0x8000;
pub(super) const MMIO_GPA: u64 = 0x10000;

pub(super) const PML4: usize = 0x1000;
pub(super) const PDPT: usize = 0x2000;
pub(super) const PD: usize = 0x3000;

/// Flat-32: mov eax, 0x10000 | mov dword [eax], 0xdeadbeef | hlt
pub(super) const PAYLOAD_FLAT32_MMIO: &[u8] = &[
    0xb8, 0x00, 0x00, 0x01, 0x00, // mov eax, imm32
    0xc7, 0x00, 0xef, 0xbe, 0xad, 0xde, // mov dword [eax], imm32
    0xf4, // hlt
];

/// Long-64: mov rax, 0x10000 | mov dword [rax], 0xdeadbeef | hlt
pub(super) const PAYLOAD_LONG64_MMIO: &[u8] = &[
    0x48, 0xb8, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, // mov rax, imm64
    0xc7, 0x00, 0xef, 0xbe, 0xad, 0xde, // mov dword [rax], imm32
    0xf4, // hlt
];

/// Flat-32: mov eax, 0x1337 | vmcall | hlt
pub(super) const PAYLOAD_FLAT32_HYPERCALL: &[u8] = &[
    0xb8, 0x37, 0x13, 0x00, 0x00, // mov eax, imm32
    0x0f, 0x01, 0xc1, // vmcall
    0xf4, // hlt
];

/// Flat-32: mov al, 0x7f | out 0x42, al | hlt
pub(super) const PAYLOAD_FLAT32_IO: &[u8] = &[
    0xb0, 0x7f, // mov al, imm8
    0xe6, 0x42, // out imm8, al
    0xf4, // hlt
];

/// Flat-32: mov al, 0x01 | out 0xfd, al | hlt (Debug/Hypercall-Port-Konvention)
pub(super) const PAYLOAD_FLAT32_DEBUGCALL: &[u8] = &[
    0xb0, 0x01, // mov al, imm8 (call id)
    0xe6, 0xfd, // out 0xFD, al
    0xf4, // hlt
];

/// Flat-32: Debugcall GetApiVersion + Read-Back + DebugCon-Emit + HLT.
/// out 0xFD,al (fn=2) ; in al,0xFD ; out 0xE9,al ; hlt
pub(super) const PAYLOAD_FLAT32_DEBUGCALL_ABI: &[u8] = &[
    0xb0, 0x02, // mov al, 2 (GetApiVersion)
    0xe6, 0xfd, // out 0xfd, al
    0xe4, 0xfd, // in  al, 0xfd
    0xe6, 0xe9, // out 0xe9, al
    0xf4,       // hlt
];

/// Flat-32: Debugcall arg port + EchoArg + DebugCon emit.
/// mov eax, 'A'; out 0xfc,eax; mov al,3; out 0xfd,al; in al,0xfd; out 0xe9,al; hlt
pub(super) const PAYLOAD_FLAT32_DEBUGCALL_ARG: &[u8] = &[
    0xb8, 0x41, 0x00, 0x00, 0x00, // mov eax, 0x41
    0xe7, 0xfc,                   // out 0xfc, eax (arg0)
    0xb0, 0x03,                   // mov al, 3 (EchoArg)
    0xe6, 0xfd,                   // out 0xfd, al
    0xe4, 0xfd,                   // in  al, 0xfd
    0xe6, 0xe9,                   // out 0xe9, al
    0xf4,                         // hlt
];


/// Länge der Store-Instruktion, die den MMIO-Exit auslöst.
pub(super) const STORE_LEN: u64 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GuestMode {
    Flat32Mmio,
    Long64Mmio,
    Flat32Hypercall,
    Flat32Io,
    Flat32DebugCall,
    Flat32DebugCallAbi,
    Flat32DebugCallArg,
    Flat32Framebuffer,
    Flat32FramebufferPadded,
    Flat32FramebufferBadPitch,
    Flat32FramebufferReadback,
}

impl GuestMode {
    pub(super) fn payload(self) -> Vec<u8> {
        match self {
            Self::Flat32Mmio => PAYLOAD_FLAT32_MMIO.to_vec(),
            Self::Long64Mmio => PAYLOAD_LONG64_MMIO.to_vec(),
            Self::Flat32Hypercall => PAYLOAD_FLAT32_HYPERCALL.to_vec(),
            Self::Flat32Io => PAYLOAD_FLAT32_IO.to_vec(),
            Self::Flat32DebugCall => PAYLOAD_FLAT32_DEBUGCALL.to_vec(),
            Self::Flat32DebugCallAbi => PAYLOAD_FLAT32_DEBUGCALL_ABI.to_vec(),
            Self::Flat32DebugCallArg => PAYLOAD_FLAT32_DEBUGCALL_ARG.to_vec(),
            Self::Flat32Framebuffer => build_framebuffer_payload(),
            Self::Flat32FramebufferPadded => build_framebuffer_payload_with_pitch(256, 256),
            Self::Flat32FramebufferBadPitch => build_framebuffer_payload_with_pitch(128, 64),
            Self::Flat32FramebufferReadback => build_framebuffer_readback_payload(),
        }
    }

    pub(super) fn is_long(self) -> bool {
        matches!(self, Self::Long64Mmio)
    }
}

fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn emit_mov_m32_imm32(code: &mut Vec<u8>, addr: u32, value: u32) {
    // C7 /0 disp32, imm32 (mod=00, rm=101 => absolute disp32)
    code.extend_from_slice(&[0xC7, 0x05]);
    push_u32(code, addr);
    push_u32(code, value);
}

/// Baut einen Flat-32-Gast, der 32x32 RGBA-Pixel bei 0x4000 schreibt
/// ("BRUH"-Balken) und dann MMIO-Present auslöst.
fn build_framebuffer_payload() -> Vec<u8> {
    build_framebuffer_payload_with_pitch(128, 128)
}

fn build_framebuffer_readback_payload() -> Vec<u8> {
    let mut code = Vec::new();
    // Programmier Scanout + Present
    emit_mov_m32_imm32(&mut code, 0x0001_0004, 0x0000_4000); // FB_GPA_LO
    emit_mov_m32_imm32(&mut code, 0x0001_000C, 32);          // WIDTH
    emit_mov_m32_imm32(&mut code, 0x0001_0010, 16);          // HEIGHT
    emit_mov_m32_imm32(&mut code, 0x0001_0014, 128);         // PITCH
    emit_mov_m32_imm32(&mut code, 0x0001_0000, 1);           // CONTROL = present
    // Read back present_count (control reg) -> AL, emit to debugcon
    code.extend_from_slice(&[0xA1, 0x00, 0x00, 0x01, 0x00]); // mov eax, [0x00010000]
    code.extend_from_slice(&[0xE6, 0xE9]); // out 0xE9, al
    // Read back pitch -> AL, emit to debugcon
    code.extend_from_slice(&[0xA1, 0x14, 0x00, 0x01, 0x00]); // mov eax, [0x00010014]
    code.extend_from_slice(&[0xE6, 0xE9]); // out 0xE9, al
    // Read back width -> AL, emit to debugcon
    code.extend_from_slice(&[0xA1, 0x0C, 0x00, 0x01, 0x00]); // mov eax, [0x0001000C]
    code.extend_from_slice(&[0xE6, 0xE9]); // out 0xE9, al
    code.push(0xF4); // hlt
    code
}

fn build_framebuffer_payload_with_pitch(draw_pitch: u32, declared_pitch: u32) -> Vec<u8> {
    let mut code = Vec::new();
    let width = 32u32;
    let height = 32u32;
    let row_dwords = draw_pitch / 4;

    // Hintergrund zeilenweise füllen (pitch-aware).
    for row in 0..height {
        let addr = 0x4000 + row * draw_pitch;
        code.extend_from_slice(&[0xbf]); // mov edi, addr
        push_u32(&mut code, addr);
        code.extend_from_slice(&[0xb9]); // mov ecx, row_dwords
        push_u32(&mut code, row_dwords);
        code.extend_from_slice(&[0xb8]); // mov eax, bg
        push_u32(&mut code, 0xff18_1010);
        code.extend_from_slice(&[0xf3, 0xab]); // rep stosd
    }

    // Vier farbige Balken als "BRUH"-Markierung.
    let bars: &[(u32, u32, u32)] = &[
        (2, 5, 0xffff_cc66),  // B
        (9, 5, 0xff44_99ff),  // R
        (16, 5, 0xff66_ff99), // U
        (23, 5, 0xffcc_66ff), // H
    ];
    for (x, w, color) in bars {
        for row in 8u32..24u32 {
            let addr = 0x4000 + row * draw_pitch + x * 4;
            // mov edi, addr
            code.extend_from_slice(&[0xbf]);
            push_u32(&mut code, addr);
            // mov ecx, w
            code.extend_from_slice(&[0xb9]);
            push_u32(&mut code, *w);
            // mov eax, color
            code.extend_from_slice(&[0xb8]);
            push_u32(&mut code, *color);
            // rep stosd
            code.extend_from_slice(&[0xf3, 0xab]);
        }
    }

    // Scanout programmieren und Present triggern.
    emit_mov_m32_imm32(&mut code, 0x0001_0004, 0x0000_4000); // FB_GPA_LO
    emit_mov_m32_imm32(&mut code, 0x0001_000C, width);       // WIDTH
    emit_mov_m32_imm32(&mut code, 0x0001_0010, height);      // HEIGHT
    emit_mov_m32_imm32(&mut code, 0x0001_0014, declared_pitch); // PITCH
    emit_mov_m32_imm32(&mut code, 0x0001_0000, 1);           // CONTROL = present
    code.push(0xf4);
    code
}

fn write_u64(ram: &mut [u8], offset: usize, value: u64) {
    ram[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Initialisiert Gast-RAM für den gewählten Modus.
pub(super) fn setup(ram: &mut [u8], mode: GuestMode) {
    debug_assert_eq!(ram.len(), RAM_SIZE);

    if mode.is_long() {
        // A (Bit 5) und D (Bit 6) sind vorbesetzt. Auch wenn GpaAccessFaultExit
        // aus ist, hält das die Page Tables stabil und dokumentiert die Absicht.
        write_u64(ram, PML4, (PDPT as u64) | 0x63);
        write_u64(ram, PDPT, (PD as u64) | 0x63);
        // PS=1 (Bit 7), RW=1, P=1, A|D=1 → 2 MiB Identity-Mapping bei 0x0.
        write_u64(ram, PD, 0xe3);
    }

    let payload = mode.payload();
    ram[CODE..CODE + payload.len()].copy_from_slice(&payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat32_payload_ist_erwartet() {
        assert_eq!(PAYLOAD_FLAT32_MMIO.len(), 12);
        assert_eq!(PAYLOAD_FLAT32_MMIO[0], 0xb8);
        assert_eq!(PAYLOAD_FLAT32_MMIO[5], 0xc7);
        assert_eq!(PAYLOAD_FLAT32_MMIO[11], 0xf4);
    }

    #[test]
    fn long64_payload_ist_erwartet() {
        assert_eq!(PAYLOAD_LONG64_MMIO.len(), 17);
        assert_eq!(PAYLOAD_LONG64_MMIO[0], 0x48);
        assert_eq!(PAYLOAD_LONG64_MMIO[10], 0xc7);
        assert_eq!(PAYLOAD_LONG64_MMIO[16], 0xf4);
    }

    #[test]
    fn hypercall_payload_ist_erwartet() {
        assert_eq!(PAYLOAD_FLAT32_HYPERCALL, &[0xb8, 0x37, 0x13, 0x00, 0x00, 0x0f, 0x01, 0xc1, 0xf4]);
    }

    #[test]
    fn io_payload_ist_erwartet() {
        assert_eq!(PAYLOAD_FLAT32_IO, &[0xb0, 0x7f, 0xe6, 0x42, 0xf4]);
    }

    #[test]
    fn debugcall_payload_ist_erwartet() {
        assert_eq!(PAYLOAD_FLAT32_DEBUGCALL, &[0xb0, 0x01, 0xe6, 0xfd, 0xf4]);
    }

    #[test]
    fn debugcall_abi_payload_ist_erwartet() {
        assert_eq!(
            PAYLOAD_FLAT32_DEBUGCALL_ABI,
            &[0xb0, 0x02, 0xe6, 0xfd, 0xe4, 0xfd, 0xe6, 0xe9, 0xf4]
        );
    }

    #[test]
    fn debugcall_arg_payload_ist_erwartet() {
        assert_eq!(
            PAYLOAD_FLAT32_DEBUGCALL_ARG,
            &[0xb8, 0x41, 0x00, 0x00, 0x00, 0xe7, 0xfc, 0xb0, 0x03, 0xe6, 0xfd, 0xe4, 0xfd, 0xe6, 0xe9, 0xf4]
        );
    }

    #[test]
    fn framebuffer_payload_endet_mit_mmio_und_hlt() {
        let payload = build_framebuffer_payload();
        assert!(payload.len() > 32);
        // Letzte Instruktion: mov dword [0x00010000], 1 ; hlt
        assert_eq!(
            &payload[payload.len() - 11..],
            &[0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0xf4]
        );
    }

    #[test]
    fn flat32_setup_schreibt_nur_code() {
        let mut ram = vec![0u8; RAM_SIZE];
        setup(&mut ram, GuestMode::Flat32Mmio);
        assert_eq!(&ram[CODE..CODE + PAYLOAD_FLAT32_MMIO.len()], PAYLOAD_FLAT32_MMIO);
        assert_eq!(&ram[PML4..PML4 + 8], &[0u8; 8]);
    }

    #[test]
    fn long64_setup_schreibt_page_tables() {
        let mut ram = vec![0u8; RAM_SIZE];
        setup(&mut ram, GuestMode::Long64Mmio);
        assert_eq!(u64::from_le_bytes(ram[PML4..PML4 + 8].try_into().unwrap()), (PDPT as u64) | 0x63);
        assert_eq!(u64::from_le_bytes(ram[PDPT..PDPT + 8].try_into().unwrap()), (PD as u64) | 0x63);
        assert_eq!(u64::from_le_bytes(ram[PD..PD + 8].try_into().unwrap()), 0xe3);
        assert_eq!(&ram[CODE..CODE + PAYLOAD_LONG64_MMIO.len()], PAYLOAD_LONG64_MMIO);
    }

    #[test]
    fn framebuffer_padded_payload_setzt_pitch_256() {
        let payload = build_framebuffer_payload_with_pitch(256, 256);
        assert!(payload.ends_with(&[0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0xf4]));
        // Pitch-Register write: mov dword [0x00010014], 256
        let needle = [0xC7, 0x05, 0x14, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00];
        assert!(payload.windows(needle.len()).any(|w| w == needle));
    }

    #[test]
    fn framebuffer_bad_pitch_payload_setzt_pitch_64() {
        let payload = build_framebuffer_payload_with_pitch(128, 64);
        // Pitch-Register write: mov dword [0x00010014], 64
        let needle = [0xC7, 0x05, 0x14, 0x00, 0x01, 0x00, 0x40, 0x00, 0x00, 0x00];
        assert!(payload.windows(needle.len()).any(|w| w == needle));
    }

    #[test]
    fn framebuffer_readback_payload_enthaelt_mmio_reads() {
        let payload = build_framebuffer_readback_payload();
        // mov eax, [0x00010000]
        let read_ctrl = [0xA1, 0x00, 0x00, 0x01, 0x00];
        // mov eax, [0x00010014]
        let read_pitch = [0xA1, 0x14, 0x00, 0x01, 0x00];
        assert!(payload.windows(read_ctrl.len()).any(|w| w == read_ctrl));
        assert!(payload.windows(read_pitch.len()).any(|w| w == read_pitch));
        assert_eq!(*payload.last().unwrap(), 0xF4);
    }
}
