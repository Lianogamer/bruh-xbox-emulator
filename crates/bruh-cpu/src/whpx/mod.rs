//! WHPX-Backend (Phase 1): Partition, 1 VCPU, 64 KiB RAM, MMIO/Hypercall/HLT.
//! Getestet mit `cargo run -p bruh-cpu --example whpx_smoke` und `bruh smoke`.

mod api;
mod guest;
pub mod guest_sdk;

use std::ffi::c_void;
use std::mem::size_of;

use bruh_core::{Error, GuestPhys, Result};

use crate::{Backend, ExitReason};

use api::{
    EXIT_HYPERCALL, EXIT_MEMORY_ACCESS, EXIT_X64_HALT, EXIT_X64_IO_PORT_ACCESS,
    PROP_EXTENDED_VM_EXITS, PROP_PROCESSOR_COUNT, REG_CR0, REG_CR3, REG_CR4, REG_CS, REG_DS,
    REG_EFER, REG_ES, REG_FS, REG_GDTR, REG_GS, REG_IDTR, REG_RAX, REG_RFLAGS, REG_RIP, REG_RSP,
    REG_SS, WhpxApi, WhvRegisterValue, WhvRunVpExitContext, WhvSegment, WhvTable, alloc_ram, check,
    free_ram,
};
use guest::{CODE, GuestMode, MMIO_GPA, RAM_SIZE, RSP, STORE_LEN};

struct VpGuard {
    partition: *mut c_void,
    index: u32,
    delete: api::FnDeleteVp,
}

impl Drop for VpGuard {
    fn drop(&mut self) {
        unsafe { (self.delete)(self.partition, self.index) };
    }
}

struct RamGuard {
    partition: *mut c_void,
    ptr: *mut c_void,
    size: usize,
    unmap: api::FnUnmapGpaRange,
}

impl Drop for RamGuard {
    fn drop(&mut self) {
        unsafe {
            (self.unmap)(self.partition, 0, self.size as u64);
            free_ram(self.ptr);
        }
    }
}

struct PartitionGuard {
    handle: *mut c_void,
    delete: api::FnDeletePartition,
}

impl Drop for PartitionGuard {
    fn drop(&mut self) {
        unsafe { (self.delete)(self.handle) };
    }
}

/// POC-Gastmodus für den WHPX-Backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhpxGuestMode {
    /// Flacher Protected Mode ohne Paging. Schreibt MMIO und führt HLT aus.
    Flat32Mmio,
    /// Long Mode mit Identity-Mapping. Schreibt MMIO und führt HLT aus.
    Long64Mmio,
    /// Flacher Protected Mode. Führt VMCALL (Hypercall) aus und danach HLT.
    Flat32Hypercall,
    /// Flacher Protected Mode. Führt OUT an Port 0x42 aus und danach HLT.
    Flat32Io,
    /// Flacher Protected Mode. OUT an Debug-Port 0xFD (eigene Hypercall-Konvention).
    Flat32DebugCall,
    /// Flacher Protected Mode. Debugcall GetApiVersion + Read-Back + DebugCon-Emit.
    Flat32DebugCallAbi,
    /// Flacher Protected Mode. Debugcall Arg-Port + EchoArg + DebugCon-Emit.
    Flat32DebugCallArg,
    /// Flacher Protected Mode. Zeichnet 32x32-RGBA in RAM und signalisiert Present via MMIO.
    Flat32Framebuffer,
    /// Flacher Protected Mode. Wie Framebuffer, aber mit gepaddetem Pitch (256).
    Flat32FramebufferPadded,
    /// Flacher Protected Mode. Deklariert absichtlich ungültigen Pitch (zu klein).
    Flat32FramebufferBadPitch,
    /// Flacher Protected Mode. Programmiert Scanout, triggert Present, liest Register zurück.
    Flat32FramebufferReadback,
    /// Flacher Protected Mode. Syscall-Port-POC (Alloc/Event/SetEvent).
    Flat32SyscallSmoke,
    /// Flacher Protected Mode. Vertikaler Slice: Syscalls + DebugCon + Framebuffer.
    Flat32KernelHello,
    /// POC: Gast schreibt GPU-Command-Buffer in RAM und klingelt GPU-MMIO Doorbell.
    Flat32GpuMmio,
    /// Liest BootInfo v2 und gibt Marker auf DebugCon aus.
    Flat32BootInfoSmoke,
    /// Liest Mount-Table aus BootInfo und gibt Marker aus.
    Flat32MountInfoSmoke,
    /// Liest Mount-Count/Flags via Kernel-Syscalls.
    Flat32MountSyscallSmoke,
    /// OpenMount auf key-required Mount -> Fehlerstatus.
    Flat32OpenMountBlockedSmoke,
    /// Integrierter Phase-2-Demo-Gast: Alloc + Thread + Event + MountFileRead + Close/Exit.
    Flat32HomebrewKernelDemo,
    /// Phase-5 POC Demo: XAM/VFS/Alloc/Event/Yield Syscall-Flow.
    Flat32Phase5Demo,
    /// Kooperatives Scheduling-Metadaten-Demo (Yield/SchedNext/GetCurrentThread).
    Flat32SchedDemo,
    /// VFS-Listing/Open-by-index Demo.
    Flat32VfsListDemo,
    /// VFS Read Demo (OpenMount/OpenMountFile/ReadFile).
    Flat32VfsReadDemo,
    /// Kombinierter POC: XAM + VFS Read + MM.
    Flat32Xex2ComboDemo,
    /// Kombinierter POC: XAM + Thread/Sched-Wait + VFS Read (für Reloc-Golden).
    Flat32RelocSchedVfsXamDemo,
    /// VFS Read-only Blockade Demo (write + invalid path).
    Flat32VfsWriteBlockDemo,
    /// Kombi: ImportStub-Dispatch + Reloc + VFS + WaitTicks + XAM.
    Flat32ImportRelocComboDemo,
    /// Import-Stub-By-Hash + Trace-Query Demo.
    Flat32StubHashTraceDemo,
    /// Unknown stub hash -> deterministischer Fehlerstatus + Trace.
    Flat32UnknownStubHashDemo,
    /// Two stub hash dispatches (known/unknown).
    Flat32StubHashTwoDemo,
    /// Stub hash dispatch for name/ordinal-formatted import ids.
    Flat32StubHashNamedOrdinalDemo,
    /// Query stub count/info for name/ordinal-formatted import ids.
    Flat32StubInfoNamedOrdinalDemo,
}

impl WhpxGuestMode {
    /// Payload-Bytes fuer diesen Gastmodus (fuer Tests/Goldens).
    pub fn payload_bytes(self) -> Vec<u8> {
        self.internal().payload()
    }

    fn internal(self) -> GuestMode {
        match self {
            Self::Flat32Mmio => GuestMode::Flat32Mmio,
            Self::Long64Mmio => GuestMode::Long64Mmio,
            Self::Flat32Hypercall => GuestMode::Flat32Hypercall,
            Self::Flat32Io => GuestMode::Flat32Io,
            Self::Flat32DebugCall => GuestMode::Flat32DebugCall,
            Self::Flat32DebugCallAbi => GuestMode::Flat32DebugCallAbi,
            Self::Flat32DebugCallArg => GuestMode::Flat32DebugCallArg,
            Self::Flat32Framebuffer => GuestMode::Flat32Framebuffer,
            Self::Flat32FramebufferPadded => GuestMode::Flat32FramebufferPadded,
            Self::Flat32FramebufferBadPitch => GuestMode::Flat32FramebufferBadPitch,
            Self::Flat32FramebufferReadback => GuestMode::Flat32FramebufferReadback,
            Self::Flat32SyscallSmoke => GuestMode::Flat32SyscallSmoke,
            Self::Flat32KernelHello => GuestMode::Flat32KernelHello,
            Self::Flat32GpuMmio => GuestMode::Flat32GpuMmio,
            Self::Flat32BootInfoSmoke => GuestMode::Flat32BootInfoSmoke,
            Self::Flat32MountInfoSmoke => GuestMode::Flat32MountInfoSmoke,
            Self::Flat32MountSyscallSmoke => GuestMode::Flat32MountSyscallSmoke,
            Self::Flat32OpenMountBlockedSmoke => GuestMode::Flat32OpenMountBlockedSmoke,
            Self::Flat32HomebrewKernelDemo => GuestMode::Flat32HomebrewKernelDemo,
            Self::Flat32Phase5Demo => GuestMode::Flat32Phase5Demo,
            Self::Flat32SchedDemo => GuestMode::Flat32SchedDemo,
            Self::Flat32VfsListDemo => GuestMode::Flat32VfsListDemo,
            Self::Flat32VfsReadDemo => GuestMode::Flat32VfsReadDemo,
            Self::Flat32Xex2ComboDemo => GuestMode::Flat32Xex2ComboDemo,
            Self::Flat32RelocSchedVfsXamDemo => GuestMode::Flat32RelocSchedVfsXamDemo,
            Self::Flat32VfsWriteBlockDemo => GuestMode::Flat32VfsWriteBlockDemo,
            Self::Flat32ImportRelocComboDemo => GuestMode::Flat32ImportRelocComboDemo,
            Self::Flat32StubHashTraceDemo => GuestMode::Flat32StubHashTraceDemo,
            Self::Flat32UnknownStubHashDemo => GuestMode::Flat32UnknownStubHashDemo,
            Self::Flat32StubHashTwoDemo => GuestMode::Flat32StubHashTwoDemo,
            Self::Flat32StubHashNamedOrdinalDemo => GuestMode::Flat32StubHashNamedOrdinalDemo,
            Self::Flat32StubInfoNamedOrdinalDemo => GuestMode::Flat32StubInfoNamedOrdinalDemo,
        }
    }
}

/// Ein virtualisierter x86_64-Gast über Windows Hypervisor Platform.
pub struct WhpxBackend {
    vp: VpGuard,
    ram: RamGuard,
    partition: PartitionGuard,
    api: WhpxApi,
    rip: u64,
    halted: bool,
    mmio_writes: Vec<(u64, u32)>,
    hypercalls: Vec<u32>,
    io_writes: Vec<(u16, u32, u8)>,
    auto_handle: bool,
    last_instruction_bytes: [u8; 16],
}

fn code_segment(long_mode: bool) -> WhvRegisterValue {
    WhvRegisterValue::from_segment(WhvSegment {
        base: 0,
        limit: 0xffff_ffff,
        selector: 8,
        // P | S | type=0xB (exec/read). D=1 für 32-Bit, L=1 für 64-Bit.
        attributes: if long_mode { 0xa09b } else { 0xc09b },
    })
}

fn data_segment() -> WhvRegisterValue {
    WhvRegisterValue::from_segment(WhvSegment {
        base: 0,
        limit: 0xffff_ffff,
        selector: 0x10,
        attributes: 0xc093, // P | S | D | G | type 0x3
    })
}

fn table_register() -> WhvRegisterValue {
    WhvRegisterValue::from_table(WhvTable {
        pad: [0; 3],
        limit: 0xffff,
        base: 0,
    })
}

pub use crate::x86_decode::{
    StoreSource, decode_instruction_len, decode_load_destination, decode_store_source,
};

fn initial_registers(mode: WhpxGuestMode) -> Vec<(u32, WhvRegisterValue)> {
    let long_mode = matches!(mode, WhpxGuestMode::Long64Mmio);
    let mut regs = Vec::new();

    if long_mode {
        // Reihenfolge: EFER.LME → CR4.PAE → CR0.PG → CR3 → Segmente → RIP.
        regs.push((REG_EFER, WhvRegisterValue::from_u64(0x100))); // LME
        regs.push((REG_CR4, WhvRegisterValue::from_u64(0x20))); // PAE
        regs.push((REG_CR0, WhvRegisterValue::from_u64(0x8000_0031))); // PG|PE|MP|NE
        regs.push((REG_CR3, WhvRegisterValue::from_u64(guest::PML4 as u64)));
    } else {
        // Flacher Protected Mode ohne Paging: GVA == GPA.
        regs.push((REG_CR0, WhvRegisterValue::from_u64(0x31))); // PE|MP|NE
    }

    regs.extend([
        (REG_CS, code_segment(long_mode)),
        (REG_DS, data_segment()),
        (REG_ES, data_segment()),
        (REG_FS, data_segment()),
        (REG_GS, data_segment()),
        (REG_SS, data_segment()),
        (REG_GDTR, table_register()),
        (REG_IDTR, table_register()),
        (REG_RSP, WhvRegisterValue::from_u64(RSP)),
        (REG_RFLAGS, WhvRegisterValue::from_u64(2)),
        (REG_RIP, WhvRegisterValue::from_u64(CODE as u64)),
        (REG_RAX, WhvRegisterValue::from_u64(0)),
    ]);
    regs
}

impl WhpxBackend {
    /// Erzeugt eine Partition mit einem VCPU und dem POC-Gast (Flat-32/MMIO).
    pub fn new() -> Result<Self> {
        Self::new_with_mode(WhpxGuestMode::Flat32Mmio)
    }

    /// Erzeugt eine Partition mit einem VCPU im gewählten POC-Gastmodus.
    pub fn new_with_mode(mode: WhpxGuestMode) -> Result<Self> {
        let api = WhpxApi::load()?;

        let mut handle = std::ptr::null_mut();
        check(
            unsafe { (api.create_partition)(&mut handle) },
            "WHvCreatePartition",
        )?;
        let partition = PartitionGuard {
            handle,
            delete: api.delete_partition,
        };

        let processor_count = 1u32;
        check(
            unsafe {
                (api.set_partition_property)(
                    handle,
                    PROP_PROCESSOR_COUNT,
                    &processor_count as *const u32 as *const c_void,
                    4,
                )
            },
            "WHvSetPartitionProperty(ProcessorCount)",
        )?;

        // Bit 5 = HypercallExit. GpaAccessFaultExit (Bit 14) bleibt aus:
        // WHPX soll Second-Level-Faults selbst auflösen; nur unmapped GPA
        // (unser MMIO-Ziel) führt zum MemoryAccess-Exit.
        let extended_exits: u64 = 1 << 5;
        check(
            unsafe {
                (api.set_partition_property)(
                    handle,
                    PROP_EXTENDED_VM_EXITS,
                    &extended_exits as *const u64 as *const c_void,
                    8,
                )
            },
            "WHvSetPartitionProperty(ExtendedVmExits)",
        )?;

        check(
            unsafe { (api.setup_partition)(handle) },
            "WHvSetupPartition",
        )?;

        let ptr = unsafe { alloc_ram(RAM_SIZE) }
            .ok_or(Error::Backend("VirtualAlloc für Gast-RAM fehlgeschlagen"))?;
        let ram = RamGuard {
            partition: handle,
            ptr,
            size: RAM_SIZE,
            unmap: api.unmap_gpa_range,
        };
        let host = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), RAM_SIZE) };
        guest::setup(host, mode.internal());

        check(
            unsafe { (api.map_gpa_range)(handle, ptr, 0, RAM_SIZE as u64, 7) },
            "WHvMapGpaRange",
        )?;

        let vp_index = 0u32;
        check(
            unsafe { (api.create_vp)(handle, vp_index, 0) },
            "WHvCreateVirtualProcessor",
        )?;
        let vp = VpGuard {
            partition: handle,
            index: vp_index,
            delete: api.delete_vp,
        };

        let registers = initial_registers(mode);
        let names: Vec<u32> = registers.iter().map(|(name, _)| *name).collect();
        let values: Vec<WhvRegisterValue> = registers.iter().map(|(_, value)| *value).collect();
        check(
            unsafe {
                (api.set_regs)(
                    handle,
                    vp_index,
                    names.as_ptr(),
                    names.len() as u32,
                    values.as_ptr(),
                )
            },
            "WHvSetVirtualProcessorRegisters",
        )?;

        // RAM-Guard muss nach der Partition, aber vor der API fallen.
        Ok(Self {
            vp,
            ram,
            partition,
            api,
            rip: CODE as u64,
            halted: false,
            mmio_writes: Vec::new(),
            hypercalls: Vec::new(),
            io_writes: Vec::new(),
            auto_handle: true,
            last_instruction_bytes: [0; 16],
        })
    }

    /// Alle bisher abgefangenen MMIO-Schreibzugriffe (GPA, Wert).
    pub fn mmio_writes(&self) -> &[(u64, u32)] {
        &self.mmio_writes
    }

    /// Alle bisher abgefangenen Hypercall-IDs (RAX beim VMCALL).
    pub fn hypercalls(&self) -> &[u32] {
        &self.hypercalls
    }

    /// Alle bisher abgefangenen I/O-Port-Schreibzugriffe (Port, Wert, Größe in Bytes).
    pub fn io_writes(&self) -> &[(u16, u32, u8)] {
        &self.io_writes
    }

    /// Größe des gemappten Gast-RAM in Bytes.
    pub fn ram_size(&self) -> usize {
        self.ram.size
    }

    /// Wenn `false`, liefert step() MMIO/IO/Hypercall-Exits roh zurück
    /// (kein RIP-Advance, keine interne Aufzeichnung). Machine dispatcht dann.
    pub fn set_auto_handle(&mut self, enabled: bool) {
        self.auto_handle = enabled;
    }

    /// Liest Bytes aus dem gemappten Gast-RAM.
    pub fn read_guest(&self, gpa: u64, len: usize) -> Result<Vec<u8>> {
        let start = usize::try_from(gpa).map_err(|_| Error::InvalidAddress(gpa))?;
        let end = start.checked_add(len).ok_or(Error::InvalidAddress(gpa))?;
        if end > self.ram.size {
            return Err(Error::InvalidAddress(gpa));
        }
        let host = unsafe { std::slice::from_raw_parts(self.ram.ptr.cast::<u8>(), self.ram.size) };
        Ok(host[start..end].to_vec())
    }

    /// Schreibt Bytes in den gemappten Gast-RAM.
    pub fn write_guest(&mut self, gpa: u64, data: &[u8]) -> Result<()> {
        let start = usize::try_from(gpa).map_err(|_| Error::InvalidAddress(gpa))?;
        let end = start
            .checked_add(data.len())
            .ok_or(Error::InvalidAddress(gpa))?;
        if end > self.ram.size {
            return Err(Error::InvalidAddress(gpa));
        }
        let host =
            unsafe { std::slice::from_raw_parts_mut(self.ram.ptr.cast::<u8>(), self.ram.size) };
        host[start..end].copy_from_slice(data);
        Ok(())
    }

    /// Liest ein 64-Bit-Register des vCPU.
    pub fn read_reg_u64(&self, name: u32) -> Result<u64> {
        let names = [name];
        let mut values = [WhvRegisterValue::from_u64(0)];
        check(
            unsafe {
                (self.api.get_regs)(
                    self.partition.handle,
                    self.vp.index,
                    names.as_ptr(),
                    1,
                    values.as_mut_ptr(),
                )
            },
            "WHvGetVirtualProcessorRegisters",
        )?;
        Ok(values[0].reg64)
    }

    /// Setzt ein 64-Bit-Register des vCPU.
    pub fn write_reg_u64(&mut self, name: u32, value: u64) -> Result<()> {
        let names = [name];
        let values = [WhvRegisterValue::from_u64(value)];
        check(
            unsafe {
                (self.api.set_regs)(
                    self.partition.handle,
                    self.vp.index,
                    names.as_ptr(),
                    1,
                    values.as_ptr(),
                )
            },
            "WHvSetVirtualProcessorRegisters",
        )?;
        if name == REG_RIP {
            self.rip = value;
        }
        Ok(())
    }

    /// Liest einen kompakten Register-Snapshot (Trace/Debug).
    pub fn snapshot(&self) -> Result<crate::CpuSnapshot> {
        let names = [
            REG_RIP, REG_RSP, REG_RAX, REG_RFLAGS, REG_CR0, REG_CR3, REG_CR4, REG_EFER,
        ];
        let mut values = [WhvRegisterValue::from_u64(0); 8];
        check(
            unsafe {
                (self.api.get_regs)(
                    self.partition.handle,
                    self.vp.index,
                    names.as_ptr(),
                    names.len() as u32,
                    values.as_mut_ptr(),
                )
            },
            "WHvGetVirtualProcessorRegisters",
        )?;
        Ok(crate::CpuSnapshot {
            rip: values[0].reg64,
            rsp: values[1].reg64,
            rax: values[2].reg64,
            rflags: values[3].reg64,
            cr0: values[4].reg64,
            cr3: values[5].reg64,
            cr4: values[6].reg64,
            efer: values[7].reg64,
        })
    }

    fn advance_rip_by(&mut self, length: u64) -> Result<()> {
        self.rip += length;
        let names = [REG_RIP];
        let values = [WhvRegisterValue::from_u64(self.rip)];
        check(
            unsafe {
                (self.api.set_regs)(
                    self.partition.handle,
                    self.vp.index,
                    names.as_ptr(),
                    1,
                    values.as_ptr(),
                )
            },
            "WHvSetVirtualProcessorRegisters(Rip)",
        )
    }

    /// Parst `WHV_X64_IO_PORT_ACCESS_CONTEXT` (Minimum 96 Bytes).
    /// `[0]=InstructionByteCount, [4..20]=InstructionBytes, [20..24]=AccessInfo,
    ///  [24..26]=PortNumber, [32..40]=Rax`.
    fn handle_io_port(&mut self, bytes: &[u8]) -> Result<ExitReason> {
        let instruction_length = bytes[0] as u64;
        let access_info = u32::from_le_bytes(bytes[20..24].try_into().expect("4 Bytes AccessInfo"));
        let port = u16::from_le_bytes(bytes[24..26].try_into().expect("2 Bytes PortNumber"));
        let rax = u64::from_le_bytes(bytes[32..40].try_into().expect("8 Bytes Rax"));
        let is_write = access_info & 1 == 1;
        let access_size = ((access_info >> 1) & 0x7) as u8;
        let len = if instruction_length == 0 {
            2
        } else {
            instruction_length
        };
        let value = match access_size {
            1 => (rax & 0xff) as u32,
            2 => (rax & 0xffff) as u32,
            4 => (rax & 0xffff_ffff) as u32,
            _ => rax as u32,
        };

        if !self.auto_handle {
            return Ok(ExitReason::IoPort {
                port,
                write: is_write,
                size: access_size,
                value,
                instruction_len: len as u8,
            });
        }

        if is_write {
            self.io_writes.push((port, value, access_size));
            self.advance_rip_by(len)?;
            Ok(ExitReason::IoPort {
                port,
                write: true,
                size: access_size,
                value,
                instruction_len: len as u8,
            })
        } else {
            Err(Error::Backend(
                "I/O-Port-Read ist im POC noch nicht implementiert",
            ))
        }
    }

    /// Parst `WHV_MEMORY_ACCESS_CONTEXT` (40 Bytes, WinHvPlatformDefs.h):
    /// `[0] InstructionByteCount, [1..4] Reserved, [4..20] InstructionBytes,
    ///  [20..24] AccessInfo, [24..32] Gpa, [32..40] Gva`.
    fn handle_mmio(&mut self, bytes: &[u8], vp_instruction_length: u64) -> Result<ExitReason> {
        let byte_count = bytes[0] as usize;
        let access_info = u32::from_le_bytes(bytes[20..24].try_into().expect("4 Bytes AccessInfo"));
        let gpa = u64::from_le_bytes(bytes[24..32].try_into().expect("8 Bytes Gpa"));
        let write = access_info & 0x3 == 1;
        self.last_instruction_bytes.copy_from_slice(&bytes[4..20]);

        // Decoder bevorzugen: VP-Exit-Length ist bei MMIO teils unzuverlässig.
        let instruction_length =
            if let Some(len) = decode_instruction_len(&self.last_instruction_bytes, byte_count) {
                len as u64
            } else if vp_instruction_length > 0 {
                vp_instruction_length
            } else {
                STORE_LEN
            };

        if !self.auto_handle {
            let mut value = 0u64;
            let mut size = 4u8;
            let instruction = &self.last_instruction_bytes[..byte_count.min(16)];
            if write {
                if let Some((src, sz)) = decode_store_source(instruction) {
                    size = sz;
                    value = match src {
                        StoreSource::Imm(v) => v,
                        StoreSource::Reg(reg) => self.read_reg_u64(reg).unwrap_or(0),
                    };
                }
            } else if let Some((_reg, sz)) = decode_load_destination(instruction) {
                size = sz;
            }
            return Ok(ExitReason::Mmio {
                addr: gpa,
                write,
                value,
                size,
                instruction_len: instruction_length as u8,
            });
        }

        if !(MMIO_GPA..=0x0001_0014).contains(&gpa) {
            return Err(Error::InvalidAddress(gpa));
        }
        if !write {
            return Err(Error::Backend(
                "MMIO-Read ist im POC noch nicht implementiert (auto_handle)",
            ));
        }

        let instruction = &self.last_instruction_bytes[..byte_count.min(16)];
        let (src, size) = decode_store_source(instruction).ok_or_else(|| {
            Error::BackendDetail(format!(
                "MMIO-Write decode fehlgeschlagen: gpa=0x{gpa:x} bytes={:02x?}",
                instruction
            ))
        })?;
        let value = match src {
            StoreSource::Imm(v) => v,
            StoreSource::Reg(reg) => self.read_reg_u64(reg)?,
        };
        self.mmio_writes.push((gpa, value as u32));
        self.advance_rip_by(instruction_length)?;
        Ok(ExitReason::Mmio {
            addr: gpa,
            write: true,
            value,
            size,
            instruction_len: instruction_length as u8,
        })
    }
}

impl Backend for WhpxBackend {
    fn name(&self) -> &'static str {
        "whpx"
    }

    fn instruction_pointer(&self) -> GuestPhys {
        GuestPhys::new(self.rip)
    }

    fn advance_rip(&mut self, len: u64) -> Result<()> {
        self.advance_rip_by(len)
    }

    fn handles_exits(&self) -> bool {
        self.auto_handle
    }

    fn inject_io_read(&mut self, value: u32, size: u8) -> Result<()> {
        let current = self.read_reg_u64(REG_RAX)?;
        let merged = match size {
            1 => (current & !0xff) | (value as u64 & 0xff),
            2 => (current & !0xffff) | (value as u64 & 0xffff),
            4 => value as u64, // 32-bit write zero-extends
            _ => value as u64,
        };
        self.write_reg_u64(REG_RAX, merged)
    }

    fn inject_mmio_read(&mut self, value: u64, _size: u8, _instruction_bytes: &[u8]) -> Result<()> {
        let (reg, size) = decode_load_destination(&self.last_instruction_bytes)
            .ok_or(Error::Backend("MMIO-Read: Zielregister nicht dekodierbar"))?;
        let current = self.read_reg_u64(reg)?;
        let merged = match size {
            1 => (current & !0xff) | (value & 0xff),
            2 => (current & !0xffff) | (value & 0xffff),
            4 => value & 0xffff_ffff,
            8 => value,
            _ => value,
        };
        self.write_reg_u64(reg, merged)
    }

    fn snapshot(&self) -> Result<crate::CpuSnapshot> {
        WhpxBackend::snapshot(self)
    }

    fn read_guest(&self, gpa: u64, len: usize) -> Result<Vec<u8>> {
        WhpxBackend::read_guest(self, gpa, len)
    }

    fn write_guest(&mut self, gpa: u64, bytes: &[u8]) -> Result<()> {
        WhpxBackend::write_guest(self, gpa, bytes)
    }

    fn read_reg_u64(&self, reg: u32) -> Result<u64> {
        WhpxBackend::read_reg_u64(self, reg)
    }

    fn write_reg_u64(&mut self, reg: u32, value: u64) -> Result<()> {
        WhpxBackend::write_reg_u64(self, reg, value)
    }

    fn step(&mut self) -> Result<ExitReason> {
        if self.halted {
            return Ok(ExitReason::Halted);
        }

        let mut context = WhvRunVpExitContext::zeroed();
        check(
            unsafe {
                (self.api.run_vp)(
                    self.partition.handle,
                    self.vp.index,
                    &mut context as *mut WhvRunVpExitContext as *mut c_void,
                    size_of::<WhvRunVpExitContext>() as u32,
                )
            },
            "WHvRunVirtualProcessor",
        )?;

        self.rip = context.vp.rip;

        match context.exit_reason {
            EXIT_X64_HALT => {
                self.halted = true;
                Ok(ExitReason::Halted)
            }
            EXIT_MEMORY_ACCESS => {
                let bytes = context.data_bytes();
                // WHV_X64_VP_EXIT_CONTEXT.InstructionLength (Bits 0..3).
                let vp_len = (context.vp.instruction_and_cr8 & 0x0f) as u64;
                let len = if vp_len == 0 { STORE_LEN } else { vp_len };
                self.handle_mmio(bytes, len)
            }
            EXIT_X64_IO_PORT_ACCESS => {
                let bytes = context.data_bytes();
                self.handle_io_port(bytes)
            }
            EXIT_HYPERCALL => {
                let bytes = context.data_bytes();
                // WHV_X64_HYPERCALL_CONTEXT.Rax liegt am Anfang.
                let id = u64::from_le_bytes(bytes[0..8].try_into().expect("Rax")) as u32;
                let instruction_len = (context.vp.instruction_and_cr8 & 0x0f) as u64;
                // VMCALL ist 3 Bytes; Fallback falls WHPX keine Länge liefert.
                let len = if instruction_len == 0 {
                    3
                } else {
                    instruction_len
                };
                if !self.auto_handle {
                    return Ok(ExitReason::Hypercall {
                        id,
                        instruction_len: len as u8,
                    });
                }
                self.hypercalls.push(id);
                self.advance_rip_by(len)?;
                Ok(ExitReason::Hypercall {
                    id,
                    instruction_len: len as u8,
                })
            }
            other => Ok(ExitReason::Unknown(other)),
        }
    }

    fn run(&mut self, budget: u64) -> Result<ExitReason> {
        for _ in 0..budget {
            let reason = self.step()?;
            if reason == ExitReason::Halted {
                return Ok(reason);
            }
        }
        Ok(ExitReason::BudgetExhausted)
    }
}

/// Prüft, ob WHPX auf diesem Host verfügbar ist (DLL ladbar + HypervisorPresent).
/// Erstellt keine Partition und verändert keinen globalen Zustand.
pub fn probe() -> Result<()> {
    let _api = WhpxApi::load()?;
    Ok(())
}

/// Gibt die POC-Gast-Payload-Bytes für einen Modus zurück (für ELF/Boot-Experimente).
pub fn guest_payload(mode: WhpxGuestMode) -> Vec<u8> {
    mode.internal().payload()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_len_a1_moffs32() {
        let bytes = [0xA1, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(5));
    }

    #[test]
    fn decode_len_c7_disp32_imm32() {
        let bytes = [0xC7, 0x00, 0xEF, 0xBE, 0xAD, 0xDE];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(6));
    }

    #[test]
    fn decode_len_movzx_load() {
        let bytes = [0x0F, 0xB6, 0x05, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(7));
    }

    #[test]
    fn decode_load_a1_eax() {
        let bytes = [0xA1, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_RAX, 4)));
    }

    #[test]
    fn decode_load_8b_eax_disp32() {
        let bytes = [0x8B, 0x05, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_RAX, 4)));
    }

    #[test]
    fn decode_load_movzx_byte() {
        let bytes = [0x0F, 0xB6, 0x05, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_RAX, 4)));
    }

    #[test]
    fn decode_store_c7_imm32() {
        let bytes = [0xC7, 0x00, 0xEF, 0xBE, 0xAD, 0xDE];
        match decode_store_source(&bytes) {
            Some((StoreSource::Imm(v), 4)) => assert_eq!(v, 0xDEAD_BEEF),
            other => panic!(
                "unexpected: {:?}",
                other.map(|(s, sz)| (matches!(s, StoreSource::Imm(_)), sz))
            ),
        }
    }

    #[test]
    fn decode_store_89_eax() {
        let bytes = [0x89, 0x05, 0x00, 0x00, 0x01, 0x00]; // mov [disp32], eax
        match decode_store_source(&bytes) {
            Some((StoreSource::Reg(reg), 4)) => assert_eq!(reg, api::REG_RAX),
            other => panic!(
                "unexpected: {:?}",
                other.map(|(s, sz)| (matches!(s, StoreSource::Reg(_)), sz))
            ),
        }
    }

    #[test]
    fn decode_store_89_rex_r_r9() {
        // 44 89 0D xx xx xx xx = mov [rip/disp32], r9d (REX.R)
        let bytes = [0x44, 0x89, 0x0D, 0x00, 0x00, 0x01, 0x00];
        match decode_store_source(&bytes) {
            Some((StoreSource::Reg(reg), 4)) => assert_eq!(reg, api::REG_R9),
            other => panic!("unexpected: {:?}", other.map(|(_, sz)| sz)),
        }
    }

    #[test]
    fn decode_store_c7_rex_w_imm32_signextended() {
        // 48 C7 05 xx xx xx xx FF FF FF FF = mov qword ptr [disp32], -1
        let bytes = [
            0x48, 0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
        ];
        match decode_store_source(&bytes) {
            Some((StoreSource::Imm(v), 8)) => assert_eq!(v, u64::MAX),
            other => panic!("unexpected: {:?}", other.map(|(_, sz)| sz)),
        }
    }

    #[test]
    fn decode_store_c7_operand16() {
        // 66 C7 05 xx xx xx xx 34 12 = mov word ptr [disp32], 0x1234
        let bytes = [0x66, 0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x34, 0x12];
        match decode_store_source(&bytes) {
            Some((StoreSource::Imm(v), 2)) => assert_eq!(v, 0x1234),
            other => panic!("unexpected: {:?}", other.map(|(_, sz)| sz)),
        }
    }

    #[test]
    fn decode_len_c7_rex_w_imm32() {
        // REX.W C7 /0 disp32 imm32 => 3(prefix+op+modrm) + 4 disp + 4 imm = 11? Actually:
        // 48 C7 05 disp32 imm32 => len 1 + 1 + 1 + 4 + 4 = 11
        let bytes = [
            0x48, 0xC7, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00,
        ];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(11));
    }

    #[test]
    fn decode_len_store_sib_disp32() {
        // 89 04 25 00 00 01 00 = mov [disp32], eax (SIB form)
        let bytes = [0x89, 0x04, 0x25, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(7));
    }

    #[test]
    fn decode_load_8a_al_disp32() {
        let bytes = [0x8A, 0x05, 0x00, 0x00, 0x01, 0x00]; // mov al, [disp32]
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_RAX, 1)));
    }

    #[test]
    fn decode_load_8b_rex_w_rax_disp32() {
        // 48 8B 05 xx xx xx xx = mov rax, [rip+disp32]
        let bytes = [0x48, 0x8B, 0x05, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_RAX, 8)));
    }

    #[test]
    fn decode_load_8b_rex_r_r9_disp32() {
        // 4C 8B 0D xx xx xx xx = mov r9, [rip+disp32] (REX.R + REX.W? 4C = 01001100 => W+R)
        let bytes = [0x4C, 0x8B, 0x0D, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_load_destination(&bytes), Some((api::REG_R9, 8)));
    }

    #[test]
    fn decode_unknown_opcode_schlaegt_sauber_fehl() {
        // 0x0F 0xA0 push fs (unsupported in our decoder)
        let bytes = [0x0F, 0xA0, 0x00, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), None);
        assert_eq!(decode_store_source(&bytes), None);
        assert_eq!(decode_load_destination(&bytes), None);
    }

    #[test]
    fn decode_len_ff_inc_rm32() {
        // FF 00 = inc dword ptr [rax]
        let bytes = [0xFF, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(2));
    }

    #[test]
    fn decode_len_81_add_rm32_imm32() {
        // 81 05 xx xx xx xx yy yy yy yy = add dword ptr [rip+disp32], imm32
        let bytes = [0x81, 0x05, 0x00, 0x00, 0x01, 0x00, 0x78, 0x56, 0x34, 0x12];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(10));
    }

    #[test]
    fn decode_len_83_add_rm32_imm8() {
        // 83 05 xx xx xx xx yy = add dword ptr [rip+disp32], imm8
        let bytes = [0x83, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(7));
    }

    #[test]
    fn decode_len_0f_b1_cmpxchg() {
        // 0F B1 0D xx xx xx xx = cmpxchg [rip+disp32], ecx
        let bytes = [0x0F, 0xB1, 0x0D, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(decode_instruction_len(&bytes, bytes.len()), Some(7));
    }
}
