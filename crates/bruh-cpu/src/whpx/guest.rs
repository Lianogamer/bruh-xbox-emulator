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
    0xf4, // hlt
];

/// Flat-32: Debugcall arg port + EchoArg + DebugCon emit.
/// mov eax, 'A'; out 0xfc,eax; mov al,3; out 0xfd,al; in al,0xfd; out 0xe9,al; hlt
pub(super) const PAYLOAD_FLAT32_DEBUGCALL_ARG: &[u8] = &[
    0xb8, 0x41, 0x00, 0x00, 0x00, // mov eax, 0x41
    0xe7, 0xfc, // out 0xfc, eax (arg0)
    0xb0, 0x03, // mov al, 3 (EchoArg)
    0xe6, 0xfd, // out 0xfd, al
    0xe4, 0xfd, // in  al, 0xfd
    0xe6, 0xe9, // out 0xe9, al
    0xf4, // hlt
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
    Flat32SyscallSmoke,
    Flat32KernelHello,
    Flat32GpuMmio,
    Flat32BootInfoSmoke,
    Flat32MountInfoSmoke,
    Flat32MountSyscallSmoke,
    Flat32OpenMountBlockedSmoke,
    Flat32HomebrewKernelDemo,
    Flat32Phase5Demo,
    Flat32SchedDemo,
    Flat32VfsListDemo,
    Flat32VfsReadDemo,
    Flat32Xex2ComboDemo,
    Flat32RelocSchedVfsXamDemo,
    Flat32VfsWriteBlockDemo,
    Flat32ImportRelocComboDemo,
    Flat32StubHashTraceDemo,
    Flat32UnknownStubHashDemo,
    Flat32StubHashTwoDemo,
    Flat32StubHashNamedOrdinalDemo,
    Flat32StubInfoNamedOrdinalDemo,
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
            Self::Flat32SyscallSmoke => build_syscall_smoke_payload(),
            Self::Flat32KernelHello => build_kernel_hello_payload(),
            Self::Flat32GpuMmio => build_gpu_mmio_payload(),
            Self::Flat32BootInfoSmoke => build_bootinfo_smoke_payload(),
            Self::Flat32MountInfoSmoke => build_mountinfo_smoke_payload(),
            Self::Flat32MountSyscallSmoke => build_mount_syscall_smoke_payload(),
            Self::Flat32OpenMountBlockedSmoke => build_openmount_blocked_smoke_payload(),
            Self::Flat32HomebrewKernelDemo => build_homebrew_kernel_demo_payload(),
            Self::Flat32Phase5Demo => build_phase5_demo_payload(),
            Self::Flat32SchedDemo => build_sched_demo_payload(),
            Self::Flat32VfsListDemo => build_vfs_list_demo_payload(),
            Self::Flat32VfsReadDemo => build_vfs_read_demo_payload(),
            Self::Flat32Xex2ComboDemo => build_xex2_combo_demo_payload(),
            Self::Flat32RelocSchedVfsXamDemo => build_reloc_sched_vfs_xam_demo_payload(),
            Self::Flat32VfsWriteBlockDemo => build_vfs_write_block_demo_payload(),
            Self::Flat32ImportRelocComboDemo => build_import_reloc_combo_demo_payload(),
            Self::Flat32StubHashTraceDemo => build_stub_hash_trace_demo_payload(),
            Self::Flat32UnknownStubHashDemo => build_unknown_stub_hash_demo_payload(),
            Self::Flat32StubHashTwoDemo => build_stub_hash_two_demo_payload(),
            Self::Flat32StubHashNamedOrdinalDemo => build_stub_hash_named_ordinal_demo_payload(),
            Self::Flat32StubInfoNamedOrdinalDemo => build_stub_info_named_ordinal_demo_payload(),
        }
    }

    pub(super) fn is_long(self) -> bool {
        matches!(self, Self::Long64Mmio)
    }
}

/// Baut einen Flat-32-Gast, der 32x32 RGBA-Pixel bei 0x4000 schreibt
/// ("BRUH"-Balken) und dann MMIO-Present auslöst.
fn build_framebuffer_payload() -> Vec<u8> {
    build_framebuffer_payload_with_pitch(128, 128)
}

fn build_framebuffer_readback_payload() -> Vec<u8> {
    let mut a = super::guest_sdk::GuestAsm::new();
    // Programmier Scanout + Present
    a.present_configure_rgba8(0x0000_4000, 32, 16, 128)
        .present_trigger();
    // Read back present_count (control reg) -> AL, emit to debugcon
    a.mov_eax_m32_abs(0x0001_0000).debugcon_emit_al();
    // Read back pitch -> AL, emit to debugcon
    a.mov_eax_m32_abs(0x0001_0014).debugcon_emit_al();
    // Read back width -> AL, emit to debugcon
    a.mov_eax_m32_abs(0x0001_000C).debugcon_emit_al();
    a.hlt();
    a.into_bytes()
}

fn build_framebuffer_payload_with_pitch(draw_pitch: u32, declared_pitch: u32) -> Vec<u8> {
    let mut a = super::guest_sdk::GuestAsm::new();
    let width = 32u32;
    let height = 32u32;
    let row_dwords = draw_pitch / 4;

    // Hintergrund zeilenweise füllen (pitch-aware).
    for row in 0..height {
        let addr = 0x4000 + row * draw_pitch;
        a.mov_edi_imm32(addr)
            .mov_ecx_imm32(row_dwords)
            .mov_eax_imm32(0xff18_1010)
            .rep_stosd();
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
            a.mov_edi_imm32(addr)
                .mov_ecx_imm32(*w)
                .mov_eax_imm32(*color)
                .rep_stosd();
        }
    }

    // Scanout programmieren und Present triggern.
    a.present_configure_rgba8(0x0000_4000, width, height, declared_pitch)
        .present_trigger()
        .hlt();
    a.into_bytes()
}

/// Flat-32-Gast: Syscall-Port POC (Alloc + CreateEvent + SetEvent).
/// Schreibt Status/Ergebnis-Marker nach DebugCon.
fn build_openmount_blocked_smoke_payload() -> Vec<u8> {
    // OpenMount(index=0) on a key-required mount -> status should be unsupported(5)
    vec![
        0xB8, 0, 0, 0, 0, // mov eax, 0 (index)
        0xE7, 0xE1, // out 0xE1, eax (arg0)
        0xB8, 17, 0, 0, 0, // mov eax, 17 (OpenMount)
        0xE7, 0xE0, // out 0xE0, eax (op)
        0xE5, 0xE4, // in eax, 0xE4 (status)
        0xE6, 0xE9, // out 0xE9, al
        0xF4, // hlt
    ]
}

fn build_mount_syscall_smoke_payload() -> Vec<u8> {
    // GetMountCount(op=13) -> al
    // GetMountField(index=1,field=0 flags)(op=14) -> al
    // GetMountHandle(index=0)(op=15) -> handle; GetObjectKind(handle)(op=16) -> al (5=VfsMount)
    vec![
        0xB8, 13, 0, 0, 0, // mov eax, 13
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0
        0xE6, 0xE9, // out 0xE9, al (count)
        0xB8, 1, 0, 0, 0, // mov eax, 1 (index)
        0xE7, 0xE1, // out 0xE1, eax (arg0)
        0xB8, 0, 0, 0, 0, // mov eax, 0 (field=flags)
        0xE7, 0xE2, // out 0xE2, eax (arg1)
        0xB8, 14, 0, 0, 0, // mov eax, 14 (op)
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0
        0xE6, 0xE9, // out 0xE9, al (flags)
        0xB8, 0, 0, 0, 0, // mov eax, 0 (index)
        0xE7, 0xE1, // out 0xE1, eax (arg0)
        0xB8, 15, 0, 0, 0, // mov eax, 15 (GetMountHandle)
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0 (handle)
        0xE7, 0xE1, // out 0xE1, eax (arg0 = handle)
        0xB8, 16, 0, 0, 0, // mov eax, 16 (GetObjectKind)
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0
        0xE6, 0xE9, // out 0xE9, al (kind tag)
        // GetMountField(index=0, field=4 blocked_reason) -> should be 0
        0xB8, 0, 0, 0, 0, // mov eax, 0 (index)
        0xE7, 0xE1, // out 0xE1, eax (arg0)
        0xB8, 4, 0, 0, 0, // mov eax, 4 (field=blocked_reason)
        0xE7, 0xE2, // out 0xE2, eax (arg1)
        0xB8, 14, 0, 0, 0, // mov eax, 14 (GetMountField)
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0
        0xE6, 0xE9, // out 0xE9, al (blocked_reason)
        // OpenMount(index=0) -> returns mount handle (1 in this setup)
        0xB8, 0, 0, 0, 0, // mov eax, 0 (index)
        0xE7, 0xE1, // out 0xE1, eax (arg0)
        0xB8, 17, 0, 0, 0, // mov eax, 17 (OpenMount)
        0xE7, 0xE0, // out 0xE0, eax
        0xE5, 0xE0, // in eax, 0xE0
        0xE6, 0xE9, // out 0xE9, al (handle low byte)
        0xF4, // hlt
    ]
}

fn build_mountinfo_smoke_payload() -> Vec<u8> {
    // Liest BootInfo mount_count/mount_table_gpa + ersten Mount-Eintrag.
    vec![
        0xA0, 0x54, 0x60, 0x00, 0x00, // mov al,[0x6054] mount_count
        0xE6, 0xE9, 0xA0, 0x38, 0x60, 0x00, 0x00, // mov al,[0x6038] mount_table_gpa low byte
        0xE6, 0xE9, 0xA0, 0x00, 0x61, 0x00, 0x00, // mov al,[0x6100] kind_len low byte
        0xE6, 0xE9, 0xA0, 0x08, 0x61, 0x00, 0x00, // mov al,[0x6108] first char of kind
        0xE6, 0xE9, 0xF4,
    ]
}

fn build_bootinfo_smoke_payload() -> Vec<u8> {
    // Liest BootInfo v2 @0x6000: gibt version, 'B','R', entry-low-byte, gpu_mmio_base-low-byte aus.
    vec![
        0xA0, 0x08, 0x60, 0x00, 0x00, // mov al, [0x6008] version
        0xE6, 0xE9, 0xA0, 0x00, 0x60, 0x00, 0x00, // mov al, [0x6000] 'B'
        0xE6, 0xE9, 0xA0, 0x01, 0x60, 0x00, 0x00, // mov al, [0x6001] 'R'
        0xE6, 0xE9, 0xA0, 0x20, 0x60, 0x00, 0x00, // mov al, [0x6020] entry low byte
        0xE6, 0xE9, 0xA0, 0x40, 0x60, 0x00, 0x00, // mov al, [0x6040] gpu_mmio_base low byte
        0xE6, 0xE9, 0xF4,
    ]
}

fn build_gpu_mmio_payload() -> Vec<u8> {
    // POC: 2 Frames/2 Doorbells -> beweist Mid-Run-Servicing.
    fn t3(op: u32, count: u32) -> u32 {
        (1u32 << 30) | ((count & 0x3fff) << 16) | ((op & 0xff) << 8)
    }
    let green: u32 = u32::from_le_bytes([0x20, 0x60, 0x20, 0xff]);
    let white: u32 = u32::from_le_bytes([0xf0, 0xf0, 0xf0, 0xff]);
    let red: u32 = u32::from_le_bytes([0xd0, 0x30, 0x30, 0xff]);
    let blue: u32 = u32::from_le_bytes([0x30, 0x60, 0xd0, 0xff]);
    let cmds1: Vec<u32> = vec![
        t3(0x10, 1),
        green,
        t3(0x11, 5),
        20,
        20,
        120,
        80,
        white,
        t3(0x11, 5),
        60,
        50,
        40,
        30,
        red,
        t3(0x20, 0),
    ];
    let cmds2: Vec<u32> = vec![
        t3(0x11, 5),
        10,
        10,
        30,
        30,
        blue,
        t3(0x20, 0),
        t3(0x30, 1),
        0x77, // FENCE(0x77)
    ];
    let mut code: Vec<u8> = Vec::new();
    let mov_eax = |code: &mut Vec<u8>, v: u32| {
        code.push(0xB8);
        code.extend_from_slice(&v.to_le_bytes());
    };
    let mov_abs_eax = |code: &mut Vec<u8>, addr: u32| {
        code.push(0xA3);
        code.extend_from_slice(&addr.to_le_bytes());
    };
    // cmd buffer 1 @ 0x3000
    for (i, dw) in cmds1.iter().enumerate() {
        mov_eax(&mut code, *dw);
        mov_abs_eax(&mut code, 0x3000 + (i as u32) * 4);
    }
    // cmd buffer 2 @ 0x3400
    for (i, dw) in cmds2.iter().enumerate() {
        mov_eax(&mut code, *dw);
        mov_abs_eax(&mut code, 0x3400 + (i as u32) * 4);
    }
    // submit 1
    mov_eax(&mut code, 0x3000);
    mov_abs_eax(&mut code, 0x0002_0000);
    mov_eax(&mut code, 0);
    mov_abs_eax(&mut code, 0x0002_0004);
    mov_eax(&mut code, cmds1.len() as u32);
    mov_abs_eax(&mut code, 0x0002_0008);
    mov_eax(&mut code, 1);
    mov_abs_eax(&mut code, 0x0002_000C);
    // submit 2
    mov_eax(&mut code, 0x3400);
    mov_abs_eax(&mut code, 0x0002_0000);
    mov_eax(&mut code, 0);
    mov_abs_eax(&mut code, 0x0002_0004);
    mov_eax(&mut code, cmds2.len() as u32);
    mov_abs_eax(&mut code, 0x0002_0008);
    mov_eax(&mut code, 1);
    mov_abs_eax(&mut code, 0x0002_000C);
    // read completed_fence -> debugcon (low byte, expect 0x77)
    code.push(0xA1);
    code.extend_from_slice(&0x0002_0038u32.to_le_bytes()); // mov eax,[abs]
    code.push(0xE6);
    code.push(0xE9); // out 0xE9, al
    code.push(0xF4); // hlt
    code
}

fn build_homebrew_kernel_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // Alloc(0x80, 0x10)
    a.syscall_call_store_result(SYSCALL_OP_ALLOC, 0x80, 0x10, 0x5000);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // CreateThread(entry=0x1111, stack=0x9000) -> handle
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x1111, 0x9000, 0x5004);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // CreateEvent(auto_reset=0) -> handle
    a.syscall_call_store_result(SYSCALL_OP_CREATE_EVENT, 0, 0, 0x5008);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // SetEvent(handle)
    a.syscall_set_arg0_from_mem(0x5008);
    a.syscall_invoke(SYSCALL_OP_SET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // WaitEventPoll(handle) -> 0 (signaled)
    a.syscall_set_arg0_from_mem(0x5008);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // GetMountFileCount(mount=0) -> 1
    a.syscall_call_store_result(SYSCALL_OP_GET_MOUNT_FILE_COUNT, 0, 0, 0x5010);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1

    // OpenMountFile(mount=0,file=0) -> handle
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x500C);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // ReadFile(handle, offset=0, len=4) -> "HELL"
    a.syscall_set_arg0_from_mem(0x500C);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(4);
    a.syscall_invoke(SYSCALL_OP_READ_FILE);
    a.syscall_read_result_eax();
    a.mov_m32_abs_eax(0x5020);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // Close handles (file, event, thread)
    a.syscall_set_arg0_from_mem(0x500C);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_set_arg0_from_mem(0x5008);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_set_arg0_from_mem(0x5004);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // ExitThread(0)
    a.syscall_set_arg0(0);
    a.syscall_invoke(SYSCALL_OP_EXIT_THREAD);
    a.hlt();
    a.into_bytes()
}

fn build_syscall_smoke_payload() -> Vec<u8> {
    let mut a = super::guest_sdk::GuestAsm::new();
    // Alloc(size=0x20, align=0x10) op=1
    a.mov_eax_imm32(0x20).out_imm8_eax(0xE1); // arg0
    a.mov_eax_imm32(0x10).out_imm8_eax(0xE2); // arg1
    a.mov_eax_imm32(1).out_imm8_eax(0xE0); // op
    a.in_al_imm8(0xE4); // status
    a.debugcon_emit_al();

    // CreateEvent(auto_reset=0) op=4
    a.mov_eax_imm32(0).out_imm8_eax(0xE1);
    a.mov_eax_imm32(4).out_imm8_eax(0xE0);
    a.in_eax_imm8(0xE0); // result = handle
    a.mov_m32_abs_eax(0x5000);
    a.in_al_imm8(0xE4); // status
    a.debugcon_emit_al();

    // SetEvent(handle) op=5
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(0xE1);
    a.mov_eax_imm32(5).out_imm8_eax(0xE0);
    a.in_al_imm8(0xE4);
    a.debugcon_emit_al();

    a.hlt();
    a.into_bytes()
}

/// Vertikaler Slice: Guest -> Kernel(Syscalls) -> Output (DebugCon + Framebuffer).
fn build_kernel_hello_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // 1) Kernel: Heap alloc
    a.syscall_call_status(SYSCALL_OP_ALLOC, 0x100, 0x10);
    a.debugcon_emit_al(); // status

    // 2) Kernel: CreateEvent
    a.syscall_set_arg0(0);
    a.syscall_invoke(SYSCALL_OP_CREATE_EVENT);
    a.syscall_read_result_eax();
    a.mov_m32_abs_eax(0x5000); // handle
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // 3) WaitEventPoll (expect not signaled => 1)
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1

    // 4) SetEvent(handle)
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_SET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // 5) WaitEventPoll (expect signaled => 0)
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 0

    // 6) Semaphore: create(0,2), release(+1), wait_poll(acquire), wait_poll(empty)
    a.syscall_set_arg0(0);
    a.syscall_set_arg1(2);
    a.syscall_invoke(SYSCALL_OP_CREATE_SEMAPHORE);
    a.syscall_read_result_eax();
    a.mov_m32_abs_eax(0x5004);
    a.mov_eax_m32_abs(0x5004);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_set_arg1(1);
    a.syscall_invoke(SYSCALL_OP_RELEASE_SEMAPHORE);
    a.mov_eax_m32_abs(0x5004);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_WAIT_SEMAPHORE_POLL);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 0 acquired
    a.mov_eax_m32_abs(0x5004);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_WAIT_SEMAPHORE_POLL);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1 empty

    // 7) Lifecycle: ResetEvent + CloseHandle + invalid-handle error path
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_RESET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1 (reset)
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.mov_eax_m32_abs(0x5000);
    a.out_imm8_eax(SYSCALL_PORT_ARG0);
    a.syscall_invoke(SYSCALL_OP_SET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 1 (invalid handle)

    // 8) Output: DebugCon text
    a.debugcon_print("KERNEL OK\n");

    // 8) Output: kleines Framebuffer (16x16) füllen und presenten
    for row in 0..16u32 {
        let addr = 0x4000 + row * 64;
        a.mov_edi_imm32(addr)
            .mov_ecx_imm32(16)
            .mov_eax_imm32(0xff22_8844)
            .rep_stosd();
    }
    a.mov_eax_imm32(0xffff_ff00);
    a.mov_m32_abs_eax(0x4000);
    a.present_configure_rgba8(0x4000, 16, 16, 64)
        .present_trigger()
        .hlt();
    a.into_bytes()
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
        assert_eq!(
            PAYLOAD_FLAT32_HYPERCALL,
            &[0xb8, 0x37, 0x13, 0x00, 0x00, 0x0f, 0x01, 0xc1, 0xf4]
        );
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
            &[
                0xb8, 0x41, 0x00, 0x00, 0x00, 0xe7, 0xfc, 0xb0, 0x03, 0xe6, 0xfd, 0xe4, 0xfd, 0xe6,
                0xe9, 0xf4
            ]
        );
    }

    #[test]
    fn framebuffer_payload_endet_mit_mmio_und_hlt() {
        let payload = build_framebuffer_payload();
        assert!(payload.len() > 32);
        // Letzte Instruktion: mov dword [0x00010000], 1 ; hlt
        assert_eq!(
            &payload[payload.len() - 11..],
            &[
                0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0xf4
            ]
        );
    }

    #[test]
    fn flat32_setup_schreibt_nur_code() {
        let mut ram = vec![0u8; RAM_SIZE];
        setup(&mut ram, GuestMode::Flat32Mmio);
        assert_eq!(
            &ram[CODE..CODE + PAYLOAD_FLAT32_MMIO.len()],
            PAYLOAD_FLAT32_MMIO
        );
        assert_eq!(&ram[PML4..PML4 + 8], &[0u8; 8]);
    }

    #[test]
    fn long64_setup_schreibt_page_tables() {
        let mut ram = vec![0u8; RAM_SIZE];
        setup(&mut ram, GuestMode::Long64Mmio);
        assert_eq!(
            u64::from_le_bytes(ram[PML4..PML4 + 8].try_into().unwrap()),
            (PDPT as u64) | 0x63
        );
        assert_eq!(
            u64::from_le_bytes(ram[PDPT..PDPT + 8].try_into().unwrap()),
            (PD as u64) | 0x63
        );
        assert_eq!(
            u64::from_le_bytes(ram[PD..PD + 8].try_into().unwrap()),
            0xe3
        );
        assert_eq!(
            &ram[CODE..CODE + PAYLOAD_LONG64_MMIO.len()],
            PAYLOAD_LONG64_MMIO
        );
    }

    #[test]
    fn framebuffer_padded_payload_setzt_pitch_256() {
        let payload = build_framebuffer_payload_with_pitch(256, 256);
        assert!(payload.ends_with(&[
            0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0xf4
        ]));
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

    #[test]
    fn sdk_builder_erzeugt_gleiche_debugcall_payloads() {
        use super::super::guest_sdk::{DEBUGCALL_ECHO_ARG, DEBUGCALL_GET_API_VERSION, GuestAsm};

        let mut abi = GuestAsm::new();
        abi.debugcall_and_emit_al(DEBUGCALL_GET_API_VERSION).hlt();
        assert_eq!(abi.bytes(), PAYLOAD_FLAT32_DEBUGCALL_ABI);

        let mut arg = GuestAsm::new();
        arg.debugcall_with_arg0_and_emit_al(DEBUGCALL_ECHO_ARG, 0x41)
            .hlt();
        assert_eq!(arg.bytes(), PAYLOAD_FLAT32_DEBUGCALL_ARG);
    }
}

fn build_phase5_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // XAM: title id stub (field 1) -> status 0, low byte of result 0x48 ('H')
    a.syscall_call_status(SYSCALL_OP_GET_XAM_INFO, 1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // Alloc(0x80, align 0x10) -> status 0
    a.syscall_call_status(SYSCALL_OP_ALLOC, 0x80, 0x10);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CreateEvent(auto_reset=1) store handle at 0x8100
    a.syscall_call_store_result(SYSCALL_OP_CREATE_EVENT, 1, 0, 0x8100);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // SetEvent(handle)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_SET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // WaitEventPoll(handle) -> status 0, result 0
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetMountCount() -> status 0, result 0 (no mounts in this demo)
    a.syscall_call0_status(SYSCALL_OP_GET_MOUNT_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // XAM: user id stub (field 2) -> status 0, result 1
    a.syscall_call_status(SYSCALL_OP_GET_XAM_INFO, 2, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // Yield -> status 0
    a.syscall_call0_status(SYSCALL_OP_YIELD);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // MmReserve(base=0x300000,size=0x1000,protect=RW=3)
    a.syscall_set_arg0(0x0030_0000);
    a.syscall_set_arg1(0x1000);
    a.syscall_set_arg2(3);
    a.syscall_invoke(SYSCALL_OP_MM_RESERVE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // MmQueryProtect(0x300000) -> protect 3
    a.syscall_call_status(SYSCALL_OP_MM_QUERY_PROTECT, 0x0030_0000, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // SchedNext() -> 0 (no ready thread)
    a.syscall_call0_status(SYSCALL_OP_SCHED_NEXT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_sched_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // CreateThread -> h1 @0x8100
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x1000, 0x8000, 0x8100);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.mov_eax_m32_abs(0x8100);
    a.debugcon_emit_al(); // h1 id (1)

    // CreateThread -> h2 @0x8104
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x2000, 0x9000, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.mov_eax_m32_abs(0x8104);
    a.debugcon_emit_al(); // h2 id (2)

    // SetCurrentThread(h1)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_SET_CURRENT_THREAD);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // SchedEnqueue(h2)
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_SCHED_ENQUEUE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // Yield -> should switch to h2
    a.syscall_call0_status(SYSCALL_OP_YIELD);
    a.debugcon_emit_al(); // status 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // next handle = h2 (2)

    // GetCurrentThread -> h2
    a.syscall_call0_status(SYSCALL_OP_GET_CURRENT_THREAD);
    a.debugcon_emit_al(); // status 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // h2

    // Yield -> should switch back to h1
    a.syscall_call0_status(SYSCALL_OP_YIELD);
    a.debugcon_emit_al(); // status 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // h1

    // GetCurrentThread -> h1
    a.syscall_call0_status(SYSCALL_OP_GET_CURRENT_THREAD);
    a.debugcon_emit_al(); // status 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // h1

    a.hlt();
    a.bytes().to_vec()
}

fn build_vfs_list_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // GetMountCount -> status, result
    a.syscall_call0_status(SYSCALL_OP_GET_MOUNT_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetMountFileCount(mount=0)
    a.syscall_call_status(SYSCALL_OP_GET_MOUNT_FILE_COUNT, 0, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetMountFileInfo(mount=0,file=0,field=0=size)
    a.syscall_set_arg0(0);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(0);
    a.syscall_invoke(SYSCALL_OP_GET_MOUNT_FILE_INFO);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetMountFileInfo(mount=0,file=0,field=1=name_len)
    a.syscall_set_arg0(0);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(1);
    a.syscall_invoke(SYSCALL_OP_GET_MOUNT_FILE_INFO);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // OpenMountFile(mount=0,file=0) -> store handle
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8100);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // GetFileStat(handle)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_FILE_STAT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // low byte of size

    // CloseHandle(handle)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_vfs_read_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // OpenMount(0) -> store handle @0x8100
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT, 0, 0, 0x8100);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // GetMountFileCount(0) -> status, count
    a.syscall_call_status(SYSCALL_OP_GET_MOUNT_FILE_COUNT, 0, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1

    // OpenMountFile(0,0) -> store file handle @0x8104
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // GetFileStat(file) -> status, size low byte
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_GET_FILE_STAT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 5

    // ReadFile(file, offset=0, len=1) 4 times -> emit data bytes
    for off in 0u32..4 {
        a.syscall_set_arg0_from_mem(0x8104);
        a.syscall_set_arg1(off);
        a.syscall_set_arg2(1);
        a.syscall_invoke(SYSCALL_OP_READ_FILE);
        a.syscall_read_status_al();
        a.debugcon_emit_al(); // 0
        a.syscall_read_result_eax();
        a.debugcon_emit_al(); // data byte
    }

    // CloseHandle(file)
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    a.hlt();
    a.bytes().to_vec()
}

fn build_xex2_combo_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // XAM title id (field 1) -> status, low byte
    a.syscall_call_status(SYSCALL_OP_GET_XAM_INFO, 1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetMountCount -> status, count
    a.syscall_call0_status(SYSCALL_OP_GET_MOUNT_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // OpenMountFile(0,0) -> store handle @0x8104
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // ReadFile(handle,0,1) and (1,1)
    for off in 0u32..2 {
        a.syscall_set_arg0_from_mem(0x8104);
        a.syscall_set_arg1(off);
        a.syscall_set_arg2(1);
        a.syscall_invoke(SYSCALL_OP_READ_FILE);
        a.syscall_read_status_al();
        a.debugcon_emit_al();
        a.syscall_read_result_eax();
        a.debugcon_emit_al();
    }

    // MmReserve + MmQueryProtect
    a.syscall_set_arg0(0x0030_0000);
    a.syscall_set_arg1(0x1000);
    a.syscall_set_arg2(3);
    a.syscall_invoke(SYSCALL_OP_MM_RESERVE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_call_status(SYSCALL_OP_MM_QUERY_PROTECT, 0x0030_0000, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // CloseHandle
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_reloc_sched_vfs_xam_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // XAM title id (field 1) -> status, low byte
    a.syscall_call_status(SYSCALL_OP_GET_XAM_INFO, 1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // CreateThread(entry=0x1000, stack=0x8000) -> store handle @0x8100
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x1000, 0x8000, 0x8100);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // SetCurrentThread(handle)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_SET_CURRENT_THREAD);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // SleepTicks(1)
    a.syscall_set_arg0(1);
    a.syscall_invoke(SYSCALL_OP_SLEEP_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // GetThreadWaitReason(handle) -> should be 2 (sleep_ticks)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_REASON);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetThreadWaitTicks(handle) -> status, ticks
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // PumpTicks(1) -> status, woken
    a.syscall_set_arg0(1);
    a.syscall_invoke(SYSCALL_OP_PUMP_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetThreadWaitReason(handle) -> should be 0 (none)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_REASON);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetThreadWaitTicks(handle) -> 0
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // OpenMountFile(0,0) -> store handle @0x8104
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // ReadFile(handle,0,1)
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(1);
    a.syscall_invoke(SYSCALL_OP_READ_FILE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // CloseHandle
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_vfs_write_block_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // OpenMount(0) -> status
    a.syscall_call_status(SYSCALL_OP_OPEN_MOUNT, 0, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // OpenMountFile(0,0) -> store handle @0x8104
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // WriteFile(handle,0,'X') -> should fail read-only
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(b'X' as u32);
    a.syscall_invoke(SYSCALL_OP_WRITE_FILE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 5 (Unsupported)

    // OpenMountFile(0,99) invalid path/index -> should fail bounds
    a.syscall_call_status(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 99);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 4 (OutOfBounds)

    // CloseHandle(file)
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    a.hlt();
    a.bytes().to_vec()
}

fn build_import_reloc_combo_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();
    let hash = fnv1a32(b"xboxkrnl.exe");

    // XAM title id (field 1) -> status, low byte
    a.syscall_call_status(SYSCALL_OP_GET_XAM_INFO, 1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // CallImportStub(0) known stub -> status 0
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB, 0, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CallImportStub(1) unknown -> status 5 (Unsupported)
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB, 1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CallImportStubByHash(hash) -> status 0
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, hash, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // GetImportStubCount -> status, count
    a.syscall_call0_status(SYSCALL_OP_GET_IMPORT_STUB_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // SleepTicks/PumpTicks metadata
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x1000, 0x8000, 0x8100);
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_SET_CURRENT_THREAD);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_set_arg0(1);
    a.syscall_invoke(SYSCALL_OP_SLEEP_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_REASON);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 2 (sleep_ticks)
    a.syscall_set_arg0(1);
    a.syscall_invoke(SYSCALL_OP_PUMP_TICKS);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1 (woken)
    a.syscall_set_arg0_from_mem(0x8100);
    a.syscall_invoke(SYSCALL_OP_GET_THREAD_WAIT_REASON);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 0 (none)

    // VFS read
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x8104);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(1);
    a.syscall_invoke(SYSCALL_OP_READ_FILE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 'h'

    // VFS read-only write attempt
    a.syscall_set_arg0_from_mem(0x8104);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(b'X' as u32);
    a.syscall_invoke(SYSCALL_OP_WRITE_FILE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 5

    a.hlt();
    a.bytes().to_vec()
}

fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn build_stub_hash_trace_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();
    let hash = fnv1a32(b"xboxkrnl.exe");

    // CallImportStubByHash(hash) -> status 0
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, hash, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // GetTraceCount -> status, count
    a.syscall_call0_status(SYSCALL_OP_GET_TRACE_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,0) op -> should be CALL_IMPORT_STUB_BY_HASH (44)
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,1) status -> 0
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 1);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,3) arg0 low byte (hash)
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 3);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,4) arg1 -> 0
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 4);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,5) result -> 0
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 5);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetImportStubInfo(0,4)=ordinal -> 7
    a.syscall_call_status(SYSCALL_OP_GET_IMPORT_STUB_INFO, 0, 4);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_unknown_stub_hash_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // CallImportStubByHash(0xDEADBEEF) -> unknown => Unsupported status 5
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, 0xDEAD_BEEF, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // GetTraceCount -> status, count (1)
    a.syscall_call0_status(SYSCALL_OP_GET_TRACE_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,1) -> status field of first trace entry (5)
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 1);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,4) -> arg1 (0)
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 4);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // GetTraceEntry(0,3) -> arg0 low byte (0xDEADBEEF & 0xff = 0xEF)
    a.syscall_call_status(SYSCALL_OP_GET_TRACE_ENTRY, 0, 3);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}

fn build_stub_hash_two_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();
    let h1 = fnv1a32(b"xboxkrnl.exe");
    let h2 = fnv1a32(b"custom.dll");

    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, h1, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, h2, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 5

    a.hlt();
    a.bytes().to_vec()
}

fn build_stub_hash_named_ordinal_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();
    let h_name = fnv1a32(b"xam.xex!XamInputGetState");
    let h_ord = fnv1a32(b"xboxkrnl.exe#5");
    let h_unknown = fnv1a32(b"unknown.dll!Nope");

    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, h_name, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, h_ord, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    a.syscall_call_status(SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH, h_unknown, 0);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 5

    a.hlt();
    a.bytes().to_vec()
}

fn build_stub_info_named_ordinal_demo_payload() -> Vec<u8> {
    use super::guest_sdk::*;
    let mut a = GuestAsm::new();

    // count
    a.syscall_call0_status(SYSCALL_OP_GET_IMPORT_STUB_COUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // status
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // count

    // stub0 ordinal (field 4)
    a.syscall_call_status(SYSCALL_OP_GET_IMPORT_STUB_INFO, 0, 4);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // stub1 ordinal
    a.syscall_call_status(SYSCALL_OP_GET_IMPORT_STUB_INFO, 1, 4);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    // stub0 hash low byte (field 5)
    a.syscall_call_status(SYSCALL_OP_GET_IMPORT_STUB_INFO, 0, 5);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // AL = low byte

    // stub1 hash low byte
    a.syscall_call_status(SYSCALL_OP_GET_IMPORT_STUB_INFO, 1, 5);
    a.syscall_read_status_al();
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al();

    a.hlt();
    a.bytes().to_vec()
}
