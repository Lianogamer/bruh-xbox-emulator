//! Dynamisches Laden der Windows-Hypervisor-Plattform-API.
//! Layouts stammen aus WinHvPlatformDefs.h (Windows SDK 10.0.26100.0).
//! Die DLL wird zur Laufzeit geladen, damit der Build keine winhvplatform.lib braucht.

use std::ffi::{CStr, c_char, c_void};
use std::mem::{MaybeUninit, size_of, transmute_copy};

use bruh_core::{Error, Result};

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct WhvRegisterValue {
    pub reg64: u64,
    pub reserved: u64,
}

impl WhvRegisterValue {
    pub(super) fn from_u64(value: u64) -> Self {
        Self {
            reg64: value,
            reserved: 0,
        }
    }

    pub(super) fn from_segment(segment: WhvSegment) -> Self {
        // WHV_REGISTER_VALUE ist eine 16-Byte-Union; Segment hat exakt dieselbe Größe.
        debug_assert_eq!(size_of::<WhvSegment>(), size_of::<Self>());
        unsafe { transmute_copy(&segment) }
    }

    pub(super) fn from_table(table: WhvTable) -> Self {
        debug_assert_eq!(size_of::<WhvTable>(), size_of::<Self>());
        unsafe { transmute_copy(&table) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct WhvSegment {
    pub base: u64,
    pub limit: u32,
    pub selector: u16,
    pub attributes: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct WhvTable {
    pub pad: [u16; 3],
    pub limit: u16,
    pub base: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct WhvVpExitContext {
    pub execution_state: u16,
    /// Bits 0..3 = InstructionLength, Bits 4..7 = Cr8.
    pub instruction_and_cr8: u8,
    pub reserved: u8,
    pub reserved2: u32,
    pub cs: WhvSegment,
    pub rip: u64,
    pub rflags: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct WhvRunVpExitContext {
    pub exit_reason: u32,
    pub reserved: u32,
    pub vp: WhvVpExitContext,
    /// WHV_HYPERCALL_CONTEXT / WHV_MEMORY_ACCESS_CONTEXT etc. (176 Bytes).
    pub data: [u64; 22],
}

impl WhvRunVpExitContext {
    pub(super) fn zeroed() -> Self {
        unsafe { MaybeUninit::<Self>::zeroed().assume_init() }
    }

    pub(super) fn data_bytes(&self) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(self.data.as_ptr().cast::<u8>(), size_of::<[u64; 22]>())
        }
    }
}

type Hr = i32;
pub(super) type FnGetCapability = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> Hr;
pub(super) type FnCreatePartition = unsafe extern "system" fn(*mut *mut c_void) -> Hr;
pub(super) type FnSetupPartition = unsafe extern "system" fn(*mut c_void) -> Hr;
pub(super) type FnDeletePartition = unsafe extern "system" fn(*mut c_void) -> Hr;
pub(super) type FnSetPartitionProperty =
    unsafe extern "system" fn(*mut c_void, u32, *const c_void, u32) -> Hr;
pub(super) type FnMapGpaRange =
    unsafe extern "system" fn(*mut c_void, *mut c_void, u64, u64, u32) -> Hr;
pub(super) type FnUnmapGpaRange = unsafe extern "system" fn(*mut c_void, u64, u64) -> Hr;
pub(super) type FnCreateVp = unsafe extern "system" fn(*mut c_void, u32, u32) -> Hr;
pub(super) type FnDeleteVp = unsafe extern "system" fn(*mut c_void, u32) -> Hr;
pub(super) type FnRunVp = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32) -> Hr;
pub(super) type FnSetRegs =
    unsafe extern "system" fn(*mut c_void, u32, *const u32, u32, *const WhvRegisterValue) -> Hr;
pub(super) type FnGetRegs =
    unsafe extern "system" fn(*mut c_void, u32, *const u32, u32, *mut WhvRegisterValue) -> Hr;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> usize;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> i32;
}

pub(super) const MEM_COMMIT: u32 = 0x1000;
pub(super) const MEM_RESERVE: u32 = 0x2000;
pub(super) const MEM_RELEASE: u32 = 0x8000;
pub(super) const PAGE_READWRITE: u32 = 0x04;

pub(super) const PROP_EXTENDED_VM_EXITS: u32 = 0x0000_0001;
pub(super) const PROP_PROCESSOR_COUNT: u32 = 0x0000_1fff;

pub(super) const EXIT_MEMORY_ACCESS: u32 = 0x0000_0001;
pub(super) const EXIT_X64_IO_PORT_ACCESS: u32 = 0x0000_0002;
pub(super) const EXIT_X64_HALT: u32 = 0x0000_0008;
pub(super) const EXIT_HYPERCALL: u32 = 0x0000_1005;

pub(super) const REG_RAX: u32 = 0x0000_0000;
#[allow(dead_code)]
pub(super) const REG_RCX: u32 = 0x0000_0001;
#[allow(dead_code)]
pub(super) const REG_RDX: u32 = 0x0000_0002;
#[allow(dead_code)]
pub(super) const REG_RBX: u32 = 0x0000_0003;
pub(super) const REG_RSP: u32 = 0x0000_0004;
#[allow(dead_code)]
pub(super) const REG_RBP: u32 = 0x0000_0005;
#[allow(dead_code)]
pub(super) const REG_RSI: u32 = 0x0000_0006;
#[allow(dead_code)]
pub(super) const REG_RDI: u32 = 0x0000_0007;
#[allow(dead_code)]
pub(super) const REG_R8: u32 = 0x0000_0008;
#[allow(dead_code)]
pub(super) const REG_R9: u32 = 0x0000_0009;
#[allow(dead_code)]
pub(super) const REG_R10: u32 = 0x0000_000A;
#[allow(dead_code)]
pub(super) const REG_R11: u32 = 0x0000_000B;
#[allow(dead_code)]
pub(super) const REG_R12: u32 = 0x0000_000C;
#[allow(dead_code)]
pub(super) const REG_R13: u32 = 0x0000_000D;
#[allow(dead_code)]
pub(super) const REG_R14: u32 = 0x0000_000E;
#[allow(dead_code)]
pub(super) const REG_R15: u32 = 0x0000_000F;
pub(super) const REG_RIP: u32 = 0x0000_0010;
pub(super) const REG_RFLAGS: u32 = 0x0000_0011;
pub(super) const REG_ES: u32 = 0x0000_0012;
pub(super) const REG_CS: u32 = 0x0000_0013;
pub(super) const REG_SS: u32 = 0x0000_0014;
pub(super) const REG_DS: u32 = 0x0000_0015;
pub(super) const REG_FS: u32 = 0x0000_0016;
pub(super) const REG_GS: u32 = 0x0000_0017;
pub(super) const REG_IDTR: u32 = 0x0000_001A;
pub(super) const REG_GDTR: u32 = 0x0000_001B;
pub(super) const REG_CR0: u32 = 0x0000_001C;
pub(super) const REG_CR3: u32 = 0x0000_001E;
pub(super) const REG_CR4: u32 = 0x0000_001F;
pub(super) const REG_EFER: u32 = 0x0000_2001;

pub(super) unsafe fn alloc_ram(size: usize) -> Option<*mut c_void> {
    let ptr = unsafe {
        VirtualAlloc(
            std::ptr::null_mut(),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    (!ptr.is_null()).then_some(ptr)
}

pub(super) unsafe fn free_ram(ptr: *mut c_void) {
    unsafe { VirtualFree(ptr, 0, MEM_RELEASE) };
}

pub(super) fn check(code: Hr, api: &'static str) -> Result<()> {
    if code < 0 {
        Err(Error::Hresult { api, code })
    } else {
        Ok(())
    }
}

unsafe fn load_proc<T: Copy>(module: *mut c_void, name: &'static CStr) -> Result<T> {
    let address = unsafe { GetProcAddress(module, name.as_ptr()) };
    if address == 0 {
        let text = name.to_str().unwrap_or("WHPX-Funktion");
        return Err(Error::Backend(text));
    }
    Ok(unsafe { transmute_copy::<usize, T>(&address) })
}

#[allow(clippy::too_many_arguments)]
pub(super) struct WhpxApi {
    pub module: *mut c_void,
    pub get_capability: FnGetCapability,
    pub create_partition: FnCreatePartition,
    pub setup_partition: FnSetupPartition,
    pub delete_partition: FnDeletePartition,
    pub set_partition_property: FnSetPartitionProperty,
    pub map_gpa_range: FnMapGpaRange,
    pub unmap_gpa_range: FnUnmapGpaRange,
    pub create_vp: FnCreateVp,
    pub delete_vp: FnDeleteVp,
    pub run_vp: FnRunVp,
    pub set_regs: FnSetRegs,
    pub get_regs: FnGetRegs,
}

impl WhpxApi {
    pub(super) fn load() -> Result<Self> {
        let module = unsafe { LoadLibraryA(c"winhvplatform.dll".as_ptr()) };
        if module.is_null() {
            return Err(Error::Backend(
                "winhvplatform.dll fehlt: Windows Hypervisor Platform aktivieren",
            ));
        }

        let api = Self {
            module,
            get_capability: unsafe { load_proc(module, c"WHvGetCapability")? },
            create_partition: unsafe { load_proc(module, c"WHvCreatePartition")? },
            setup_partition: unsafe { load_proc(module, c"WHvSetupPartition")? },
            delete_partition: unsafe { load_proc(module, c"WHvDeletePartition")? },
            set_partition_property: unsafe { load_proc(module, c"WHvSetPartitionProperty")? },
            map_gpa_range: unsafe { load_proc(module, c"WHvMapGpaRange")? },
            unmap_gpa_range: unsafe { load_proc(module, c"WHvUnmapGpaRange")? },
            create_vp: unsafe { load_proc(module, c"WHvCreateVirtualProcessor")? },
            delete_vp: unsafe { load_proc(module, c"WHvDeleteVirtualProcessor")? },
            run_vp: unsafe { load_proc(module, c"WHvRunVirtualProcessor")? },
            set_regs: unsafe { load_proc(module, c"WHvSetVirtualProcessorRegisters")? },
            get_regs: unsafe { load_proc(module, c"WHvGetVirtualProcessorRegisters")? },
        };

        let mut features = [0u64; 1];
        let mut written = 0u32;
        check(
            unsafe {
                (api.get_capability)(1, features.as_mut_ptr().cast::<c_void>(), 8, &mut written)
            },
            "WHvGetCapability",
        )?;
        if features[0] & 1 == 0 {
            unsafe { FreeLibrary(module) };
            return Err(Error::Backend(
                "WHPX nicht verfügbar HypervisorPresent=0 (Hyper-V/WHPX aktivieren)",
            ));
        }

        Ok(api)
    }
}

impl Drop for WhpxApi {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.module) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_stimmen_mit_sdk_ueberein() {
        assert_eq!(size_of::<WhvRegisterValue>(), 16);
        assert_eq!(size_of::<WhvSegment>(), 16);
        assert_eq!(size_of::<WhvTable>(), 16);
        assert_eq!(size_of::<WhvVpExitContext>(), 40);
        assert_eq!(size_of::<WhvRunVpExitContext>(), 224);
    }

    #[test]
    fn register_werte_sind_16_byte() {
        let value = WhvRegisterValue::from_u64(0x1234);
        assert_eq!(value.reg64, 0x1234);
        assert_eq!(value.reserved, 0);
    }
}
