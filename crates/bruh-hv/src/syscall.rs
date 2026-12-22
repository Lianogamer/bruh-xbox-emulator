use bruh_core::{Error, GuestVirt, Result};

use crate::heap::GuestHeap;
use std::collections::VecDeque;

use crate::object::{
    AddressSpaceObject, EventObject, Handle, KernelObject, ObjectTable, SemaphoreObject,
    ThreadObject, VfsFileObject,
};

/// Symbolische Syscall-IDs (POC). Keine echten Xbox-IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syscall {
    /// () -> kernel abi version
    GetAbiVersion,
    /// (size, align) -> virt
    Alloc,
    /// (handle) -> 0
    CloseHandle,
    /// (entry, stack, name_ptr_dummy) -> handle
    CreateThread,
    /// (auto_reset) -> handle
    CreateEvent,
    /// (handle) -> 0
    SetEvent,
    /// (handle) -> 0
    ResetEvent,
    /// (initial, max) -> handle
    CreateSemaphore,
    /// (handle, count) -> previous_count
    ReleaseSemaphore,
    /// (handle) -> 0 wenn signalisiert (und ggf. auto-reset), sonst 1
    WaitEventPoll,
    /// (handle) -> 0 wenn acquired, sonst 1
    WaitSemaphorePoll,
    /// (code) -> 0
    ExitThread,
    /// (field_id) -> value (0=entry,1=image_base,2=image_size,3=exit_code,4=mount_table_gpa,5=mount_count,6=mount_entry_size)
    GetBootInfo,
    /// () -> mount_count
    GetMountCount,
    /// (index, field_id) -> value (0=flags[bit0=ro,bit1=requires_key],1=kind_len,2=source_len,3=target_len,4=blocked_reason[0=none,1=key_required])
    GetMountField,
    /// (index) -> mount handle (u32 in low bits)
    GetMountHandle,
    /// (handle) -> object kind tag (1=Thread,2=Event,3=Semaphore,4=AddressSpace,5=VfsMount,6=VfsFile)
    GetObjectKind,
    /// (index) -> mount handle if accessible, error if blocked (requires key / not available)
    OpenMount,
    /// (field) -> kernel stat (0=object_count,1=mount_count,2=abi_version,3=last_exit_code,4=blocked_mounts,5=readable_file_count,6=mount_objects,7=mount_handles)
    GetKernelStat,
    /// (mount_index) -> file count (read-only host mounts)
    GetMountFileCount,
    /// (mount_index, file_index, field) -> 0=size,1=name_len
    GetMountFileInfo,
    /// (mount_index, file_index) -> file handle (read-only)
    OpenMountFile,
    /// (file_handle, offset, len<=4) -> packed little-endian bytes
    ReadFile,
    /// (handle, field) -> generic object info (0=kind,1=type-specific)
    GetObjectInfo,
    /// (handle) -> 0 (setzt aktuellen Thread-Kontext, POC)
    SetCurrentThread,
    /// () -> current thread handle (0 wenn keiner)
    GetCurrentThread,
    /// () -> 0 (kooperativer Yield, POC)
    Yield,
    /// (file_handle) -> file size bytes
    GetFileStat,
    /// (field) -> deterministic XAM/service stub value
    GetXamInfo,
    /// (base, size, protect) -> 0 (reserve fixed guest memory region, POC)
    MmReserve,
    /// (addr) -> protect bits (or u64::MAX wenn unbekannt)
    MmQueryProtect,
    /// () -> next ready thread handle (0 wenn keiner), setzt current_thread
    SchedNext,
    /// (handle) -> 0 (enqueue thread into ready queue)
    SchedEnqueue,
    /// (mount_idx, file_idx, offset) -> packed name bytes (n<<32 | le32), wie ReadFile
    GetMountFileName,
    /// (handle) -> 0 (suspend thread metadata)
    SuspendThread,
    /// (handle) -> 0 (resume thread metadata, enqueued wenn nicht current)
    ResumeThread,
    /// (import_index) -> stub result (0) wenn bekannt/registriert, sonst Unsupported
    CallImportStub,
    /// (ticks) -> setzt Wait-Ticks auf current thread (Metadaten, kein echtes Timing)
    SleepTicks,
    /// (n) -> dekrementiert Wait-Ticks aller Threads, weckt faellige (Metadaten)
    PumpTicks,
    /// (handle) -> wait_ticks_remaining
    GetThreadWaitTicks,
    /// (file_handle, offset, byte) -> 0 (write; POC: read-only mount lehnt ab)
    WriteFile,
    /// () -> import stub count
    GetImportStubCount,
    /// (index, field, offset) -> field: 0=status(1=stub/0=unknown),1=stub_addr_lo32,2=name_len,3=name_packed8
    GetImportStubInfo,
    /// (handle) -> wait reason: 0=none,1=suspended,2=sleep_ticks,3=exited
    GetThreadWaitReason,
    /// (name_hash) -> call import stub by fnv1a32(name) (POC metadata dispatch)
    CallImportStubByHash,
    /// () -> syscall trace ringbuffer count
    GetTraceCount,
    /// (index, field) -> trace entry: 0=op,1=status,2=thread
    GetTraceEntry,
}

pub const KERNEL_ABI_VERSION: u64 = 1;

/// Ergebnis eines Syscalls (POC-Konvention).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyscallResult {
    pub value: u64,
}

impl SyscallResult {
    pub fn ok(value: u64) -> Self {
        Self { value }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BootInfo {
    pub image_base: u64,
    pub image_size: u64,
    pub entry: u64,
    pub mount_table_gpa: u64,
    pub mount_count: u64,
    pub mount_entry_size: u64,
    pub title_id: u64,
    pub import_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountInfo {
    pub kind: String,
    pub source: String,
    pub target: String,
    pub read_only: bool,
    pub requires_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountFileInfo {
    pub name: String,
    pub host_path: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStubEntry {
    pub name: String,
    pub status: String,
    pub stub_addr: u64,
    pub ordinal: u32,
    pub name_hash: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelTraceEntry {
    pub op: u32,
    pub status: u32,
    pub thread: u32,
    pub arg0: u64,
    pub arg1: u64,
    pub result: u64,
}

pub fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Minimaler Kernelzustand für Objekt-/Syscall-Skelett.
#[derive(Debug)]
pub struct KernelState {
    pub objects: ObjectTable,
    pub heap: GuestHeap,
    pub next_thread_name: u32,
    pub boot_info: BootInfo,
    pub last_exit_code: Option<u32>,
    pub mounts: Vec<MountInfo>,
    pub mount_handles: Vec<crate::object::Handle>,
    pub mount_files: Vec<Vec<MountFileInfo>>, // parallel zu mounts
    pub current_thread: Option<Handle>,
    pub ready_queue: VecDeque<Handle>,
    pub memory: crate::memory::GuestMemoryManager,
    pub import_stubs: Vec<ImportStubEntry>,
    pub import_stub_calls: Vec<(u32, u32)>, // (import_index, thread_handle)
    pub syscall_trace: VecDeque<KernelTraceEntry>,
}

impl KernelState {
    pub fn new(heap_base: GuestVirt, heap_size: u64) -> Result<Self> {
        Ok(Self {
            objects: ObjectTable::new(),
            heap: GuestHeap::new(heap_base, heap_size)?,
            next_thread_name: 1,
            boot_info: BootInfo::default(),
            last_exit_code: None,
            mounts: Vec::new(),
            mount_handles: Vec::new(),
            mount_files: Vec::new(),
            current_thread: None,
            ready_queue: VecDeque::new(),
            memory: crate::memory::GuestMemoryManager::new(0x1000)?,
            import_stubs: Vec::new(),
            import_stub_calls: Vec::new(),
            syscall_trace: VecDeque::new(),
        })
    }

    pub fn sched_enqueue(&mut self, h: Handle) -> Result<()> {
        let t = self.objects.get(h)?.as_thread()?;
        if t.exited.is_some() {
            return Err(Error::InvalidHandle);
        }
        if !self.ready_queue.contains(&h) && self.current_thread != Some(h) {
            self.ready_queue.push_back(h);
        }
        Ok(())
    }

    pub fn sched_select_next(&mut self) -> Option<Handle> {
        while let Some(h) = self.ready_queue.pop_front() {
            let ok = match self.objects.get(h).and_then(|o| o.as_thread()) {
                Ok(t) => t.exited.is_none() && !t.suspended,
                Err(_) => false,
            };
            if ok {
                self.current_thread = Some(h);
                if let Ok(obj) = self.objects.get_mut(h)
                    && let Ok(t) = obj.as_thread_mut()
                {
                    t.running = true;
                    t.suspended = false;
                }
                return Some(h);
            }
        }
        None
    }

    pub fn sched_yield(&mut self) -> Result<Option<Handle>> {
        if let Some(cur) = self.current_thread.take()
            && let Ok(obj) = self.objects.get_mut(cur)
            && let Ok(t) = obj.as_thread_mut()
            && t.exited.is_none()
        {
            t.running = false;
            if !t.suspended {
                self.ready_queue.push_back(cur);
            }
        }
        Ok(self.sched_select_next())
    }

    pub fn sched_block_current(&mut self) -> Result<Option<Handle>> {
        if let Some(cur) = self.current_thread.take()
            && let Ok(obj) = self.objects.get_mut(cur)
            && let Ok(t) = obj.as_thread_mut()
        {
            t.running = false;
            t.suspended = true;
        }
        Ok(self.sched_select_next())
    }

    pub fn sched_unblock(&mut self, h: Handle) -> Result<()> {
        let t = self.objects.get_mut(h)?.as_thread_mut()?;
        if t.exited.is_some() {
            return Err(Error::InvalidHandle);
        }
        t.suspended = false;
        if !self.ready_queue.contains(&h) && self.current_thread != Some(h) {
            self.ready_queue.push_back(h);
        }
        Ok(())
    }

    pub fn set_import_stubs(&mut self, entries: Vec<ImportStubEntry>) {
        self.boot_info.import_count = entries.len() as u64;
        self.import_stubs = entries;
    }

    pub fn push_import_stub(&mut self, name: &str, ordinal: u32, status: &str) {
        let idx = self.import_stubs.len() as u32;
        self.import_stubs.push(ImportStubEntry {
            name: name.into(),
            status: status.into(),
            stub_addr: 0xFFFF_0000u64 + (idx as u64) * 0x10,
            ordinal,
            name_hash: fnv1a32(name.as_bytes()),
        });
        self.boot_info.import_count = self.import_stubs.len() as u64;
    }

    pub fn seed_import_stubs_from_names(&mut self, names: &[String]) {
        let entries = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let lower = name.to_ascii_lowercase();
                let status = if lower.contains("xboxkrnl")
                    || lower.contains("xam")
                    || lower.contains("xbdm")
                    || lower.contains("xapi")
                {
                    "stub"
                } else {
                    "unknown"
                };
                let ordinal = name
                    .rsplit_once('#')
                    .and_then(|(_, o)| o.parse::<u32>().ok())
                    .unwrap_or(i as u32);
                ImportStubEntry {
                    name: name.clone(),
                    status: status.into(),
                    stub_addr: 0xFFFF_0000u64 + (i as u64) * 0x10,
                    ordinal,
                    name_hash: fnv1a32(name.as_bytes()),
                }
            })
            .collect();
        self.set_import_stubs(entries);
    }

    pub fn dispatch(&mut self, call: Syscall, args: &[u64]) -> Result<SyscallResult> {
        match call {
            Syscall::GetAbiVersion => Ok(SyscallResult::ok(KERNEL_ABI_VERSION)),
            Syscall::Alloc => {
                let size = *args
                    .first()
                    .ok_or(Error::Unsupported("Alloc: size fehlt"))?;
                let align = *args.get(1).unwrap_or(&0x10);
                let ptr = self.heap.alloc(size, align)?;
                Ok(SyscallResult::ok(ptr.0))
            }
            Syscall::CloseHandle => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("CloseHandle: handle fehlt"))?
                        as u32,
                );
                self.objects.close(h)?;
                Ok(SyscallResult::ok(0))
            }
            Syscall::CreateThread => {
                let entry = GuestVirt(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("CreateThread: entry fehlt"))?,
                );
                let stack = GuestVirt(
                    *args
                        .get(1)
                        .ok_or(Error::Unsupported("CreateThread: stack fehlt"))?,
                );
                let name = format!("thread-{}", self.next_thread_name);
                self.next_thread_name += 1;
                let h = self.objects.insert(KernelObject::Thread(ThreadObject {
                    name,
                    entry,
                    stack,
                    suspended: false,
                    exited: None,
                    running: false,
                    wait_ticks_remaining: 0,
                }));
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::CreateEvent => {
                let auto_reset = *args.first().unwrap_or(&0) != 0;
                let h = self.objects.insert(KernelObject::Event(EventObject {
                    name: "event".into(),
                    signaled: false,
                    auto_reset,
                }));
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::SetEvent => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("SetEvent: handle fehlt"))?
                        as u32,
                );
                let ev = self.objects.get_mut(h)?.as_event_mut()?;
                ev.signaled = true;
                Ok(SyscallResult::ok(0))
            }
            Syscall::ResetEvent => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("ResetEvent: handle fehlt"))?
                        as u32,
                );
                let ev = self.objects.get_mut(h)?.as_event_mut()?;
                ev.signaled = false;
                Ok(SyscallResult::ok(0))
            }
            Syscall::CreateSemaphore => {
                let initial = *args.first().unwrap_or(&0) as u32;
                let max = (*args.get(1).unwrap_or(&(initial as u64).max(1))) as u32;
                if max == 0 || initial > max {
                    return Err(Error::Unsupported("Semaphore-Parameter ungueltig"));
                }
                let h = self
                    .objects
                    .insert(KernelObject::Semaphore(SemaphoreObject {
                        name: "semaphore".into(),
                        count: initial,
                        max,
                    }));
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::ReleaseSemaphore => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("ReleaseSemaphore: handle fehlt"))?
                        as u32,
                );
                let count = *args.get(1).unwrap_or(&1) as u32;
                let sem = self.objects.get_mut(h)?.as_semaphore_mut()?;
                let prev = sem.count;
                let next = sem.count.checked_add(count).ok_or(Error::OutOfBounds {
                    addr: sem.count as u64,
                    len: count as u64,
                })?;
                if next > sem.max {
                    return Err(Error::OutOfBounds {
                        addr: sem.count as u64,
                        len: count as u64,
                    });
                }
                sem.count = next;
                Ok(SyscallResult::ok(prev as u64))
            }
            Syscall::WaitEventPoll => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("WaitEventPoll: handle fehlt"))?
                        as u32,
                );
                let ev = self.objects.get_mut(h)?.as_event_mut()?;
                if ev.signaled {
                    if ev.auto_reset {
                        ev.signaled = false;
                    }
                    Ok(SyscallResult::ok(0))
                } else {
                    Ok(SyscallResult::ok(1))
                }
            }
            Syscall::WaitSemaphorePoll => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("WaitSemaphorePoll: handle fehlt"))?
                        as u32,
                );
                let sem = self.objects.get_mut(h)?.as_semaphore_mut()?;
                if sem.count > 0 {
                    sem.count -= 1;
                    Ok(SyscallResult::ok(0))
                } else {
                    Ok(SyscallResult::ok(1))
                }
            }
            Syscall::ExitThread => {
                let code = *args.first().unwrap_or(&0) as u32;
                self.last_exit_code = Some(code);
                if let Some(h) = self.current_thread.take()
                    && let Ok(obj) = self.objects.get_mut(h)
                    && let Ok(t) = obj.as_thread_mut()
                {
                    t.exited = Some(code);
                    t.running = false;
                }
                let _ = self.sched_select_next();
                Ok(SyscallResult::ok(0))
            }
            Syscall::SetCurrentThread => {
                let h = Handle(
                    *args
                        .first()
                        .ok_or(Error::Unsupported("SetCurrentThread: handle fehlt"))?
                        as u32,
                );
                let t = self.objects.get_mut(h)?.as_thread_mut()?;
                if t.exited.is_some() {
                    return Err(Error::Unsupported("thread already exited"));
                }
                if let Some(old) = self.current_thread
                    && old != h
                    && let Ok(obj) = self.objects.get_mut(old)
                    && let Ok(old_t) = obj.as_thread_mut()
                {
                    old_t.running = false;
                }
                let t = self.objects.get_mut(h)?.as_thread_mut()?;
                t.running = true;
                t.suspended = false;
                self.current_thread = Some(h);
                Ok(SyscallResult::ok(0))
            }
            Syscall::GetCurrentThread => Ok(SyscallResult::ok(
                self.current_thread.map(|h| h.0 as u64).unwrap_or(0),
            )),
            Syscall::Yield => {
                let prev = self.current_thread;
                let next = self.sched_yield().unwrap_or(None);
                let v = match next {
                    Some(h) if Some(h) != prev => h.0 as u64,
                    _ => 0,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetBootInfo => {
                let field = *args.first().unwrap_or(&0);
                let v = match field {
                    0 => self.boot_info.entry,
                    1 => self.boot_info.image_base,
                    2 => self.boot_info.image_size,
                    3 => self.last_exit_code.unwrap_or(u32::MAX) as u64,
                    4 => self.boot_info.mount_table_gpa,
                    5 => self.boot_info.mount_count,
                    6 => self.boot_info.mount_entry_size,
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetMountCount => Ok(SyscallResult::ok(self.mounts.len() as u64)),
            Syscall::GetMountField => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let field = *args.get(1).unwrap_or(&u64::MAX);
                let Some(m) = self.mounts.get(idx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                let v = match field {
                    0 => ((m.read_only as u64) & 1) | (((m.requires_key as u64) & 1) << 1),
                    1 => m.kind.len() as u64,
                    2 => m.source.len() as u64,
                    3 => m.target.len() as u64,
                    4 => {
                        if m.requires_key {
                            1
                        } else {
                            0
                        }
                    } // blocked_reason: 0=none,1=key_required
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetMountHandle => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let Some(h) = self.mount_handles.get(idx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::GetObjectKind => {
                let raw = *args.first().unwrap_or(&0) as u32;
                let h = crate::object::Handle(raw);
                let obj = self.objects.get(h)?;
                let tag = match obj.kind() {
                    crate::object::ObjectKind::Thread => 1,
                    crate::object::ObjectKind::Event => 2,
                    crate::object::ObjectKind::Semaphore => 3,
                    crate::object::ObjectKind::AddressSpace => 4,
                    crate::object::ObjectKind::VfsMount => 5,
                    crate::object::ObjectKind::VfsFile => 6,
                };
                Ok(SyscallResult::ok(tag))
            }
            Syscall::OpenMount => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let Some(m) = self.mounts.get(idx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                if m.requires_key {
                    return Err(Error::KeyRequired("mount blocked: key required"));
                }
                let Some(h) = self.mount_handles.get(idx) else {
                    return Err(Error::Unsupported("mount handle missing"));
                };
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::GetKernelStat => {
                let field = *args.first().unwrap_or(&u64::MAX);
                let blocked_mounts = self.mounts.iter().filter(|m| m.requires_key).count() as u64;
                let readable_file_count =
                    self.mount_files.iter().map(|v| v.len() as u64).sum::<u64>();
                let v = match field {
                    0 => self.objects.len() as u64,
                    1 => self.mounts.len() as u64,
                    2 => KERNEL_ABI_VERSION,
                    3 => self.last_exit_code.unwrap_or(u32::MAX) as u64,
                    4 => blocked_mounts,
                    5 => readable_file_count,
                    6 => self.mounts.len() as u64, // mount objects registered
                    7 => self.mount_handles.len() as u64,
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetMountFileCount => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let Some(m) = self.mounts.get(idx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                if m.requires_key {
                    return Err(Error::KeyRequired("mount blocked: key required"));
                }
                let count = self.mount_files.get(idx).map(|v| v.len()).unwrap_or(0);
                Ok(SyscallResult::ok(count as u64))
            }
            Syscall::GetMountFileInfo => {
                let midx = *args.first().unwrap_or(&u64::MAX) as usize;
                let fidx = *args.get(1).unwrap_or(&u64::MAX) as usize;
                let field = *args.get(2).unwrap_or(&u64::MAX);
                let Some(m) = self.mounts.get(midx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                if m.requires_key {
                    return Err(Error::KeyRequired("mount blocked: key required"));
                }
                let Some(list) = self.mount_files.get(midx) else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: 0,
                    });
                };
                let Some(f) = list.get(fidx) else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: list.len() as u64,
                    });
                };
                let v = match field {
                    0 => f.size,
                    1 => f.name.len() as u64,
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetMountFileName => {
                let midx = *args.first().unwrap_or(&u64::MAX) as usize;
                let fidx = *args.get(1).unwrap_or(&u64::MAX) as usize;
                let offset = *args.get(2).unwrap_or(&0) as usize;
                let Some(m) = self.mounts.get(midx) else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                if m.requires_key {
                    return Err(Error::KeyRequired("mount blocked: key required"));
                }
                let Some(list) = self.mount_files.get(midx) else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: 0,
                    });
                };
                let Some(f) = list.get(fidx) else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: list.len() as u64,
                    });
                };
                let bytes = f.name.as_bytes();
                if offset >= bytes.len() {
                    return Ok(SyscallResult::ok(0));
                }
                let n = (bytes.len() - offset).min(4);
                let mut v = 0u64;
                for i in 0..n {
                    v |= (bytes[offset + i] as u64) << (8 * i);
                }
                v |= ((n as u64) & 0xff) << 32;
                Ok(SyscallResult::ok(v))
            }
            Syscall::OpenMountFile => {
                let midx = *args.first().unwrap_or(&u64::MAX) as usize;
                let fidx = *args.get(1).unwrap_or(&u64::MAX) as usize;
                let Some(m) = self.mounts.get(midx).cloned() else {
                    return Err(Error::Unsupported("mount index out of bounds"));
                };
                if m.requires_key {
                    return Err(Error::KeyRequired("mount blocked: key required"));
                }
                if !m.read_only {
                    return Err(Error::Unsupported("only read-only mounts supported"));
                }
                let Some(list) = self.mount_files.get(midx) else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: 0,
                    });
                };
                let Some(f) = list.get(fidx).cloned() else {
                    return Err(Error::OutOfBounds {
                        addr: fidx as u64,
                        len: list.len() as u64,
                    });
                };
                // Safety: allow only regular file paths that resolve under mount source for host-dir mounts.
                if m.kind == "host-dir" {
                    let root = std::path::PathBuf::from(&m.source);
                    let root_c = std::fs::canonicalize(&root)
                        .map_err(|_| Error::Io("mount source not accessible"))?;
                    let file_c = std::fs::canonicalize(&f.host_path)
                        .map_err(|_| Error::Io("file not accessible"))?;
                    if !file_c.starts_with(&root_c) {
                        return Err(Error::Unsupported("path escapes mount root"));
                    }
                    let meta = std::fs::metadata(&file_c)
                        .map_err(|_| Error::Io("file metadata unreadable"))?;
                    if !meta.is_file() {
                        return Err(Error::Unsupported("not a regular file"));
                    }
                } else if m.kind == "host-file" {
                    // only the declared source file itself
                    let src_c = std::fs::canonicalize(&m.source)
                        .map_err(|_| Error::Io("mount source not accessible"))?;
                    let file_c = std::fs::canonicalize(&f.host_path)
                        .map_err(|_| Error::Io("file not accessible"))?;
                    if file_c != src_c {
                        return Err(Error::Unsupported("file not in mount"));
                    }
                } else {
                    return Err(Error::Unsupported("mount kind has no readable host files"));
                }
                let h = self.objects.insert(KernelObject::VfsFile(VfsFileObject {
                    mount_index: midx as u32,
                    host_path: f.host_path,
                    guest_name: f.name,
                    size: f.size,
                    read_only: true,
                }));
                Ok(SyscallResult::ok(h.0 as u64))
            }
            Syscall::ReadFile => {
                let raw = *args.first().unwrap_or(&0) as u32;
                let offset = *args.get(1).unwrap_or(&0);
                let len = (*args.get(2).unwrap_or(&0)).min(4) as usize;
                let h = Handle(raw);
                let obj = self.objects.get(h)?;
                let file = obj.as_vfs_file()?;
                if len == 0 {
                    return Ok(SyscallResult::ok(0));
                }
                let mut buf = [0u8; 4];
                use std::io::{Read, Seek, SeekFrom};
                let mut f = std::fs::File::open(&file.host_path)
                    .map_err(|_| Error::Io("file open failed"))?;
                f.seek(SeekFrom::Start(offset))
                    .map_err(|_| Error::OutOfBounds {
                        addr: offset,
                        len: len as u64,
                    })?;
                let n = f
                    .read(&mut buf[..len])
                    .map_err(|_| Error::Io("file read failed"))?;
                let mut v = 0u64;
                for (i, b) in buf[..n].iter().enumerate() {
                    v |= (*b as u64) << (8 * i);
                }
                // return n in bits 32..39, data in low 32 bits
                v |= ((n as u64) & 0xff) << 32;
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetFileStat => {
                let raw = *args.first().unwrap_or(&0) as u32;
                let h = Handle(raw);
                let obj = self.objects.get(h)?;
                let file = obj.as_vfs_file()?;
                // low 32: size (saturated), bit 32: read_only
                let size32 = file.size.min(u32::MAX as u64);
                let ro = if file.read_only { 1u64 << 32 } else { 0 };
                Ok(SyscallResult::ok(size32 | ro))
            }
            Syscall::GetXamInfo => {
                let field = *args.first().unwrap_or(&0);
                let v = match field {
                    0 => KERNEL_ABI_VERSION, // runtime version
                    1 => {
                        if self.boot_info.title_id != 0 {
                            self.boot_info.title_id
                        } else {
                            0x4252_5548 // fallback stub 'BRUH'
                        }
                    }
                    2 => 0x0000_0001, // local user id stub
                    3 => 0,           // profile flags stub
                    4 => 0,           // online state: offline
                    5 => 1,           // input devices available (stub)
                    6 => self.boot_info.image_base,
                    7 => self.boot_info.image_size,
                    8 => self.boot_info.entry,
                    9 => self.boot_info.import_count,
                    _ => return Err(Error::Unsupported("unknown xam info field")),
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::MmReserve => {
                let base = *args.first().unwrap_or(&0);
                let size = *args.get(1).unwrap_or(&0);
                let protect = *args.get(2).unwrap_or(&0) as u32;
                self.memory.reserve_fixed(
                    GuestVirt(base),
                    size,
                    crate::memory::MemoryProtect(protect),
                    "guest",
                )?;
                Ok(SyscallResult::ok(0))
            }
            Syscall::MmQueryProtect => {
                let addr = *args.first().unwrap_or(&0);
                let p = self
                    .memory
                    .query(GuestVirt(addr))
                    .map(|r| r.protect.0 as u64)
                    .unwrap_or(u64::MAX);
                Ok(SyscallResult::ok(p))
            }
            Syscall::SchedNext => {
                let next = self.sched_select_next().map(|h| h.0 as u64).unwrap_or(0);
                Ok(SyscallResult::ok(next))
            }
            Syscall::SchedEnqueue => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                self.sched_enqueue(h)?;
                Ok(SyscallResult::ok(0))
            }
            Syscall::SuspendThread => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                let t = self.objects.get_mut(h)?.as_thread_mut()?;
                if t.exited.is_some() {
                    return Err(Error::InvalidHandle);
                }
                t.suspended = true;
                t.running = false;
                if self.current_thread == Some(h) {
                    self.current_thread = None;
                }
                self.ready_queue.retain(|x| *x != h);
                Ok(SyscallResult::ok(0))
            }
            Syscall::ResumeThread => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                let t = self.objects.get_mut(h)?.as_thread_mut()?;
                if t.exited.is_some() {
                    return Err(Error::InvalidHandle);
                }
                t.suspended = false;
                if self.current_thread != Some(h) && !self.ready_queue.contains(&h) {
                    self.ready_queue.push_back(h);
                }
                Ok(SyscallResult::ok(0))
            }
            Syscall::CallImportStub => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let Some(stub) = self.import_stubs.get(idx).cloned() else {
                    return Err(Error::OutOfBounds {
                        addr: idx as u64,
                        len: self.import_stubs.len() as u64,
                    });
                };
                let tid = self.current_thread.map(|h| h.0).unwrap_or(0);
                self.import_stub_calls.push((idx as u32, tid));
                if stub.status == "stub" {
                    Ok(SyscallResult::ok(0))
                } else {
                    Err(Error::Unsupported("unknown import stub"))
                }
            }
            Syscall::SleepTicks => {
                let ticks = *args.first().unwrap_or(&0) as u32;
                let h = self.current_thread.ok_or(Error::InvalidHandle)?;
                let t = self.objects.get_mut(h)?.as_thread_mut()?;
                if t.exited.is_some() {
                    return Err(Error::InvalidHandle);
                }
                t.wait_ticks_remaining = ticks;
                if ticks > 0 {
                    t.suspended = true;
                    t.running = false;
                    self.current_thread = None;
                    self.ready_queue.retain(|x| *x != h);
                }
                Ok(SyscallResult::ok(0))
            }
            Syscall::PumpTicks => {
                let n = (*args.first().unwrap_or(&1) as u32).max(1);
                let mut woken: u32 = 0;
                let handles: Vec<Handle> = self.objects.handles();
                for h in handles {
                    let should_enqueue = {
                        let Some(obj) = self.objects.get_mut(h).ok() else {
                            continue;
                        };
                        let Ok(th) = obj.as_thread_mut() else {
                            continue;
                        };
                        if th.wait_ticks_remaining == 0 || th.exited.is_some() {
                            false
                        } else {
                            th.wait_ticks_remaining = th.wait_ticks_remaining.saturating_sub(n);
                            if th.wait_ticks_remaining == 0 {
                                th.suspended = false;
                                true
                            } else {
                                false
                            }
                        }
                    };
                    if should_enqueue
                        && self.current_thread != Some(h)
                        && !self.ready_queue.contains(&h)
                    {
                        self.ready_queue.push_back(h);
                        woken += 1;
                    }
                }
                Ok(SyscallResult::ok(woken as u64))
            }
            Syscall::GetThreadWaitTicks => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                let t = self.objects.get(h)?.as_thread()?;
                Ok(SyscallResult::ok(t.wait_ticks_remaining as u64))
            }
            Syscall::WriteFile => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                let f = self.objects.get(h)?.as_vfs_file()?;
                if f.read_only {
                    return Err(Error::Unsupported("vfs read-only"));
                }
                Err(Error::Unsupported("vfs write not implemented"))
            }
            Syscall::GetImportStubCount => Ok(SyscallResult::ok(self.import_stubs.len() as u64)),
            Syscall::GetImportStubInfo => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let field = *args.get(1).unwrap_or(&0) as u32;
                let offset = *args.get(2).unwrap_or(&0) as usize;
                let Some(stub) = self.import_stubs.get(idx) else {
                    return Err(Error::OutOfBounds {
                        addr: idx as u64,
                        len: self.import_stubs.len() as u64,
                    });
                };
                let v = match field {
                    0 => {
                        if stub.status == "stub" {
                            1
                        } else {
                            0
                        }
                    }
                    1 => stub.stub_addr as u32 as u64,
                    2 => stub.name.len() as u64,
                    3 => {
                        let bytes = stub.name.as_bytes();
                        if offset >= bytes.len() {
                            0
                        } else {
                            let n = (bytes.len() - offset).min(4);
                            let mut out = (n as u64) << 32;
                            for i in 0..n {
                                out |= (bytes[offset + i] as u64) << (8 * i);
                            }
                            out
                        }
                    }
                    4 => stub.ordinal as u64,
                    5 => stub.name_hash as u64,
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetThreadWaitReason => {
                let h = Handle(*args.first().unwrap_or(&0) as u32);
                let t = self.objects.get(h)?.as_thread()?;
                let reason = if t.exited.is_some() {
                    3u64
                } else if t.wait_ticks_remaining > 0 {
                    2
                } else if t.suspended {
                    1
                } else {
                    0
                };
                Ok(SyscallResult::ok(reason))
            }
            Syscall::CallImportStubByHash => {
                let hash = *args.first().unwrap_or(&0) as u32;
                let (idx, status) = self
                    .import_stubs
                    .iter()
                    .enumerate()
                    .find(|(_, s)| s.name_hash == hash)
                    .map(|(i, s)| (i as u32, s.status.clone()))
                    .ok_or(Error::Unsupported("unknown import stub hash"))?;
                let tid = self.current_thread.map(|h| h.0).unwrap_or(0);
                self.import_stub_calls.push((idx, tid));
                if status == "stub" {
                    Ok(SyscallResult::ok(0))
                } else {
                    Err(Error::Unsupported("unknown import stub"))
                }
            }
            Syscall::GetTraceCount => Ok(SyscallResult::ok(self.syscall_trace.len() as u64)),
            Syscall::GetTraceEntry => {
                let idx = *args.first().unwrap_or(&u64::MAX) as usize;
                let field = *args.get(1).unwrap_or(&0) as u32;
                let Some(e) = self.syscall_trace.get(idx) else {
                    return Err(Error::OutOfBounds {
                        addr: idx as u64,
                        len: self.syscall_trace.len() as u64,
                    });
                };
                let v = match field {
                    0 => e.op as u64,
                    1 => e.status as u64,
                    2 => e.thread as u64,
                    3 => e.arg0,
                    4 => e.arg1,
                    5 => e.result,
                    _ => u64::MAX,
                };
                Ok(SyscallResult::ok(v))
            }
            Syscall::GetObjectInfo => {
                let raw = *args.first().unwrap_or(&0) as u32;
                let field = *args.get(1).unwrap_or(&0);
                let h = Handle(raw);
                let obj = self.objects.get(h)?;
                let kind_tag = match obj.kind() {
                    crate::object::ObjectKind::Thread => 1u64,
                    crate::object::ObjectKind::Event => 2,
                    crate::object::ObjectKind::Semaphore => 3,
                    crate::object::ObjectKind::AddressSpace => 4,
                    crate::object::ObjectKind::VfsMount => 5,
                    crate::object::ObjectKind::VfsFile => 6,
                };
                if field == 0 {
                    return Ok(SyscallResult::ok(kind_tag));
                }
                let v = match obj {
                    KernelObject::Thread(t) => match field {
                        1 => {
                            if t.exited.is_some() {
                                1
                            } else {
                                0
                            }
                        }
                        2 => t.exited.unwrap_or(u32::MAX) as u64,
                        3 => {
                            if t.suspended {
                                1
                            } else {
                                0
                            }
                        }
                        4 => {
                            if t.running {
                                1
                            } else {
                                0
                            }
                        }
                        _ => u64::MAX,
                    },
                    KernelObject::Event(e) => match field {
                        1 => {
                            if e.signaled {
                                1
                            } else {
                                0
                            }
                        }
                        2 => {
                            if e.auto_reset {
                                1
                            } else {
                                0
                            }
                        }
                        _ => u64::MAX,
                    },
                    KernelObject::Semaphore(s) => match field {
                        1 => s.count as u64,
                        2 => s.max as u64,
                        _ => u64::MAX,
                    },
                    KernelObject::AddressSpace(_) => u64::MAX,
                    KernelObject::VfsMount(m) => match field {
                        1 => {
                            if m.read_only {
                                1
                            } else {
                                0
                            }
                        }
                        2 => {
                            if m.requires_key {
                                1
                            } else {
                                0
                            }
                        }
                        3 => {
                            if m.requires_key {
                                1
                            } else {
                                0
                            }
                        }
                        4 => m.kind.len() as u64,
                        5 => m.source.len() as u64,
                        6 => m.target.len() as u64,
                        _ => u64::MAX,
                    },
                    KernelObject::VfsFile(f) => match field {
                        1 => f.size & 0xffff_ffff,
                        2 => f.size >> 32,
                        3 => f.guest_name.len() as u64,
                        4 => f.mount_index as u64,
                        5 => {
                            if f.read_only {
                                1
                            } else {
                                0
                            }
                        }
                        _ => u64::MAX,
                    },
                };
                Ok(SyscallResult::ok(v))
            }
        }
    }

    /// Convenience für Tests/Demo: erzeugt ein Address-Space-Objekt.
    pub fn create_address_space(&mut self, name: impl Into<String>) -> Handle {
        self.objects
            .insert(KernelObject::AddressSpace(AddressSpaceObject {
                name: name.into(),
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_syscall() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        let r = k.dispatch(Syscall::GetAbiVersion, &[]).unwrap();
        assert_eq!(r.value, KERNEL_ABI_VERSION);
    }

    #[test]
    fn mount_syscalls() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        k.mounts.push(MountInfo {
            kind: "host-file".into(),
            source: "a.bin".into(),
            target: "/homebrew/image".into(),
            read_only: true,
            requires_key: false,
        });
        k.mounts.push(MountInfo {
            kind: "xex-image".into(),
            source: "game.xex".into(),
            target: "/title/image.xex".into(),
            read_only: true,
            requires_key: true,
        });
        assert_eq!(k.dispatch(Syscall::GetMountCount, &[]).unwrap().value, 2);
        assert_eq!(
            k.dispatch(Syscall::GetMountField, &[0, 0]).unwrap().value,
            0b01
        ); // ro
        assert_eq!(
            k.dispatch(Syscall::GetMountField, &[1, 0]).unwrap().value,
            0b11
        ); // ro+requires_key
        assert_eq!(
            k.dispatch(Syscall::GetMountField, &[1, 1]).unwrap().value,
            "xex-image".len() as u64
        );
        assert_eq!(
            k.dispatch(Syscall::GetMountField, &[0, 4]).unwrap().value,
            0
        ); // none
        assert_eq!(
            k.dispatch(Syscall::GetMountField, &[1, 4]).unwrap().value,
            1
        ); // key_required
    }

    #[test]
    fn open_mount_blocks_key_required() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        let h0 = k
            .objects
            .insert(KernelObject::VfsMount(crate::object::VfsMountObject {
                kind: "host-dir".into(),
                source: ".".into(),
                target: "/host".into(),
                read_only: true,
                requires_key: false,
            }));
        let h1 = k
            .objects
            .insert(KernelObject::VfsMount(crate::object::VfsMountObject {
                kind: "xex-image".into(),
                source: "game.xex".into(),
                target: "/title/image.xex".into(),
                read_only: true,
                requires_key: true,
            }));
        k.mounts.push(MountInfo {
            kind: "host-dir".into(),
            source: ".".into(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        });
        k.mount_handles.push(h0);
        k.mounts.push(MountInfo {
            kind: "xex-image".into(),
            source: "game.xex".into(),
            target: "/title/image.xex".into(),
            read_only: true,
            requires_key: true,
        });
        k.mount_handles.push(h1);
        assert_eq!(
            k.dispatch(Syscall::OpenMount, &[0]).unwrap().value,
            h0.0 as u64
        );
        let err = k.dispatch(Syscall::OpenMount, &[1]).unwrap_err();
        assert!(matches!(err, Error::KeyRequired(_)));
    }

    #[test]
    fn mount_file_open_and_read_readonly() {
        let dir = std::env::temp_dir().join("bruh_vfs_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("hello.txt");
        std::fs::write(&file, b"HELLO").unwrap();
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        k.mounts.push(MountInfo {
            kind: "host-dir".into(),
            source: dir.to_string_lossy().to_string(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        });
        k.mount_files.push(vec![MountFileInfo {
            name: "hello.txt".into(),
            host_path: file.to_string_lossy().to_string(),
            size: 5,
        }]);
        k.mount_handles.push(Handle::INVALID); // not needed for file API

        assert_eq!(
            k.dispatch(Syscall::GetMountFileCount, &[0]).unwrap().value,
            1
        );
        assert_eq!(
            k.dispatch(Syscall::GetMountFileInfo, &[0, 0, 0])
                .unwrap()
                .value,
            5
        );
        let h = k.dispatch(Syscall::OpenMountFile, &[0, 0]).unwrap().value as u32;
        assert_eq!(
            k.dispatch(Syscall::GetObjectKind, &[h as u64])
                .unwrap()
                .value,
            6
        );
        let r = k
            .dispatch(Syscall::ReadFile, &[h as u64, 0, 4])
            .unwrap()
            .value;
        let n = ((r >> 32) & 0xff) as usize;
        let mut bytes = [0u8; 4];
        for i in 0..n {
            bytes[i] = ((r >> (8 * i)) & 0xff) as u8;
        }
        assert_eq!(&bytes[..n], b"HELL");
    }

    #[test]
    fn mount_file_apis_block_key_required() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        k.mounts.push(MountInfo {
            kind: "xex-image".into(),
            source: "game.xex".into(),
            target: "/title/image.xex".into(),
            read_only: true,
            requires_key: true,
        });
        k.mount_files.push(vec![MountFileInfo {
            name: "image.xex".into(),
            host_path: "game.xex".into(),
            size: 123,
        }]);
        k.mount_handles.push(Handle::INVALID);
        assert!(matches!(
            k.dispatch(Syscall::GetMountFileCount, &[0]).unwrap_err(),
            Error::KeyRequired(_)
        ));
        assert!(matches!(
            k.dispatch(Syscall::OpenMountFile, &[0, 0]).unwrap_err(),
            Error::KeyRequired(_)
        ));
    }

    #[test]
    fn object_info_and_kernel_stats() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        k.mounts.push(MountInfo {
            kind: "host-dir".into(),
            source: ".".into(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        });
        k.mount_files.push(vec![MountFileInfo {
            name: "a.txt".into(),
            host_path: "a.txt".into(),
            size: 5,
        }]);
        let h = k
            .objects
            .insert(KernelObject::VfsMount(crate::object::VfsMountObject {
                kind: "host-dir".into(),
                source: ".".into(),
                target: "/host".into(),
                read_only: true,
                requires_key: false,
            }));
        k.mount_handles.push(h);
        assert_eq!(k.dispatch(Syscall::GetKernelStat, &[4]).unwrap().value, 0); // blocked_mounts
        assert_eq!(k.dispatch(Syscall::GetKernelStat, &[5]).unwrap().value, 1); // readable_file_count
        assert_eq!(
            k.dispatch(Syscall::GetObjectInfo, &[h.0 as u64, 0])
                .unwrap()
                .value,
            5
        );
        assert_eq!(
            k.dispatch(Syscall::GetObjectInfo, &[h.0 as u64, 1])
                .unwrap()
                .value,
            1
        ); // read_only
        assert_eq!(
            k.dispatch(Syscall::GetObjectInfo, &[h.0 as u64, 2])
                .unwrap()
                .value,
            0
        ); // requires_key
    }

    #[test]
    fn mount_handle_and_object_kind() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        let h = k
            .objects
            .insert(KernelObject::VfsMount(crate::object::VfsMountObject {
                kind: "host-dir".into(),
                source: ".".into(),
                target: "/host".into(),
                read_only: true,
                requires_key: false,
            }));
        k.mounts.push(MountInfo {
            kind: "host-dir".into(),
            source: ".".into(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        });
        k.mount_handles.push(h);
        let got = k.dispatch(Syscall::GetMountHandle, &[0]).unwrap().value as u32;
        assert_eq!(got, h.0);
        assert_eq!(
            k.dispatch(Syscall::GetObjectKind, &[got as u64])
                .unwrap()
                .value,
            5
        );
    }

    #[test]
    fn bootinfo_mount_fields() {
        let mut k = KernelState::new(GuestVirt(0x1000), 0x1000).unwrap();
        k.boot_info = BootInfo {
            image_base: 0x7000,
            image_size: 0x123,
            entry: 0x7010,
            mount_table_gpa: 0x6100,
            mount_count: 2,
            mount_entry_size: 64,
            title_id: 0,
            import_count: 0,
        };
        assert_eq!(
            k.dispatch(Syscall::GetBootInfo, &[0]).unwrap().value,
            0x7010
        );
        assert_eq!(
            k.dispatch(Syscall::GetBootInfo, &[4]).unwrap().value,
            0x6100
        );
        assert_eq!(k.dispatch(Syscall::GetBootInfo, &[5]).unwrap().value, 2);
        assert_eq!(k.dispatch(Syscall::GetBootInfo, &[6]).unwrap().value, 64);
    }

    #[test]
    fn alloc_ueber_syscall() {
        let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1000).unwrap();
        let r = k.dispatch(Syscall::Alloc, &[0x20, 0x10]).unwrap();
        assert_eq!(r.value, 0x1000_0000);
        let r2 = k.dispatch(Syscall::Alloc, &[0x8, 0x10]).unwrap();
        assert_eq!(r2.value, 0x1000_0020);
    }

    #[test]
    fn thread_event_semaphore_lebenszyklus() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        let t = k
            .dispatch(Syscall::CreateThread, &[0x1111, 0x8000])
            .unwrap()
            .value as u32;
        let e = k.dispatch(Syscall::CreateEvent, &[0]).unwrap().value as u32;
        let s = k.dispatch(Syscall::CreateSemaphore, &[0, 2]).unwrap().value as u32;

        k.dispatch(Syscall::SetEvent, &[e as u64]).unwrap();
        assert!(
            k.objects
                .get(Handle(e))
                .unwrap()
                .as_event()
                .unwrap()
                .signaled
        );

        let prev = k
            .dispatch(Syscall::ReleaseSemaphore, &[s as u64, 1])
            .unwrap()
            .value;
        assert_eq!(prev, 0);
        assert_eq!(
            k.objects
                .get(Handle(s))
                .unwrap()
                .as_semaphore()
                .unwrap()
                .count,
            1
        );

        k.dispatch(Syscall::CloseHandle, &[t as u64]).unwrap();
        assert!(k.objects.get(Handle(t)).is_err());
    }

    #[test]
    fn close_invalid_handle_fehlt() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        assert_eq!(
            k.dispatch(Syscall::CloseHandle, &[0]).unwrap_err(),
            Error::InvalidHandle
        );
    }

    #[test]
    fn handle_wird_wiederverwendet() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        let e1 = k.dispatch(Syscall::CreateEvent, &[0]).unwrap().value as u32;
        k.dispatch(Syscall::CloseHandle, &[e1 as u64]).unwrap();
        let e2 = k.dispatch(Syscall::CreateEvent, &[0]).unwrap().value as u32;
        assert_eq!(e1, e2, "freier Slot sollte wiederverwendet werden");
        assert!(k.objects.get(Handle(e2)).unwrap().as_event().is_ok());
    }

    #[test]
    fn wait_event_poll_signalisiert_und_auto_reset() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        let e = k.dispatch(Syscall::CreateEvent, &[1]).unwrap().value as u32; // auto_reset=true
        // nicht signalisiert
        let r = k
            .dispatch(Syscall::WaitEventPoll, &[e as u64])
            .unwrap()
            .value;
        assert_eq!(r, 1);
        k.dispatch(Syscall::SetEvent, &[e as u64]).unwrap();
        let r2 = k
            .dispatch(Syscall::WaitEventPoll, &[e as u64])
            .unwrap()
            .value;
        assert_eq!(r2, 0); // acquired
        // auto-reset: wieder nicht signalisiert
        let r3 = k
            .dispatch(Syscall::WaitEventPoll, &[e as u64])
            .unwrap()
            .value;
        assert_eq!(r3, 1);
    }

    #[test]
    fn wait_semaphore_poll_und_release_overflow() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        let s = k.dispatch(Syscall::CreateSemaphore, &[1, 2]).unwrap().value as u32;
        assert_eq!(
            k.dispatch(Syscall::WaitSemaphorePoll, &[s as u64])
                .unwrap()
                .value,
            0
        );
        // jetzt leer
        assert_eq!(
            k.dispatch(Syscall::WaitSemaphorePoll, &[s as u64])
                .unwrap()
                .value,
            1
        );
        // release +1 -> count 1
        let prev = k
            .dispatch(Syscall::ReleaseSemaphore, &[s as u64, 1])
            .unwrap()
            .value;
        assert_eq!(prev, 0);
        // release +2 würde max überschreiten (count 1 + 2 > 2)
        assert!(matches!(
            k.dispatch(Syscall::ReleaseSemaphore, &[s as u64, 2])
                .unwrap_err(),
            Error::OutOfBounds { .. }
        ));
    }

    #[test]
    fn reset_event_und_exit_thread() {
        let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
        let e = k.dispatch(Syscall::CreateEvent, &[0]).unwrap().value as u32;
        k.dispatch(Syscall::SetEvent, &[e as u64]).unwrap();
        k.dispatch(Syscall::ResetEvent, &[e as u64]).unwrap();
        assert!(
            !k.objects
                .get(Handle(e))
                .unwrap()
                .as_event()
                .unwrap()
                .signaled
        );
        let r = k.dispatch(Syscall::ExitThread, &[0x2A]).unwrap();
        assert_eq!(r.value, 0);
        assert_eq!(k.last_exit_code, Some(0x2A));
    }
}

#[test]
fn current_thread_yield_und_exit_markiert_thread() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t = k
        .dispatch(Syscall::CreateThread, &[0x1111, 0x8000])
        .unwrap()
        .value as u32;
    assert_eq!(k.dispatch(Syscall::GetCurrentThread, &[]).unwrap().value, 0);
    k.dispatch(Syscall::SetCurrentThread, &[t as u64]).unwrap();
    assert_eq!(
        k.dispatch(Syscall::GetCurrentThread, &[]).unwrap().value,
        t as u64
    );
    assert_eq!(k.dispatch(Syscall::Yield, &[]).unwrap().value, 0);
    assert_eq!(
        k.dispatch(Syscall::GetObjectInfo, &[t as u64, 4])
            .unwrap()
            .value,
        1
    ); // running
    k.dispatch(Syscall::ExitThread, &[7]).unwrap();
    let th = k.objects.get(Handle(t)).unwrap().as_thread().unwrap();
    assert_eq!(th.exited, Some(7));
    assert!(!th.running);
    assert_eq!(
        k.dispatch(Syscall::GetObjectInfo, &[t as u64, 1])
            .unwrap()
            .value,
        1
    );
    assert_eq!(
        k.dispatch(Syscall::GetObjectInfo, &[t as u64, 2])
            .unwrap()
            .value,
        7
    );
}

#[test]
fn scheduler_ready_blocked_exit_queues() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t1 = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value as u32;
    let t2 = k
        .dispatch(Syscall::CreateThread, &[0x2000, 0x9000])
        .unwrap()
        .value as u32;
    let t3 = k
        .dispatch(Syscall::CreateThread, &[0x3000, 0xA000])
        .unwrap()
        .value as u32;
    let h1 = Handle(t1);
    let h2 = Handle(t2);
    let h3 = Handle(t3);

    k.sched_enqueue(h1).unwrap();
    k.sched_enqueue(h2).unwrap();
    k.sched_enqueue(h3).unwrap();
    assert_eq!(k.sched_select_next(), Some(h1));
    assert_eq!(k.current_thread, Some(h1));

    // yield: h1 goes to back, h2 runs
    let next = k.sched_yield().unwrap();
    assert_eq!(next, Some(h2));
    assert_eq!(k.ready_queue, VecDeque::from(vec![h3, h1]));

    // block current (h2), next is h3
    let next = k.sched_block_current().unwrap();
    assert_eq!(next, Some(h3));
    let t2o = k.objects.get(h2).unwrap().as_thread().unwrap();
    assert!(t2o.suspended);
    assert!(!t2o.running);

    // unblock h2 -> queued
    k.sched_unblock(h2).unwrap();
    assert_eq!(k.ready_queue.back().copied(), Some(h2));

    // exit current (h3) manually via scheduler state
    k.sched_yield().unwrap(); // h3 -> back, h1 selected
    assert_eq!(k.current_thread, Some(h1));
    if let Some(cur) = k.current_thread.take() {
        if let Ok(obj) = k.objects.get_mut(cur)
            && let Ok(t) = obj.as_thread_mut()
        {
            t.exited = Some(0);
            t.running = false;
        }
    }
    let next = k.sched_select_next();
    assert_eq!(next, Some(h2)); // h2 was unblocked and queued before h3
}

#[test]
fn get_file_stat_returns_size_and_readonly() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let h = k.objects.insert(KernelObject::VfsFile(VfsFileObject {
        mount_index: 0,
        host_path: "C:/tmp/none".into(),
        guest_name: "hello.txt".into(),
        size: 42,
        read_only: true,
    }));
    let v = k
        .dispatch(Syscall::GetFileStat, &[h.0 as u64])
        .unwrap()
        .value;
    assert_eq!(v & 0xffff_ffff, 42);
    assert_eq!(v >> 32, 1);
}

#[test]
fn xam_info_stub_returns_deterministic_values() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    assert_eq!(
        k.dispatch(Syscall::GetXamInfo, &[0]).unwrap().value,
        KERNEL_ABI_VERSION
    );
    assert_eq!(
        k.dispatch(Syscall::GetXamInfo, &[1]).unwrap().value,
        0x4252_5548
    );
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[2]).unwrap().value, 1);
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[4]).unwrap().value, 0);
    let err = k.dispatch(Syscall::GetXamInfo, &[99]).unwrap_err();
    assert_eq!(err, Error::Unsupported("unknown xam info field"));
}

#[test]
fn xam_info_reads_boot_loader_metadata() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    k.boot_info.image_base = 0x7000;
    k.boot_info.image_size = 0x220;
    k.boot_info.entry = 0x7200;
    k.boot_info.title_id = 0x1234_5678;
    k.boot_info.import_count = 3;
    assert_eq!(
        k.dispatch(Syscall::GetXamInfo, &[1]).unwrap().value,
        0x1234_5678
    );
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[6]).unwrap().value, 0x7000);
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[7]).unwrap().value, 0x220);
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[8]).unwrap().value, 0x7200);
    assert_eq!(k.dispatch(Syscall::GetXamInfo, &[9]).unwrap().value, 3);
}

#[test]
fn mount_file_name_readable_by_index() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    k.mounts.push(MountInfo {
        kind: "host-dir".into(),
        source: ".".into(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    });
    k.mount_handles.push(Handle(99)); // dummy
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: "C:/tmp/hello.txt".into(),
        size: 5,
    }]);

    let count = k.dispatch(Syscall::GetMountFileCount, &[0]).unwrap().value;
    assert_eq!(count, 1);
    let size = k
        .dispatch(Syscall::GetMountFileInfo, &[0, 0, 0])
        .unwrap()
        .value;
    assert_eq!(size, 5);
    let nlen = k
        .dispatch(Syscall::GetMountFileInfo, &[0, 0, 1])
        .unwrap()
        .value;
    assert_eq!(nlen, 9);

    let c0 = k
        .dispatch(Syscall::GetMountFileName, &[0, 0, 0])
        .unwrap()
        .value;
    let n0 = (c0 >> 32) as usize;
    let mut name = Vec::new();
    for i in 0..n0 {
        name.push(((c0 >> (8 * i)) & 0xff) as u8);
    }
    let c1 = k
        .dispatch(Syscall::GetMountFileName, &[0, 0, 4])
        .unwrap()
        .value;
    let n1 = (c1 >> 32) as usize;
    for i in 0..n1 {
        name.push(((c1 >> (8 * i)) & 0xff) as u8);
    }
    let c2 = k
        .dispatch(Syscall::GetMountFileName, &[0, 0, 8])
        .unwrap()
        .value;
    let n2 = (c2 >> 32) as usize;
    for i in 0..n2 {
        name.push(((c2 >> (8 * i)) & 0xff) as u8);
    }
    assert_eq!(String::from_utf8(name).unwrap(), "hello.txt");
}

#[test]
fn suspend_resume_thread_metadata() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t1 = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value as u32;
    let t2 = k
        .dispatch(Syscall::CreateThread, &[0x2000, 0x9000])
        .unwrap()
        .value as u32;
    let h1 = Handle(t1);
    let h2 = Handle(t2);
    k.dispatch(Syscall::SetCurrentThread, &[t1 as u64]).unwrap();
    k.dispatch(Syscall::SchedEnqueue, &[t2 as u64]).unwrap();

    // suspend current -> current cleared, no ready left
    k.dispatch(Syscall::SuspendThread, &[t1 as u64]).unwrap();
    assert_eq!(k.current_thread, None);
    let th1 = k.objects.get(h1).unwrap().as_thread().unwrap();
    assert!(th1.suspended);
    assert!(!th1.running);

    // next is t2
    let n = k.dispatch(Syscall::SchedNext, &[]).unwrap().value as u32;
    assert_eq!(n, t2);
    assert_eq!(k.current_thread, Some(h2));

    // resume t1 -> queued
    k.dispatch(Syscall::ResumeThread, &[t1 as u64]).unwrap();
    let th1 = k.objects.get(h1).unwrap().as_thread().unwrap();
    assert!(!th1.suspended);
    assert!(k.ready_queue.contains(&h1));
}

#[test]
fn call_import_stub_logs_and_dispatches() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value;
    k.dispatch(Syscall::SetCurrentThread, &[t]).unwrap();
    k.import_stubs.push(ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 0,
        name_hash: fnv1a32(b"xboxkrnl.exe"),
    });
    k.import_stubs.push(ImportStubEntry {
        name: "custom.dll".into(),
        status: "unknown".into(),
        stub_addr: 0xFFFF_0010,
        ordinal: 1,
        name_hash: fnv1a32(b"custom.dll"),
    });

    let ok = k.dispatch(Syscall::CallImportStub, &[0]).unwrap().value;
    assert_eq!(ok, 0);
    let err = k.dispatch(Syscall::CallImportStub, &[1]).unwrap_err();
    assert_eq!(err, Error::Unsupported("unknown import stub"));
    assert_eq!(k.import_stub_calls.len(), 2);
    assert_eq!(k.import_stub_calls[0], (0, t as u32));
    assert_eq!(k.import_stub_calls[1], (1, t as u32));
}

#[test]
fn sleep_and_pump_ticks_metadata() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t1 = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value as u32;
    let t2 = k
        .dispatch(Syscall::CreateThread, &[0x2000, 0x9000])
        .unwrap()
        .value as u32;
    let h1 = Handle(t1);
    let h2 = Handle(t2);
    k.dispatch(Syscall::SetCurrentThread, &[t1 as u64]).unwrap();
    k.dispatch(Syscall::SchedEnqueue, &[t2 as u64]).unwrap();

    // t1 sleeps for 2 ticks -> descheduled
    k.dispatch(Syscall::SleepTicks, &[2]).unwrap();
    assert_eq!(k.current_thread, None);
    let th1 = k.objects.get(h1).unwrap().as_thread().unwrap();
    assert!(th1.suspended);
    assert_eq!(th1.wait_ticks_remaining, 2);

    // tick once -> still waiting
    let w = k.dispatch(Syscall::PumpTicks, &[1]).unwrap().value;
    assert_eq!(w, 0);
    let th1 = k.objects.get(h1).unwrap().as_thread().unwrap();
    assert_eq!(th1.wait_ticks_remaining, 1);
    assert!(th1.suspended);

    // tick again -> woken and enqueued
    let w = k.dispatch(Syscall::PumpTicks, &[1]).unwrap().value;
    assert_eq!(w, 1);
    let th1 = k.objects.get(h1).unwrap().as_thread().unwrap();
    assert_eq!(th1.wait_ticks_remaining, 0);
    assert!(!th1.suspended);
    assert!(k.ready_queue.contains(&h1));

    // t2 still schedulable
    let n = k.dispatch(Syscall::SchedNext, &[]).unwrap().value as u32;
    assert_eq!(n, t2);
    let _ = h2;
}

#[test]
fn read_only_vfs_blocks_write_and_invalid_path() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let tmp_dir = std::env::temp_dir().join("bruh_vfs_ro_test");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let host = tmp_dir.join("a.txt");
    std::fs::write(&host, b"abc").unwrap();
    k.mounts.push(MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    });
    let mh = k.objects.insert(crate::object::KernelObject::VfsMount(
        crate::object::VfsMountObject {
            kind: "host-dir".into(),
            source: tmp_dir.to_string_lossy().into_owned(),
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        },
    ));
    k.mount_handles.push(mh);
    k.mount_files.push(vec![MountFileInfo {
        name: "a.txt".into(),
        host_path: host.to_string_lossy().into_owned(),
        size: 3,
    }]);

    // invalid path/index -> deterministic error
    let err = k.dispatch(Syscall::OpenMountFile, &[0, 99]).unwrap_err();
    assert_eq!(err, Error::OutOfBounds { addr: 99, len: 1 });

    // write attempt on read-only file -> deterministic block
    let fh = k.dispatch(Syscall::OpenMountFile, &[0, 0]).unwrap().value;
    let err = k
        .dispatch(Syscall::WriteFile, &[fh, 0, b'X' as u64])
        .unwrap_err();
    assert_eq!(err, Error::Unsupported("vfs read-only"));
}

#[test]
fn import_stub_table_query_metadata() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    k.import_stubs.push(ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 0,
        name_hash: fnv1a32(b"xboxkrnl.exe"),
    });
    k.import_stubs.push(ImportStubEntry {
        name: "custom.dll".into(),
        status: "unknown".into(),
        stub_addr: 0xFFFF_0010,
        ordinal: 1,
        name_hash: fnv1a32(b"custom.dll"),
    });

    let count = k.dispatch(Syscall::GetImportStubCount, &[]).unwrap().value;
    assert_eq!(count, 2);
    let status0 = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 0, 0])
        .unwrap()
        .value;
    let status1 = k
        .dispatch(Syscall::GetImportStubInfo, &[1, 0, 0])
        .unwrap()
        .value;
    assert_eq!(status0, 1);
    assert_eq!(status1, 0);
    let addr0 = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 1, 0])
        .unwrap()
        .value;
    assert_eq!(addr0, 0xFFFF_0000);
    let name_len = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 2, 0])
        .unwrap()
        .value;
    assert_eq!(name_len as usize, "xboxkrnl.exe".len());
    let packed = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 3, 0])
        .unwrap()
        .value;
    let n = (packed >> 32) as usize;
    let mut bytes = Vec::new();
    for i in 0..n {
        bytes.push(((packed >> (8 * i)) & 0xff) as u8);
    }
    assert_eq!(&bytes, b"xbox");
}

#[test]
fn thread_wait_reason_codes() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t1 = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value as u32;
    let h1 = Handle(t1);
    k.dispatch(Syscall::SetCurrentThread, &[t1 as u64]).unwrap();

    let r = k
        .dispatch(Syscall::GetThreadWaitReason, &[t1 as u64])
        .unwrap()
        .value;
    assert_eq!(r, 0); // none

    k.dispatch(Syscall::SleepTicks, &[2]).unwrap();
    let r = k
        .dispatch(Syscall::GetThreadWaitReason, &[t1 as u64])
        .unwrap()
        .value;
    assert_eq!(r, 2); // sleep_ticks

    // manual suspend on other thread
    let t2 = k
        .dispatch(Syscall::CreateThread, &[0x2000, 0x9000])
        .unwrap()
        .value as u32;
    k.dispatch(Syscall::SuspendThread, &[t2 as u64]).unwrap();
    let r2 = k
        .dispatch(Syscall::GetThreadWaitReason, &[t2 as u64])
        .unwrap()
        .value;
    assert_eq!(r2, 1); // suspended

    // exit
    k.dispatch(Syscall::SchedNext, &[]).unwrap(); // pick none? t2 suspended, t1 waiting
    // make t1 runnable again
    k.dispatch(Syscall::PumpTicks, &[2]).unwrap();
    let next = k.dispatch(Syscall::SchedNext, &[]).unwrap().value as u32;
    assert_eq!(next, t1);
    k.dispatch(Syscall::ExitThread, &[7]).unwrap();
    let r = k
        .dispatch(Syscall::GetThreadWaitReason, &[t1 as u64])
        .unwrap()
        .value;
    assert_eq!(r, 3); // exited
    let _ = h1;
}

#[test]
fn call_import_stub_by_hash_and_info_fields() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t = k
        .dispatch(Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value;
    k.dispatch(Syscall::SetCurrentThread, &[t]).unwrap();
    let h = fnv1a32(b"xboxkrnl.exe");
    k.import_stubs.push(ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 7,
        name_hash: h,
    });
    let ok = k
        .dispatch(Syscall::CallImportStubByHash, &[h as u64])
        .unwrap()
        .value;
    assert_eq!(ok, 0);
    assert_eq!(k.import_stub_calls.len(), 1);
    let ord = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 4, 0])
        .unwrap()
        .value;
    let hash = k
        .dispatch(Syscall::GetImportStubInfo, &[0, 5, 0])
        .unwrap()
        .value;
    assert_eq!(ord, 7);
    assert_eq!(hash as u32, h);
}

#[test]
fn trace_ringbuffer_query_syscalls() {
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    // simulate device-pushed trace entries
    k.syscall_trace.push_back(KernelTraceEntry {
        op: 0,
        status: 0,
        thread: 1,
        arg0: 11,
        arg1: 22,
        result: 33,
    });
    k.syscall_trace.push_back(KernelTraceEntry {
        op: 36,
        status: 5,
        thread: 1,
        arg0: 44,
        arg1: 55,
        result: 66,
    });
    let count = k.dispatch(Syscall::GetTraceCount, &[]).unwrap().value;
    assert_eq!(count, 2);
    let op = k.dispatch(Syscall::GetTraceEntry, &[1, 0]).unwrap().value;
    let st = k.dispatch(Syscall::GetTraceEntry, &[1, 1]).unwrap().value;
    let th = k.dispatch(Syscall::GetTraceEntry, &[1, 2]).unwrap().value;
    let a0 = k.dispatch(Syscall::GetTraceEntry, &[1, 3]).unwrap().value;
    let a1 = k.dispatch(Syscall::GetTraceEntry, &[1, 4]).unwrap().value;
    let rs = k.dispatch(Syscall::GetTraceEntry, &[1, 5]).unwrap().value;
    assert_eq!(op, 36);
    assert_eq!(st, 5);
    assert_eq!(th, 1);
    assert_eq!(a0, 44);
    assert_eq!(a1, 55);
    assert_eq!(rs, 66);
}
