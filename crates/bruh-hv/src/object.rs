use bruh_core::{Error, GuestVirt, Result};

/// Opaques Handle (Kernel-Objektreferenz). 0 ist reserviert/ungültig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle(pub u32);

impl Handle {
    pub const INVALID: Handle = Handle(0);

    pub fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub fn index(self) -> Result<usize> {
        if !self.is_valid() {
            return Err(Error::InvalidHandle);
        }
        Ok((self.0 - 1) as usize)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Thread,
    Event,
    Semaphore,
    AddressSpace,
    VfsMount,
    VfsFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadObject {
    pub name: String,
    pub entry: GuestVirt,
    pub stack: GuestVirt,
    pub suspended: bool,
    pub exited: Option<u32>,
    /// POC: kooperatives Scheduling-Signal (kein echter CPU-Kontextwechsel).
    pub running: bool,
    /// POC: manuelle Tick-Wartezeit (kein echtes Timing/Preemption).
    pub wait_ticks_remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventObject {
    pub name: String,
    pub signaled: bool,
    /// POC: Auto-Reset statt Manual-Reset.
    pub auto_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemaphoreObject {
    pub name: String,
    pub count: u32,
    pub max: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressSpaceObject {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsMountObject {
    pub kind: String,
    pub source: String,
    pub target: String,
    pub read_only: bool,
    pub requires_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsFileObject {
    pub mount_index: u32,
    pub host_path: String,
    pub guest_name: String,
    pub size: u64,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelObject {
    Thread(ThreadObject),
    Event(EventObject),
    Semaphore(SemaphoreObject),
    AddressSpace(AddressSpaceObject),
    VfsMount(VfsMountObject),
    VfsFile(VfsFileObject),
}

impl KernelObject {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::Thread(_) => ObjectKind::Thread,
            Self::Event(_) => ObjectKind::Event,
            Self::Semaphore(_) => ObjectKind::Semaphore,
            Self::AddressSpace(_) => ObjectKind::AddressSpace,
            Self::VfsMount(_) => ObjectKind::VfsMount,
            Self::VfsFile(_) => ObjectKind::VfsFile,
        }
    }

    pub fn as_thread(&self) -> Result<&ThreadObject> {
        match self {
            Self::Thread(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_thread_mut(&mut self) -> Result<&mut ThreadObject> {
        match self {
            Self::Thread(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_event(&self) -> Result<&EventObject> {
        match self {
            Self::Event(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_event_mut(&mut self) -> Result<&mut EventObject> {
        match self {
            Self::Event(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_semaphore(&self) -> Result<&SemaphoreObject> {
        match self {
            Self::Semaphore(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_semaphore_mut(&mut self) -> Result<&mut SemaphoreObject> {
        match self {
            Self::Semaphore(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_vfs_mount(&self) -> Result<&VfsMountObject> {
        match self {
            Self::VfsMount(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }

    pub fn as_vfs_file(&self) -> Result<&VfsFileObject> {
        match self {
            Self::VfsFile(v) => Ok(v),
            _ => Err(Error::WrongObjectType),
        }
    }
}

#[derive(Debug, Default)]
pub struct ObjectTable {
    slots: Vec<Option<KernelObject>>,
}

impl ObjectTable {
    pub fn new() -> Self {
        Self { slots: Vec::new() }
    }

    pub fn insert(&mut self, obj: KernelObject) -> Handle {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(obj);
                return Handle((i as u32) + 1);
            }
        }
        self.slots.push(Some(obj));
        Handle(self.slots.len() as u32)
    }

    pub fn get(&self, handle: Handle) -> Result<&KernelObject> {
        let idx = handle.index()?;
        self.slots
            .get(idx)
            .and_then(|s| s.as_ref())
            .ok_or(Error::InvalidHandle)
    }

    pub fn get_mut(&mut self, handle: Handle) -> Result<&mut KernelObject> {
        let idx = handle.index()?;
        self.slots
            .get_mut(idx)
            .and_then(|s| s.as_mut())
            .ok_or(Error::InvalidHandle)
    }

    pub fn close(&mut self, handle: Handle) -> Result<()> {
        let idx = handle.index()?;
        let slot = self.slots.get_mut(idx).ok_or(Error::InvalidHandle)?;
        if slot.is_none() {
            return Err(Error::InvalidHandle);
        }
        *slot = None;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn handles(&self) -> Vec<Handle> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                if s.is_some() {
                    Some(Handle((i + 1) as u32))
                } else {
                    None
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_null_ist_ungueltig() {
        assert!(!Handle::INVALID.is_valid());
        assert_eq!(Handle::INVALID.index().unwrap_err(), Error::InvalidHandle);
    }

    #[test]
    fn insert_get_close() {
        let mut t = ObjectTable::new();
        let h = t.insert(KernelObject::Event(EventObject {
            name: "e".into(),
            signaled: false,
            auto_reset: false,
        }));
        assert!(h.is_valid());
        assert_eq!(t.get(h).unwrap().kind(), ObjectKind::Event);
        t.close(h).unwrap();
        assert_eq!(t.get(h).unwrap_err(), Error::InvalidHandle);
    }

    #[test]
    fn reuse_slot() {
        let mut t = ObjectTable::new();
        let h1 = t.insert(KernelObject::Event(EventObject {
            name: "a".into(),
            signaled: false,
            auto_reset: false,
        }));
        t.close(h1).unwrap();
        let h2 = t.insert(KernelObject::Event(EventObject {
            name: "b".into(),
            signaled: false,
            auto_reset: false,
        }));
        assert_eq!(h1, h2); // einfacher Slot-Reuse (POC)
    }

    #[test]
    fn typprüfung() {
        let mut t = ObjectTable::new();
        let h = t.insert(KernelObject::Event(EventObject {
            name: "e".into(),
            signaled: false,
            auto_reset: false,
        }));
        assert_eq!(
            t.get(h).unwrap().as_thread().unwrap_err(),
            Error::WrongObjectType
        );
    }
}
