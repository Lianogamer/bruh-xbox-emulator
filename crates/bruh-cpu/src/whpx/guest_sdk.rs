//! Mini-SDK/Builder für hand-assemblierte Flat-32-Testgäste.
//!
//! Zweck: kleine, lesbare Payloads für POC/Smoke-Gäste bauen, ohne überall
//! rohe Bytefolgen zu wiederholen. Kein Assembler-Ersatz, nur die Opcodes,
//! die die aktuellen WHPX/Bus-Pfade brauchen.

use bruh_core::bus::{
    DEBUGCALL_ARG_PORT, DEBUGCALL_PORT, DEBUGCON_PORT, PRESENT_REG_CONTROL, PRESENT_REG_FB_GPA_LO,
    PRESENT_REG_HEIGHT, PRESENT_REG_PITCH, PRESENT_REG_WIDTH,
};

/// Debugcall-IDs (spiegeln `bruh_core::bus::DebugCall` für Guest-Builder).
pub const DEBUGCALL_NOP: u8 = 0x00;
pub const DEBUGCALL_PING: u8 = 0x01;
pub const DEBUGCALL_GET_API_VERSION: u8 = 0x02;
pub const DEBUGCALL_ECHO_ARG: u8 = 0x03;

// POC-Syscall-Port (bruh-hv::device)
pub const SYSCALL_PORT_OP: u8 = 0xE0;
pub const SYSCALL_PORT_ARG0: u8 = 0xE1;
pub const SYSCALL_PORT_ARG1: u8 = 0xE2;
pub const SYSCALL_PORT_ARG2: u8 = 0xE3;
pub const SYSCALL_PORT_STATUS: u8 = 0xE4;

pub const SYSCALL_OP_GET_ABI_VERSION: u32 = 0;
pub const SYSCALL_OP_ALLOC: u32 = 1;
pub const SYSCALL_OP_CLOSE_HANDLE: u32 = 2;
pub const SYSCALL_OP_CREATE_THREAD: u32 = 3;
pub const SYSCALL_OP_CREATE_EVENT: u32 = 4;
pub const SYSCALL_OP_SET_EVENT: u32 = 5;
pub const SYSCALL_OP_RESET_EVENT: u32 = 6;
pub const SYSCALL_OP_CREATE_SEMAPHORE: u32 = 7;
pub const SYSCALL_OP_RELEASE_SEMAPHORE: u32 = 8;
pub const SYSCALL_OP_WAIT_EVENT_POLL: u32 = 9;
pub const SYSCALL_OP_WAIT_SEMAPHORE_POLL: u32 = 10;
pub const SYSCALL_OP_EXIT_THREAD: u32 = 11;
pub const SYSCALL_OP_GET_BOOT_INFO: u32 = 12;
pub const SYSCALL_OP_GET_MOUNT_COUNT: u32 = 13;
pub const SYSCALL_OP_GET_MOUNT_FIELD: u32 = 14;
pub const SYSCALL_OP_GET_MOUNT_HANDLE: u32 = 15;
pub const SYSCALL_OP_GET_OBJECT_KIND: u32 = 16;
pub const SYSCALL_OP_OPEN_MOUNT: u32 = 17;
pub const SYSCALL_OP_GET_KERNEL_STAT: u32 = 18;
pub const SYSCALL_OP_GET_MOUNT_FILE_COUNT: u32 = 19;
pub const SYSCALL_OP_GET_MOUNT_FILE_INFO: u32 = 20;
pub const SYSCALL_OP_OPEN_MOUNT_FILE: u32 = 21;
pub const SYSCALL_OP_READ_FILE: u32 = 22;
pub const SYSCALL_OP_GET_OBJECT_INFO: u32 = 23;
pub const SYSCALL_OP_SET_CURRENT_THREAD: u32 = 24;
pub const SYSCALL_OP_GET_CURRENT_THREAD: u32 = 25;
pub const SYSCALL_OP_YIELD: u32 = 26;
pub const SYSCALL_OP_GET_FILE_STAT: u32 = 27;
pub const SYSCALL_OP_GET_XAM_INFO: u32 = 28;
pub const SYSCALL_OP_MM_RESERVE: u32 = 29;
pub const SYSCALL_OP_MM_QUERY_PROTECT: u32 = 30;
pub const SYSCALL_OP_SCHED_NEXT: u32 = 31;
pub const SYSCALL_OP_SCHED_ENQUEUE: u32 = 32;
pub const SYSCALL_OP_GET_MOUNT_FILE_NAME: u32 = 33;
pub const SYSCALL_OP_SUSPEND_THREAD: u32 = 34;
pub const SYSCALL_OP_RESUME_THREAD: u32 = 35;
pub const SYSCALL_OP_CALL_IMPORT_STUB: u32 = 36;
pub const SYSCALL_OP_SLEEP_TICKS: u32 = 37;
pub const SYSCALL_OP_PUMP_TICKS: u32 = 38;
pub const SYSCALL_OP_GET_THREAD_WAIT_TICKS: u32 = 39;
pub const SYSCALL_OP_WRITE_FILE: u32 = 40;
pub const SYSCALL_OP_GET_IMPORT_STUB_COUNT: u32 = 41;
pub const SYSCALL_OP_GET_IMPORT_STUB_INFO: u32 = 42;
pub const SYSCALL_OP_GET_THREAD_WAIT_REASON: u32 = 43;
pub const SYSCALL_OP_CALL_IMPORT_STUB_BY_HASH: u32 = 44;
pub const SYSCALL_OP_GET_TRACE_COUNT: u32 = 45;
pub const SYSCALL_OP_GET_TRACE_ENTRY: u32 = 46;
pub const KERNEL_STAT_OBJECT_COUNT: u32 = 0;
pub const KERNEL_STAT_MOUNT_COUNT: u32 = 1;
pub const KERNEL_STAT_ABI_VERSION: u32 = 2;
pub const KERNEL_STAT_LAST_EXIT_CODE: u32 = 3;
pub const KERNEL_STAT_BLOCKED_MOUNTS: u32 = 4;
pub const KERNEL_STAT_READABLE_FILE_COUNT: u32 = 5;
pub const KERNEL_STAT_MOUNT_OBJECTS: u32 = 6;
pub const KERNEL_STAT_MOUNT_HANDLES: u32 = 7;
pub const KERNEL_OBJECT_KIND_VFS_FILE: u32 = 6;
pub const MOUNT_FILE_INFO_SIZE: u32 = 0;
pub const MOUNT_FILE_INFO_NAME_LEN: u32 = 1;

pub const KERNEL_OBJECT_KIND_THREAD: u32 = 1;
pub const KERNEL_OBJECT_KIND_EVENT: u32 = 2;
pub const KERNEL_OBJECT_KIND_SEMAPHORE: u32 = 3;
pub const KERNEL_OBJECT_KIND_ADDRESS_SPACE: u32 = 4;
pub const KERNEL_OBJECT_KIND_VFS_MOUNT: u32 = 5;

pub const SYSCALL_STATUS_OK: u32 = 0;
pub const SYSCALL_STATUS_ERR_GENERIC: u32 = 1;
pub const SYSCALL_STATUS_ERR_INVALID_HANDLE: u32 = 2;
pub const SYSCALL_STATUS_ERR_WRONG_OBJECT_TYPE: u32 = 3;
pub const SYSCALL_STATUS_ERR_OUT_OF_BOUNDS: u32 = 4;
pub const SYSCALL_STATUS_ERR_UNSUPPORTED: u32 = 5;
pub const SYSCALL_STATUS_ERR_KEY_REQUIRED: u32 = 6;
pub const KERNEL_ABI_VERSION: u32 = 1;

// BootInfo ABI v2 (written by host at BOOTINFO_GPA)
pub const BOOTINFO_GPA: u64 = 0x6000;
pub const BOOTINFO_MAGIC: &[u8; 8] = b"BRUHBOOT";
pub const BOOTINFO_VERSION: u32 = 2;
pub const BOOTINFO_OFF_MAGIC: u64 = 0x00;
pub const BOOTINFO_OFF_VERSION: u64 = 0x08;
pub const BOOTINFO_OFF_FLAGS: u64 = 0x0C;
pub const BOOTINFO_OFF_IMAGE_BASE: u64 = 0x10;
pub const BOOTINFO_OFF_IMAGE_SIZE: u64 = 0x18;
pub const BOOTINFO_OFF_ENTRY: u64 = 0x20;
pub const BOOTINFO_OFF_HEAP_BASE: u64 = 0x28;
pub const BOOTINFO_OFF_HEAP_SIZE: u64 = 0x30;
pub const BOOTINFO_OFF_MOUNT_TABLE_GPA: u64 = 0x38;
pub const BOOTINFO_OFF_GPU_MMIO_BASE: u64 = 0x40;
pub const BOOTINFO_OFF_FB_MMIO_BASE: u64 = 0x48;
pub const BOOTINFO_OFF_MOUNT_COUNT: u64 = 0x54;
pub const BOOTINFO_OFF_MOUNT_ENTRY_SIZE: u64 = 0x58;
pub const BOOTINFO_OFF_KERNEL_ABI_VERSION: u64 = 0x5C;

pub const BOOTINFO_MOUNT_TABLE_GPA: u64 = 0x6100;
pub const BOOTINFO_MOUNT_ENTRY_SIZE: u32 = 64;

/// Einfacher Byte-Emitter für Flat-32-Gastcode.
#[derive(Default, Clone, Debug)]
pub struct GuestAsm {
    code: Vec<u8>,
}

impl GuestAsm {
    pub fn new() -> Self {
        Self { code: Vec::new() }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.code
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.code
    }

    pub fn push_u8(&mut self, value: u8) -> &mut Self {
        self.code.push(value);
        self
    }

    pub fn push_u32(&mut self, value: u32) -> &mut Self {
        self.code.extend_from_slice(&value.to_le_bytes());
        self
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.code.extend_from_slice(bytes);
        self
    }

    // --- Grundopcodes (Flat-32) ---

    /// `mov eax, imm32`
    pub fn mov_eax_imm32(&mut self, value: u32) -> &mut Self {
        self.push_u8(0xB8).push_u32(value)
    }

    /// `mov al, imm8`
    pub fn mov_al_imm8(&mut self, value: u8) -> &mut Self {
        self.push_u8(0xB0).push_u8(value)
    }

    /// `mov edi, imm32`
    pub fn mov_edi_imm32(&mut self, value: u32) -> &mut Self {
        self.push_u8(0xBF).push_u32(value)
    }

    /// `mov ecx, imm32`
    pub fn mov_ecx_imm32(&mut self, value: u32) -> &mut Self {
        self.push_u8(0xB9).push_u32(value)
    }

    /// `out imm8, al`
    pub fn out_imm8_al(&mut self, port: u8) -> &mut Self {
        self.push_u8(0xE6).push_u8(port)
    }

    /// `out imm8, eax`
    pub fn out_imm8_eax(&mut self, port: u8) -> &mut Self {
        self.push_u8(0xE7).push_u8(port)
    }

    /// `in al, imm8`
    pub fn in_al_imm8(&mut self, port: u8) -> &mut Self {
        self.push_u8(0xE4).push_u8(port)
    }

    /// `in eax, imm8`
    pub fn in_eax_imm8(&mut self, port: u8) -> &mut Self {
        self.push_u8(0xE5).push_u8(port)
    }

    /// `mov eax, [disp32]` (absolute 32-bit address)
    pub fn mov_eax_m32_abs(&mut self, addr: u32) -> &mut Self {
        self.push_u8(0xA1).push_u32(addr)
    }

    /// `mov [disp32], eax` (absolute 32-bit address)
    pub fn mov_m32_abs_eax(&mut self, addr: u32) -> &mut Self {
        self.push_u8(0xA3).push_u32(addr)
    }

    /// `mov dword ptr [disp32], imm32` (modrm=00, rm=101)
    pub fn mov_m32_imm32_abs(&mut self, addr: u32, value: u32) -> &mut Self {
        self.push_bytes(&[0xC7, 0x05])
            .push_u32(addr)
            .push_u32(value)
    }

    /// `rep stosd`
    pub fn rep_stosd(&mut self) -> &mut Self {
        self.push_bytes(&[0xF3, 0xAB])
    }

    /// `hlt`
    pub fn hlt(&mut self) -> &mut Self {
        self.push_u8(0xF4)
    }

    // --- Debugcall/DebugCon-Helfer ---

    /// Schreibt `arg0` auf den Debugcall-Arg-Port (`0xFC`).
    pub fn debugcall_set_arg0(&mut self, value: u32) -> &mut Self {
        self.mov_eax_imm32(value)
            .out_imm8_eax(DEBUGCALL_ARG_PORT as u8)
    }

    /// Löst Debugcall `call_id` aus (Port `0xFD`).
    pub fn debugcall(&mut self, call_id: u8) -> &mut Self {
        self.mov_al_imm8(call_id).out_imm8_al(DEBUGCALL_PORT as u8)
    }

    /// Liest letztes Debugcall-Ergebnis in AL (Port `0xFD`).
    pub fn debugcall_read_al(&mut self) -> &mut Self {
        self.in_al_imm8(DEBUGCALL_PORT as u8)
    }

    /// Liest letztes Debugcall-Ergebnis in EAX (Port `0xFD`).
    pub fn debugcall_read_eax(&mut self) -> &mut Self {
        self.in_eax_imm8(DEBUGCALL_PORT as u8)
    }

    /// Gibt Low-Byte von AL auf DebugCon (`0xE9`) aus.
    pub fn debugcon_emit_al(&mut self) -> &mut Self {
        self.out_imm8_al(DEBUGCON_PORT as u8)
    }

    /// Convenience: Debugcall + Ergebnis nach AL lesen + auf DebugCon ausgeben.
    pub fn debugcall_and_emit_al(&mut self, call_id: u8) -> &mut Self {
        self.debugcall(call_id)
            .debugcall_read_al()
            .debugcon_emit_al()
    }

    /// Convenience: arg0 setzen, Debugcall auslösen, Ergebnis nach AL lesen, emit.
    pub fn debugcall_with_arg0_and_emit_al(&mut self, call_id: u8, arg0: u32) -> &mut Self {
        self.debugcall_set_arg0(arg0)
            .debugcall(call_id)
            .debugcall_read_al()
            .debugcon_emit_al()
    }

    /// Gibt einen ASCII-String byteweise über DebugCon (`0xE9`) aus.
    pub fn debugcon_print(&mut self, s: &str) -> &mut Self {
        for b in s.bytes() {
            self.mov_al_imm8(b).debugcon_emit_al();
        }
        self
    }

    // --- POC-Syscall-Port-Helfer (0xE0..0xE4) ---

    pub fn syscall_set_arg0(&mut self, v: u32) -> &mut Self {
        self.mov_eax_imm32(v).out_imm8_eax(SYSCALL_PORT_ARG0)
    }
    pub fn syscall_set_arg1(&mut self, v: u32) -> &mut Self {
        self.mov_eax_imm32(v).out_imm8_eax(SYSCALL_PORT_ARG1)
    }
    pub fn syscall_set_arg2(&mut self, v: u32) -> &mut Self {
        self.mov_eax_imm32(v).out_imm8_eax(SYSCALL_PORT_ARG2)
    }
    pub fn syscall_invoke(&mut self, op: u32) -> &mut Self {
        self.mov_eax_imm32(op).out_imm8_eax(SYSCALL_PORT_OP)
    }
    pub fn syscall_read_status_al(&mut self) -> &mut Self {
        self.in_al_imm8(SYSCALL_PORT_STATUS)
    }
    pub fn syscall_read_result_eax(&mut self) -> &mut Self {
        self.in_eax_imm8(SYSCALL_PORT_OP)
    }
    /// Invoke + status nach AL lesen.
    pub fn syscall_call_status(&mut self, op: u32, arg0: u32, arg1: u32) -> &mut Self {
        self.syscall_set_arg0(arg0)
            .syscall_set_arg1(arg1)
            .syscall_invoke(op)
            .syscall_read_status_al()
    }

    /// Invoke mit Arg0/Arg1=0, Status nach AL lesen.
    pub fn syscall_call0_status(&mut self, op: u32) -> &mut Self {
        self.syscall_call_status(op, 0, 0)
    }

    /// Invoke, dann Result(EAX) lesen und in [addr] speichern.
    pub fn syscall_call_store_result(
        &mut self,
        op: u32,
        arg0: u32,
        arg1: u32,
        result_addr: u32,
    ) -> &mut Self {
        self.syscall_set_arg0(arg0)
            .syscall_set_arg1(arg1)
            .syscall_invoke(op)
            .syscall_read_result_eax()
            .mov_m32_abs_eax(result_addr)
    }

    /// Lädt u32 aus [addr] nach EAX und schreibt ihn als Syscall-Arg0.
    pub fn syscall_set_arg0_from_mem(&mut self, addr: u32) -> &mut Self {
        self.mov_eax_m32_abs(addr).out_imm8_eax(SYSCALL_PORT_ARG0)
    }

    /// Lädt u32 aus [addr] nach EAX und schreibt ihn als Syscall-Arg1.
    pub fn syscall_set_arg1_from_mem(&mut self, addr: u32) -> &mut Self {
        self.mov_eax_m32_abs(addr).out_imm8_eax(SYSCALL_PORT_ARG1)
    }

    /// Gibt AL als 1 Byte auf DebugCon aus.
    pub fn emit_al(&mut self) -> &mut Self {
        self.debugcon_emit_al()
    }

    // --- Present/Scanout-MMIO-Helfer ---

    pub fn present_set_fb_gpa_lo(&mut self, gpa_lo: u32) -> &mut Self {
        self.mov_m32_imm32_abs(PRESENT_REG_FB_GPA_LO as u32, gpa_lo)
    }

    pub fn present_set_width(&mut self, width: u32) -> &mut Self {
        self.mov_m32_imm32_abs(PRESENT_REG_WIDTH as u32, width)
    }

    pub fn present_set_height(&mut self, height: u32) -> &mut Self {
        self.mov_m32_imm32_abs(PRESENT_REG_HEIGHT as u32, height)
    }

    pub fn present_set_pitch(&mut self, pitch_bytes: u32) -> &mut Self {
        self.mov_m32_imm32_abs(PRESENT_REG_PITCH as u32, pitch_bytes)
    }

    pub fn present_trigger(&mut self) -> &mut Self {
        self.mov_m32_imm32_abs(PRESENT_REG_CONTROL as u32, 1)
    }

    pub fn present_configure_rgba8(
        &mut self,
        fb_gpa_lo: u32,
        width: u32,
        height: u32,
        pitch_bytes: u32,
    ) -> &mut Self {
        self.present_set_fb_gpa_lo(fb_gpa_lo)
            .present_set_width(width)
            .present_set_height(height)
            .present_set_pitch(pitch_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debugcall_emit_sequenz() {
        let mut a = GuestAsm::new();
        a.debugcall_and_emit_al(DEBUGCALL_GET_API_VERSION).hlt();
        assert_eq!(
            a.bytes(),
            &[0xB0, 0x02, 0xE6, 0xFD, 0xE4, 0xFD, 0xE6, 0xE9, 0xF4]
        );
    }

    #[test]
    fn debugcall_arg_sequenz() {
        let mut a = GuestAsm::new();
        a.debugcall_with_arg0_and_emit_al(DEBUGCALL_ECHO_ARG, 0x41)
            .hlt();
        assert_eq!(
            a.bytes(),
            &[
                0xB8, 0x41, 0x00, 0x00, 0x00, // mov eax, 0x41
                0xE7, 0xFC, // out 0xfc, eax
                0xB0, 0x03, // mov al, 3
                0xE6, 0xFD, // out 0xfd, al
                0xE4, 0xFD, // in al, 0xfd
                0xE6, 0xE9, // out 0xe9, al
                0xF4
            ]
        );
    }

    #[test]
    fn present_configure_emittiert_register_writes() {
        let mut a = GuestAsm::new();
        a.present_configure_rgba8(0x4000, 32, 16, 128)
            .present_trigger();
        let bytes = a.into_bytes();
        // 5 MMIO writes * 10 bytes each = 50 bytes
        assert_eq!(bytes.len(), 50);
        assert!(bytes.ends_with(&[0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00]));
    }
}

// GetBootInfo(field_id) syscall fields
pub const BOOTINFO_FIELD_ENTRY: u32 = 0;
pub const BOOTINFO_FIELD_IMAGE_BASE: u32 = 1;
pub const BOOTINFO_FIELD_IMAGE_SIZE: u32 = 2;
pub const BOOTINFO_FIELD_EXIT_CODE: u32 = 3;
pub const BOOTINFO_FIELD_MOUNT_TABLE_GPA: u32 = 4;
pub const BOOTINFO_FIELD_MOUNT_COUNT: u32 = 5;
pub const BOOTINFO_FIELD_MOUNT_ENTRY_SIZE: u32 = 6;

// GPU POC MMIO fence (POC)
pub const GPU_REG_FENCE_VALUE: u64 = 0x0002_0034;
pub const GPU_REG_COMPLETED_FENCE: u64 = 0x0002_0038;
pub const POC_OP_FENCE: u32 = 0x30;

pub const MOUNT_BLOCKED_NONE: u32 = 0;
pub const MOUNT_BLOCKED_KEY_REQUIRED: u32 = 1;
pub const MOUNT_FIELD_FLAGS: u32 = 0;
pub const MOUNT_FIELD_KIND_LEN: u32 = 1;
pub const MOUNT_FIELD_SOURCE_LEN: u32 = 2;
pub const MOUNT_FIELD_TARGET_LEN: u32 = 3;
pub const MOUNT_FIELD_BLOCKED_REASON: u32 = 4;
