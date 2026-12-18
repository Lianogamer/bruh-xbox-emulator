//! WHPX-Backend (Phase 1): Partition, 1 VCPU, 64 KiB RAM, MMIO/Hypercall/HLT.
//! Getestet mit `cargo run -p bruh-cpu --example whpx_smoke` und `bruh smoke`.

mod api;
mod guest;

use std::ffi::c_void;
use std::mem::size_of;

use bruh_core::{Error, GuestPhys, Result};

use crate::{Backend, ExitReason};

use api::{
    alloc_ram, check, free_ram, WhpxApi, WhvRegisterValue, WhvRunVpExitContext, WhvSegment,
    WhvTable, EXIT_HYPERCALL, EXIT_MEMORY_ACCESS, EXIT_X64_HALT, EXIT_X64_IO_PORT_ACCESS,
    PROP_EXTENDED_VM_EXITS, PROP_PROCESSOR_COUNT, REG_CR0, REG_CR3, REG_CR4, REG_CS, REG_DS,
    REG_EFER, REG_ES, REG_FS, REG_GDTR, REG_GS, REG_IDTR, REG_RAX, REG_RFLAGS, REG_RIP, REG_RSP,
    REG_SS,
};
use guest::{GuestMode, CODE, MMIO_GPA, RAM_SIZE, RSP, STORE_LEN};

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
    /// Flacher Protected Mode. Zeichnet 32x32-RGBA in RAM und signalisiert Present via MMIO.
    Flat32Framebuffer,
}

impl WhpxGuestMode {
    fn internal(self) -> GuestMode {
        match self {
            Self::Flat32Mmio => GuestMode::Flat32Mmio,
            Self::Long64Mmio => GuestMode::Long64Mmio,
            Self::Flat32Hypercall => GuestMode::Flat32Hypercall,
            Self::Flat32Io => GuestMode::Flat32Io,
            Self::Flat32DebugCall => GuestMode::Flat32DebugCall,
            Self::Flat32Framebuffer => GuestMode::Flat32Framebuffer,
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

fn reg_from_index(index: u8) -> Option<u32> {
    Some(match index & 0x7 {
        0 => api::REG_RAX,
        1 => api::REG_RCX,
        2 => api::REG_RDX,
        3 => api::REG_RBX,
        4 => api::REG_RSP,
        5 => api::REG_RBP,
        6 => api::REG_RSI,
        7 => api::REG_RDI,
        _ => return None,
    })
}

fn decode_instruction_len(bytes: &[u8], available: usize) -> Option<u8> {
    let mut i = 0usize;
    let mut has_rex = false;
    while i < available.min(bytes.len()) {
        match bytes[i] {
            0x66 | 0x67 | 0xf0 | 0xf2 | 0xf3 | 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => i += 1,
            0x40..=0x4f => { has_rex = true; i += 1; }
            _ => break,
        }
    }
    let op = *bytes.get(i)?;
    let rest = |n: usize| -> Option<u8> { Some((i + n) as u8) };
    match op {
        0xa0 | 0xa2 | 0xe4 | 0xe6 => rest(2), // + imm8
        0xa1 | 0xa3 if !has_rex => rest(5),     // moffs32
        0xa1 | 0xa3 => rest(9),                 // moffs64 with REX.W (approx, rare)
        0xc7 => {
            let modrm = *bytes.get(i + 1)?;
            let modbits = modrm >> 6;
            let rm = modrm & 7;
            let sib = modbits != 3 && rm == 4;
            let disp = match modbits { 0 if rm == 5 => 4, 0 => 0, 1 => 1, 2 => 4, _ => 0 };
            let imm = 4;
            let base = 2 + if sib { 1 } else { 0 } + disp + imm;
            rest(base)
        }
        0x88..=0x8b => {
            let modrm = *bytes.get(i + 1)?;
            let modbits = modrm >> 6;
            let rm = modrm & 7;
            let sib = modbits != 3 && rm == 4;
            let disp = match modbits { 0 if rm == 5 => 4, 0 => 0, 1 => 1, 2 => 4, _ => 0 };
            rest(2 + if sib { 1 } else { 0 } + disp)
        }
        0xf4 => rest(1),
        _ => None,
    }
}

fn decode_load_destination(bytes: &[u8]) -> Option<(u32, u8)> {
    let mut i = 0usize;
    let mut rex = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            0x66 | 0x67 | 0xf2 | 0xf3 => { i += 1; continue; }
            0x40..=0x4f => { rex = b; i += 1; continue; }
            _ => break,
        }
    }
    let opcode = *bytes.get(i)?;
    match opcode {
        0x8a => {
            let modrm = *bytes.get(i + 1)?;
            let reg = ((modrm >> 3) & 7) | if rex & 0x04 != 0 { 8 } else { 0 };
            Some((reg_from_index(reg)?, 1))
        }
        0x8b => {
            let modrm = *bytes.get(i + 1)?;
            let reg = ((modrm >> 3) & 7) | if rex & 0x04 != 0 { 8 } else { 0 };
            let size = if rex & 0x08 != 0 { 8 } else { 4 };
            Some((reg_from_index(reg)?, size))
        }
        0xa0 => Some((REG_RAX, 1)),
        0xa1 => {
            let size = if rex & 0x08 != 0 { 8 } else { 4 };
            Some((REG_RAX, size))
        }
        _ => None,
    }
}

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
        let host = unsafe { std::slice::from_raw_parts_mut(self.ram.ptr.cast::<u8>(), self.ram.size) };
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
        let names = [REG_RIP, REG_RSP, REG_RAX, REG_RFLAGS, REG_CR0, REG_CR3, REG_CR4, REG_EFER];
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
        let access_info =
            u32::from_le_bytes(bytes[20..24].try_into().expect("4 Bytes AccessInfo"));
        let port = u16::from_le_bytes(bytes[24..26].try_into().expect("2 Bytes PortNumber"));
        let rax = u64::from_le_bytes(bytes[32..40].try_into().expect("8 Bytes Rax"));
        let is_write = access_info & 1 == 1;
        let access_size = ((access_info >> 1) & 0x7) as u8;
        let len = if instruction_length == 0 { 2 } else { instruction_length };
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
            Err(Error::Backend("I/O-Port-Read ist im POC noch nicht implementiert"))
        }
    }

    /// Parst `WHV_MEMORY_ACCESS_CONTEXT` (40 Bytes, WinHvPlatformDefs.h):
    /// `[0] InstructionByteCount, [1..4] Reserved, [4..20] InstructionBytes,
    ///  [20..24] AccessInfo, [24..32] Gpa, [32..40] Gva`.
    fn handle_mmio(&mut self, bytes: &[u8], vp_instruction_length: u64) -> Result<ExitReason> {
        let byte_count = bytes[0] as usize;
        let access_info =
            u32::from_le_bytes(bytes[20..24].try_into().expect("4 Bytes AccessInfo"));
        let gpa = u64::from_le_bytes(bytes[24..32].try_into().expect("8 Bytes Gpa"));
        let write = access_info & 0x3 == 1;
        self.last_instruction_bytes.copy_from_slice(&bytes[4..20]);

        // Decoder bevorzugen: VP-Exit-Length ist bei MMIO teils unzuverlässig.
        let instruction_length = if let Some(len) = decode_instruction_len(&self.last_instruction_bytes, byte_count) {
            len as u64
        } else if vp_instruction_length > 0 {
            vp_instruction_length
        } else {
            STORE_LEN
        };

        if !self.auto_handle {
            let mut value = 0u64;
            let mut size = 4u8;
            if write {
                let instruction = &bytes[4..4 + byte_count.min(16)];
                if instruction.first() == Some(&0xc7) && instruction.get(1) == Some(&0x00) {
                    value = u32::from_le_bytes(
                        instruction[2..6].try_into().expect("4 Bytes Immediate"),
                    ) as u64;
                    size = 4;
                }
            }
            return Ok(ExitReason::Mmio {
                addr: gpa,
                write,
                value,
                size,
                instruction_len: instruction_length as u8,
            });
        }

        if gpa != MMIO_GPA {
            return Err(Error::Backend("unerwartete MMIO-Adresse im POC"));
        }
        if !write {
            return Err(Error::Backend("MMIO-Read ist im POC noch nicht implementiert"));
        }

        let instruction = &bytes[4..4 + byte_count.min(16)];
        if instruction_length != STORE_LEN
            || instruction.first() != Some(&0xc7)
            || instruction.get(1) != Some(&0x00)
        {
            return Err(Error::Backend("unerwartete MMIO-Instruktion im POC"));
        }

        let value = u32::from_le_bytes(
            instruction[2..6]
                .try_into()
                .expect("4 Bytes Immediate"),
        );
        self.mmio_writes.push((gpa, value));
        self.advance_rip_by(instruction_length)?;
        Ok(ExitReason::Mmio {
            addr: gpa,
            write: true,
            value: value as u64,
            size: 4,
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
                let len = if instruction_len == 0 { 3 } else { instruction_len };
                if !self.auto_handle {
                    return Ok(ExitReason::Hypercall { id, instruction_len: len as u8 });
                }
                self.hypercalls.push(id);
                self.advance_rip_by(len)?;
                Ok(ExitReason::Hypercall { id, instruction_len: len as u8 })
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
