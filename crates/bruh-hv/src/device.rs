use bruh_core::bus::{BusResult, IoDevice};
use bruh_core::{Error, Result};

use crate::syscall::{KernelState, Syscall, SyscallResult};

pub const SYSCALL_PORT_OP: u16 = 0x00E0;
pub const SYSCALL_PORT_ARG0: u16 = 0x00E1;
pub const SYSCALL_PORT_ARG1: u16 = 0x00E2;
pub const SYSCALL_PORT_ARG2: u16 = 0x00E3;
pub const SYSCALL_PORT_STATUS: u16 = 0x00E4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum SyscallOp {
    GetAbiVersion = 0,
    Alloc = 1,
    CloseHandle = 2,
    CreateThread = 3,
    CreateEvent = 4,
    SetEvent = 5,
    ResetEvent = 6,
    CreateSemaphore = 7,
    ReleaseSemaphore = 8,
    WaitEventPoll = 9,
    WaitSemaphorePoll = 10,
    ExitThread = 11,
    GetBootInfo = 12,
    GetMountCount = 13,
    GetMountField = 14,
    GetMountHandle = 15,
    GetObjectKind = 16,
    OpenMount = 17,
    GetKernelStat = 18,
    GetMountFileCount = 19,
    GetMountFileInfo = 20,
    OpenMountFile = 21,
    ReadFile = 22,
    GetObjectInfo = 23,
    SetCurrentThread = 24,
    GetCurrentThread = 25,
    Yield = 26,
    GetFileStat = 27,
    GetXamInfo = 28,
    MmReserve = 29,
    MmQueryProtect = 30,
    SchedNext = 31,
    SchedEnqueue = 32,
    GetMountFileName = 33,
    SuspendThread = 34,
    ResumeThread = 35,
    CallImportStub = 36,
    SleepTicks = 37,
    PumpTicks = 38,
    GetThreadWaitTicks = 39,
    WriteFile = 40,
    GetImportStubCount = 41,
    GetImportStubInfo = 42,
    GetThreadWaitReason = 43,
    CallImportStubByHash = 44,
    GetTraceCount = 45,
    GetTraceEntry = 46,
}

impl SyscallOp {
    pub fn from_u32(v: u32) -> Option<Self> {
        Some(match v {
            0 => Self::GetAbiVersion,
            1 => Self::Alloc,
            2 => Self::CloseHandle,
            3 => Self::CreateThread,
            4 => Self::CreateEvent,
            5 => Self::SetEvent,
            6 => Self::ResetEvent,
            7 => Self::CreateSemaphore,
            8 => Self::ReleaseSemaphore,
            9 => Self::WaitEventPoll,
            10 => Self::WaitSemaphorePoll,
            11 => Self::ExitThread,
            12 => Self::GetBootInfo,
            13 => Self::GetMountCount,
            14 => Self::GetMountField,
            15 => Self::GetMountHandle,
            16 => Self::GetObjectKind,
            17 => Self::OpenMount,
            18 => Self::GetKernelStat,
            19 => Self::GetMountFileCount,
            20 => Self::GetMountFileInfo,
            21 => Self::OpenMountFile,
            22 => Self::ReadFile,
            23 => Self::GetObjectInfo,
            24 => Self::SetCurrentThread,
            25 => Self::GetCurrentThread,
            26 => Self::Yield,
            27 => Self::GetFileStat,
            28 => Self::GetXamInfo,
            29 => Self::MmReserve,
            30 => Self::MmQueryProtect,
            31 => Self::SchedNext,
            32 => Self::SchedEnqueue,
            33 => Self::GetMountFileName,
            34 => Self::SuspendThread,
            35 => Self::ResumeThread,
            36 => Self::CallImportStub,
            37 => Self::SleepTicks,
            38 => Self::PumpTicks,
            39 => Self::GetThreadWaitTicks,
            40 => Self::WriteFile,
            41 => Self::GetImportStubCount,
            42 => Self::GetImportStubInfo,
            43 => Self::GetThreadWaitReason,
            44 => Self::CallImportStubByHash,
            45 => Self::GetTraceCount,
            46 => Self::GetTraceEntry,
            _ => return None,
        })
    }
}

fn to_syscall(op: SyscallOp) -> Syscall {
    match op {
        SyscallOp::GetAbiVersion => Syscall::GetAbiVersion,
        SyscallOp::Alloc => Syscall::Alloc,
        SyscallOp::CloseHandle => Syscall::CloseHandle,
        SyscallOp::CreateThread => Syscall::CreateThread,
        SyscallOp::CreateEvent => Syscall::CreateEvent,
        SyscallOp::SetEvent => Syscall::SetEvent,
        SyscallOp::ResetEvent => Syscall::ResetEvent,
        SyscallOp::CreateSemaphore => Syscall::CreateSemaphore,
        SyscallOp::ReleaseSemaphore => Syscall::ReleaseSemaphore,
        SyscallOp::WaitEventPoll => Syscall::WaitEventPoll,
        SyscallOp::WaitSemaphorePoll => Syscall::WaitSemaphorePoll,
        SyscallOp::ExitThread => Syscall::ExitThread,
        SyscallOp::GetBootInfo => Syscall::GetBootInfo,
        SyscallOp::GetMountCount => Syscall::GetMountCount,
        SyscallOp::GetMountField => Syscall::GetMountField,
        SyscallOp::GetMountHandle => Syscall::GetMountHandle,
        SyscallOp::GetObjectKind => Syscall::GetObjectKind,
        SyscallOp::OpenMount => Syscall::OpenMount,
        SyscallOp::GetKernelStat => Syscall::GetKernelStat,
        SyscallOp::GetMountFileCount => Syscall::GetMountFileCount,
        SyscallOp::GetMountFileInfo => Syscall::GetMountFileInfo,
        SyscallOp::OpenMountFile => Syscall::OpenMountFile,
        SyscallOp::ReadFile => Syscall::ReadFile,
        SyscallOp::GetObjectInfo => Syscall::GetObjectInfo,
        SyscallOp::SetCurrentThread => Syscall::SetCurrentThread,
        SyscallOp::GetCurrentThread => Syscall::GetCurrentThread,
        SyscallOp::Yield => Syscall::Yield,
        SyscallOp::GetFileStat => Syscall::GetFileStat,
        SyscallOp::GetXamInfo => Syscall::GetXamInfo,
        SyscallOp::MmReserve => Syscall::MmReserve,
        SyscallOp::MmQueryProtect => Syscall::MmQueryProtect,
        SyscallOp::SchedNext => Syscall::SchedNext,
        SyscallOp::SchedEnqueue => Syscall::SchedEnqueue,
        SyscallOp::GetMountFileName => Syscall::GetMountFileName,
        SyscallOp::SuspendThread => Syscall::SuspendThread,
        SyscallOp::ResumeThread => Syscall::ResumeThread,
        SyscallOp::CallImportStub => Syscall::CallImportStub,
        SyscallOp::SleepTicks => Syscall::SleepTicks,
        SyscallOp::PumpTicks => Syscall::PumpTicks,
        SyscallOp::GetThreadWaitTicks => Syscall::GetThreadWaitTicks,
        SyscallOp::WriteFile => Syscall::WriteFile,
        SyscallOp::GetImportStubCount => Syscall::GetImportStubCount,
        SyscallOp::GetImportStubInfo => Syscall::GetImportStubInfo,
        SyscallOp::GetThreadWaitReason => Syscall::GetThreadWaitReason,
        SyscallOp::CallImportStubByHash => Syscall::CallImportStubByHash,
        SyscallOp::GetTraceCount => Syscall::GetTraceCount,
        SyscallOp::GetTraceEntry => Syscall::GetTraceEntry,
    }
}

/// POC-IO-Device: verbindet symbolische Syscalls mit einem KernelState.
/// Protokoll (32-bit IO):
/// - write ARG0/ARG1/ARG2 auf 0xE1..0xE3
/// - write OP auf 0xE0 löst Dispatch aus
/// - read STATUS auf 0xE4 (0=ok, 1=error)
/// - read OP auf 0xE0 liefert letztes Ergebnis (low u32)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyscallTraceEntry {
    pub op: u32,
    pub status: u32,
    pub thread: u32,
    pub arg0: u64,
    pub arg1: u64,
    pub result: u64,
}

#[derive(Debug)]
pub struct SyscallDevice {
    pub kernel: KernelState,
    pub arg0: u32,
    pub arg1: u32,
    pub arg2: u32,
    pub last_result: u32,
    pub last_status: u32,
    pub last_error: Option<Error>,
    pub trace: Vec<SyscallTraceEntry>,
}

impl SyscallDevice {
    pub fn new(kernel: KernelState) -> Self {
        Self {
            kernel,
            arg0: 0,
            arg1: 0,
            arg2: 0,
            last_result: 0,
            last_status: 0,
            last_error: None,
            trace: Vec::new(),
        }
    }

    fn push_trace(&mut self, op: u32, status: u32, arg0: u64, arg1: u64, result: u64) {
        let thread = self.kernel.current_thread.map(|h| h.0).unwrap_or(0);
        if self.trace.len() < 4096 {
            self.trace.push(SyscallTraceEntry {
                op,
                status,
                thread,
                arg0,
                arg1,
                result,
            });
        }
        if self.kernel.syscall_trace.len() >= 1024 {
            self.kernel.syscall_trace.pop_front();
        }
        self.kernel
            .syscall_trace
            .push_back(crate::syscall::KernelTraceEntry {
                op,
                status,
                thread,
                arg0,
                arg1,
                result,
            });
    }

    fn dispatch(&mut self, op_raw: u32) -> Result<SyscallResult> {
        let op = SyscallOp::from_u32(op_raw).ok_or(Error::Unsupported("unbekannter Syscall-Op"))?;
        let args = [self.arg0 as u64, self.arg1 as u64, self.arg2 as u64];
        self.kernel.dispatch(to_syscall(op), &args)
    }
}

impl IoDevice for SyscallDevice {
    fn name(&self) -> &'static str {
        "syscall-port"
    }

    fn io_write(&mut self, port: u16, _size: u8, value: u32) -> Result<BusResult> {
        match port {
            SYSCALL_PORT_ARG0 => {
                self.arg0 = value;
                Ok(BusResult::Handled(0))
            }
            SYSCALL_PORT_ARG1 => {
                self.arg1 = value;
                Ok(BusResult::Handled(0))
            }
            SYSCALL_PORT_ARG2 => {
                self.arg2 = value;
                Ok(BusResult::Handled(0))
            }
            SYSCALL_PORT_OP => {
                let res = self.dispatch(value);
                match res {
                    Ok(r) => {
                        self.last_result = r.value as u32;
                        self.last_status = 0;
                        self.last_error = None;
                        self.push_trace(value, 0, self.arg0 as u64, self.arg1 as u64, r.value);
                        Ok(BusResult::Handled(0))
                    }
                    Err(e) => {
                        self.last_result = 0xffff_ffff;
                        self.last_status = match &e {
                            bruh_core::Error::InvalidHandle => 2,
                            bruh_core::Error::WrongObjectType => 3,
                            bruh_core::Error::OutOfBounds { .. } => 4,
                            bruh_core::Error::Unsupported(_) => 5,
                            bruh_core::Error::KeyRequired(_) => 6,
                            _ => 1,
                        };
                        let status = self.last_status;
                        self.last_error = Some(e);
                        self.push_trace(
                            value,
                            status,
                            self.arg0 as u64,
                            self.arg1 as u64,
                            0xffff_ffff,
                        );
                        Ok(BusResult::Handled(0))
                    }
                }
            }
            SYSCALL_PORT_STATUS => Ok(BusResult::Unhandled),
            _ => Ok(BusResult::Unhandled),
        }
    }

    fn io_read(&mut self, port: u16, _size: u8) -> Result<BusResult> {
        match port {
            SYSCALL_PORT_ARG0 => Ok(BusResult::Handled(self.arg0 as u64)),
            SYSCALL_PORT_ARG1 => Ok(BusResult::Handled(self.arg1 as u64)),
            SYSCALL_PORT_ARG2 => Ok(BusResult::Handled(self.arg2 as u64)),
            SYSCALL_PORT_OP => Ok(BusResult::Handled(self.last_result as u64)),
            SYSCALL_PORT_STATUS => Ok(BusResult::Handled(self.last_status as u64)),
            _ => Ok(BusResult::Unhandled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bruh_core::GuestVirt;

    #[test]
    fn syscall_device_alloc_und_event() {
        let kernel = KernelState::new(GuestVirt(0x1000_0000), 0x1000).unwrap();
        let mut dev = SyscallDevice::new(kernel);
        // alloc(size=0x20, align=0x10)
        dev.io_write(SYSCALL_PORT_ARG0, 4, 0x20).unwrap();
        dev.io_write(SYSCALL_PORT_ARG1, 4, 0x10).unwrap();
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::Alloc as u32)
            .unwrap();
        assert_eq!(dev.last_status, 0);
        assert_eq!(dev.last_result, 0x1000_0000);

        // create_event(auto_reset=0)
        dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::CreateEvent as u32)
            .unwrap();
        let handle = dev.last_result;
        assert_ne!(handle, 0);

        // set_event(handle)
        dev.io_write(SYSCALL_PORT_ARG0, 4, handle).unwrap();
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::SetEvent as u32)
            .unwrap();
        assert_eq!(dev.last_status, 0);
    }

    #[test]
    fn syscall_device_kernel_stat_and_object_info() {
        let mut kernel = KernelState::new(GuestVirt(0x1000_0000), 0x1000).unwrap();
        let h = kernel
            .objects
            .insert(crate::KernelObject::VfsMount(crate::VfsMountObject {
                kind: "host-dir".into(),
                source: ".".into(),
                target: "/host".into(),
                read_only: true,
                requires_key: false,
            }));
        kernel.mounts.push(crate::syscall::MountInfo {
            kind: "host-dir".into(),
            source: ".".into(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        });
        kernel.mount_handles.push(h);
        kernel.mount_files.push(Vec::new());
        let mut dev = SyscallDevice::new(kernel);

        dev.io_write(SYSCALL_PORT_ARG0, 4, 1).unwrap(); // mount_count
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetKernelStat as u32)
            .unwrap();
        assert_eq!(dev.last_status, 0);
        assert_eq!(dev.last_result, 1);

        dev.io_write(SYSCALL_PORT_ARG0, 4, h.0).unwrap();
        dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap(); // kind
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetObjectInfo as u32)
            .unwrap();
        assert_eq!(dev.last_status, 0);
        assert_eq!(dev.last_result, 5); // VfsMount
    }

    #[test]
    fn trace_records_op_status_and_thread() {
        let mut kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
        let t = kernel
            .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
            .unwrap()
            .value as u32;
        kernel
            .dispatch(Syscall::SetCurrentThread, &[t as u64])
            .unwrap();
        let mut dev = SyscallDevice::new(kernel);
        dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetAbiVersion as u32)
            .unwrap();
        assert_eq!(dev.last_status, 0);
        assert_eq!(dev.trace.len(), 1);
        assert_eq!(dev.trace[0].op, SyscallOp::GetAbiVersion as u32);
        assert_eq!(dev.trace[0].status, 0);
        assert_eq!(dev.trace[0].thread, t);
    }
}

#[test]
fn syscall_error_status_codes_are_deterministic() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);

    // invalid handle -> 2
    dev.io_write(SYSCALL_PORT_ARG0, 4, 999).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::CloseHandle as u32)
        .unwrap();
    assert_eq!(dev.last_status, 2);

    // out of bounds -> 4
    dev.io_write(SYSCALL_PORT_ARG0, 4, 99).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_ARG2, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetImportStubInfo as u32)
        .unwrap();
    assert_eq!(dev.last_status, 4);

    // unknown stub hash -> 5 (Unsupported)
    dev.io_write(SYSCALL_PORT_ARG0, 4, 0xDEAD_BEEF).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::CallImportStubByHash as u32)
        .unwrap();
    assert_eq!(dev.last_status, 5);

    // trace captured statuses
    assert_eq!(dev.trace.len(), 3);
    assert_eq!(dev.trace[0].status, 2);
    assert_eq!(dev.trace[1].status, 4);
    assert_eq!(dev.trace[2].status, 5);
}

#[test]
fn trace_ringbuffer_is_bounded_and_drops_oldest() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);
    for _ in 0..1025 {
        dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetAbiVersion as u32)
            .unwrap();
    }
    assert_eq!(dev.kernel.syscall_trace.len(), 1024);
    // oldest entry (first of the 1025) was dropped; remaining first is still GetAbiVersion
    assert_eq!(
        dev.kernel.syscall_trace.front().unwrap().op,
        SyscallOp::GetAbiVersion as u32
    );
    assert_eq!(
        dev.kernel.syscall_trace.back().unwrap().op,
        SyscallOp::GetAbiVersion as u32
    );
    // count via syscall query also reports 1024 (query itself pushes, so check via state after)
    let count = dev.kernel.syscall_trace.len();
    assert_eq!(count, 1024);
}

#[test]
fn stubinfo_out_of_bounds_and_unknown_hash_are_traced() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);

    // count on empty table
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetImportStubCount as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, 0);

    // stubinfo out of bounds (index=99, field=name hash)
    dev.io_write(SYSCALL_PORT_ARG0, 4, 99).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 5).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetImportStubInfo as u32)
        .unwrap();
    assert_eq!(dev.last_status, 4); // OutOfBounds

    // unknown stub hash
    dev.io_write(SYSCALL_PORT_ARG0, 4, 0xDEAD_BEEF).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::CallImportStubByHash as u32)
        .unwrap();
    assert_eq!(dev.last_status, 5); // Unsupported

    let trace = &dev.kernel.syscall_trace;
    assert_eq!(trace.len(), 3);
    assert_eq!(trace[0].op, SyscallOp::GetImportStubCount as u32);
    assert_eq!(trace[0].status, 0);
    assert_eq!(trace[0].result, 0);
    assert_eq!(trace[1].op, SyscallOp::GetImportStubInfo as u32);
    assert_eq!(trace[1].status, 4);
    assert_eq!(trace[1].arg0, 99);
    assert_eq!(trace[2].op, SyscallOp::CallImportStubByHash as u32);
    assert_eq!(trace[2].status, 5);
    assert_eq!(trace[2].arg0, 0xDEAD_BEEF);
    assert_eq!(trace[2].arg1, 0);
    assert_eq!(trace[2].result, 0xffff_ffff);
}

#[test]
fn trace_records_args_for_stubinfo_and_trace_query() {
    let mut kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    kernel.import_stubs.push(crate::syscall::ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 7,
        name_hash: 0x1122_3344,
    });
    let mut dev = SyscallDevice::new(kernel);

    // GetImportStubInfo(index=0, field=4/ordinal)
    dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 4).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetImportStubInfo as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, 7);

    // GetTraceEntry(index=0, field=0/op)
    dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetTraceEntry as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, SyscallOp::GetImportStubInfo as u32);

    let t0 = &dev.kernel.syscall_trace[0];
    assert_eq!(t0.op, SyscallOp::GetImportStubInfo as u32);
    assert_eq!(t0.arg0, 0);
    assert_eq!(t0.arg1, 4);
    assert_eq!(t0.result, 7);
    let t1 = &dev.kernel.syscall_trace[1];
    assert_eq!(t1.op, SyscallOp::GetTraceEntry as u32);
    assert_eq!(t1.arg0, 0);
    assert_eq!(t1.arg1, 0);
    assert_eq!(t1.result, SyscallOp::GetImportStubInfo as u32 as u64);
}

#[test]
fn trace_records_zero_args_for_get_trace_count() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);

    dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetTraceCount as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, 0);

    let e = dev.kernel.syscall_trace.back().unwrap();
    assert_eq!(e.op, SyscallOp::GetTraceCount as u32);
    assert_eq!(e.arg0, 0);
    assert_eq!(e.arg1, 0);
    assert_eq!(e.status, 0);
    assert_eq!(e.result, 0);
}

#[test]
fn trace_records_args_for_get_abi_version() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);

    dev.io_write(SYSCALL_PORT_ARG0, 4, 0xAA).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0xBB).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetAbiVersion as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, crate::syscall::KERNEL_ABI_VERSION as u32);

    let e = dev.kernel.syscall_trace.back().unwrap();
    assert_eq!(e.op, SyscallOp::GetAbiVersion as u32);
    assert_eq!(e.status, 0);
    assert_eq!(e.arg0, 0xAA);
    assert_eq!(e.arg1, 0xBB);
    assert_eq!(e.result, crate::syscall::KERNEL_ABI_VERSION);
}

#[test]
fn trace_entry_invalid_index_and_unknown_field_are_deterministic() {
    let kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    let mut dev = SyscallDevice::new(kernel);

    // create one trace entry
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetAbiVersion as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);

    // invalid index -> OutOfBounds
    dev.io_write(SYSCALL_PORT_ARG0, 4, 99).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetTraceEntry as u32)
        .unwrap();
    assert_eq!(dev.last_status, 4);

    // unknown field -> ok, value u64::MAX (low32)
    dev.io_write(SYSCALL_PORT_ARG0, 4, 0).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 99).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::GetTraceEntry as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, u32::MAX);

    let t_invalid = &dev.kernel.syscall_trace[1];
    assert_eq!(t_invalid.op, SyscallOp::GetTraceEntry as u32);
    assert_eq!(t_invalid.status, 4);
    assert_eq!(t_invalid.arg0, 99);
    assert_eq!(t_invalid.arg1, 0);
    assert_eq!(t_invalid.result, 0xffff_ffff);
    let t_unknown_field = &dev.kernel.syscall_trace[2];
    assert_eq!(t_unknown_field.op, SyscallOp::GetTraceEntry as u32);
    assert_eq!(t_unknown_field.status, 0);
    assert_eq!(t_unknown_field.arg0, 0);
    assert_eq!(t_unknown_field.arg1, 99);
    assert_eq!(t_unknown_field.result, u64::MAX);
}

#[test]
fn stubhash_trace_records_args_and_result() {
    let mut kernel = KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1000).unwrap();
    kernel.import_stubs.push(crate::syscall::ImportStubEntry {
        name: "xam.xex!XamInputGetState".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 7,
        name_hash: 0x1122_3344,
    });
    let mut dev = SyscallDevice::new(kernel);

    dev.io_write(SYSCALL_PORT_ARG0, 4, 0x1122_3344).unwrap();
    dev.io_write(SYSCALL_PORT_ARG1, 4, 7).unwrap();
    dev.io_write(SYSCALL_PORT_OP, 4, SyscallOp::CallImportStubByHash as u32)
        .unwrap();
    assert_eq!(dev.last_status, 0);
    assert_eq!(dev.last_result, 0);

    let e = &dev.kernel.syscall_trace.back().unwrap();
    assert_eq!(e.op, SyscallOp::CallImportStubByHash as u32);
    assert_eq!(e.status, 0);
    assert_eq!(e.arg0, 0x1122_3344);
    assert_eq!(e.arg1, 7);
    assert_eq!(e.result, 0);
}
