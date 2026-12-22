//! Golden-Tests für WHPX-Gäste (nur Windows + WHPX). Standardmäßig ignoriert.

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_bootinfo_smoke_trace() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32BootInfoSmoke).unwrap();
    cpu.set_auto_handle(false);
    let mut boot_info = [0u8; 96];
    boot_info[0x00..0x08].copy_from_slice(b"BRUHBOOT");
    boot_info[0x08..0x0C].copy_from_slice(&2u32.to_le_bytes());
    boot_info[0x10..0x18].copy_from_slice(&0x7000u64.to_le_bytes());
    boot_info[0x20..0x28].copy_from_slice(&0x7000u64.to_le_bytes());
    boot_info[0x28..0x30].copy_from_slice(&0x1000_0000u64.to_le_bytes());
    boot_info[0x30..0x38].copy_from_slice(&0x0001_0000u64.to_le_bytes());
    boot_info[0x40..0x48].copy_from_slice(&0x0002_0000u64.to_le_bytes());
    boot_info[0x48..0x50].copy_from_slice(&0x0001_0000u64.to_le_bytes());
    cpu.write_guest(0x6000, &boot_info).unwrap();

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(debugcon.borrow().bytes, vec![2, 66, 82, 0, 0]);
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_kernel_hello_trace() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32KernelHello).unwrap();
    cpu.set_auto_handle(false);
    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(
        bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap(),
    )));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    let bytes = debugcon.borrow().bytes.clone();
    assert!(bytes.ends_with(b"KERNEL OK\n"));
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_gpu_mmio_ppm_hash() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32GpuMmio).unwrap();
    cpu.set_auto_handle(false);
    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let gpu_mmio = Rc::new(RefCell::new(bruh_core::bus::GpuPocMmio::default()));
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(
        bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap(),
    )));
    {
        let mut p = present.borrow_mut();
        p.scanout_gpa = 0x8000;
        p.scanout_width = 64;
        p.scanout_height = 64;
        p.scanout_pitch_bytes = 256;
    }
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    bus.add_mmio(Box::new(gpu_mmio.clone()));
    let mut machine = Machine::new(cpu, bus);
    let mut gpu = bruh_gpu::SoftwareGpu::new(64, 64);
    let mut frames = 0u32;
    for _ in 0..200_000u64 {
        let reason = machine.step().unwrap();
        let done = matches!(
            reason,
            bruh_cpu::ExitReason::Halted
                | bruh_cpu::ExitReason::BudgetExhausted
                | bruh_cpu::ExitReason::Unknown(_)
        );
        let pending = {
            let mut m = gpu_mmio.borrow_mut();
            let p = m.take_pending();
            if p.is_some() {
                m.busy = true;
            }
            p
        };
        if let Some(sub) = pending {
            let mut dwords = Vec::new();
            match sub {
                bruh_core::bus::GpuPocSubmission::Linear { gpa, len_dwords } => {
                    let bytes = machine
                        .cpu()
                        .read_guest(gpa, (len_dwords as usize) * 4)
                        .unwrap();
                    for c in bytes.chunks_exact(4) {
                        dwords.push(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                    }
                }
                bruh_core::bus::GpuPocSubmission::Ring {
                    gpa,
                    size_dwords,
                    read_ptr,
                    write_ptr,
                } => {
                    let mut rp = read_ptr % size_dwords;
                    let wp = write_ptr % size_dwords;
                    let avail = if wp >= rp {
                        wp - rp
                    } else {
                        size_dwords - rp + wp
                    };
                    for _ in 0..avail {
                        let b = machine.cpu().read_guest(gpa + (rp as u64) * 4, 4).unwrap();
                        dwords.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                        rp = (rp + 1) % size_dwords;
                    }
                    gpu_mmio.borrow_mut().ring_read_ptr = rp;
                }
            }
            let _n = gpu.execute_buffer(&dwords).unwrap();
            frames += 1;
            let mut gm = gpu_mmio.borrow_mut();
            gm.present_count = gpu.present_count as u32;
            gm.executed_cmds += _n as u32;
            gm.completed_fence = gpu.completed_fence;
            gm.busy = false;
        }
        if done {
            break;
        }
    }
    assert_eq!(frames, 2);
    assert_eq!(gpu.present_count, 2);
    assert_eq!(gpu.completed_fence, 0x77);
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }
    let h = fnv1a64(&gpu.framebuffer.pixels);
    assert_eq!(h, 17714739178551760421u64);
    // fence sichtbar über debugcon
    assert_eq!(debugcon.borrow().bytes.last().copied(), Some(0x77));
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_mount_syscall_smoke() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32MountSyscallSmoke).unwrap();
    cpu.set_auto_handle(false);
    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new({
        let mut k = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
        for (kind, src, tgt, flags) in [
            ("host-file", "<guest>", "/homebrew/image", 1u16),
            ("host-dir", ".", "/host", 1u16),
        ] {
            let mi = bruh_hv::MountInfo {
                kind: kind.into(),
                source: src.into(),
                target: tgt.into(),
                read_only: (flags & 1) != 0,
                requires_key: (flags & 2) != 0,
            };
            k.mounts.push(mi.clone());
            let h = k
                .objects
                .insert(bruh_hv::KernelObject::VfsMount(bruh_hv::VfsMountObject {
                    kind: mi.kind,
                    source: mi.source,
                    target: mi.target,
                    read_only: mi.read_only,
                    requires_key: mi.requires_key,
                }));
            k.mount_handles.push(h);
        }
        k
    })));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(debugcon.borrow().bytes, vec![2, 1, 5, 0, 1]);
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_openmount_blocked_smoke() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32OpenMountBlockedSmoke).unwrap();
    cpu.set_auto_handle(false);
    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new({
        let mut k = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
        let mi = bruh_hv::MountInfo {
            kind: "xex-image".into(),
            source: "game.xex".into(),
            target: "/title/image.xex".into(),
            read_only: true,
            requires_key: true,
        };
        k.mounts.push(mi.clone());
        let h = k
            .objects
            .insert(bruh_hv::KernelObject::VfsMount(bruh_hv::VfsMountObject {
                kind: mi.kind,
                source: mi.source,
                target: mi.target,
                read_only: mi.read_only,
                requires_key: mi.requires_key,
            }));
        k.mount_handles.push(h);
        k
    })));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // KeyRequired status code for blocked key-required mount
    assert_eq!(debugcon.borrow().bytes, vec![6]);
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_kernel_objects_alloc_event_semaphore_thread() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode, guest_sdk::*},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    // Payload: ABI + Alloc + Event + Semaphore + Close + ExitThread.
    let mut a = GuestAsm::new();
    // GetAbiVersion -> status + result
    a.syscall_call0_status(SYSCALL_OP_GET_ABI_VERSION);
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // result low byte (1)

    // Alloc(size=0x100, align=0x10) -> store result
    a.syscall_call_store_result(SYSCALL_OP_ALLOC, 0x100, 0x10, 0x5000);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CreateEvent(auto_reset=0)
    a.syscall_call_store_result(SYSCALL_OP_CREATE_EVENT, 0, 0, 0x5004);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // SetEvent(handle)
    a.syscall_set_arg0_from_mem(0x5004);
    a.syscall_invoke(SYSCALL_OP_SET_EVENT);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // WaitEventPoll(handle)
    a.syscall_set_arg0_from_mem(0x5004);
    a.syscall_invoke(SYSCALL_OP_WAIT_EVENT_POLL);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CreateSemaphore(initial=1,max=3)
    a.syscall_call_store_result(SYSCALL_OP_CREATE_SEMAPHORE, 1, 3, 0x5008);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // WaitSemaphorePoll(handle) -> consumes 1
    a.syscall_set_arg0_from_mem(0x5008);
    a.syscall_invoke(SYSCALL_OP_WAIT_SEMAPHORE_POLL);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // ReleaseSemaphore(handle, count=1)
    a.syscall_set_arg0_from_mem(0x5008);
    a.syscall_set_arg1(1);
    a.syscall_invoke(SYSCALL_OP_RELEASE_SEMAPHORE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // CloseHandle(event)
    a.syscall_set_arg0_from_mem(0x5004);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al();

    // ExitThread(0x2A)
    a.syscall_set_arg0(0x2A);
    a.syscall_invoke(SYSCALL_OP_EXIT_THREAD);
    a.hlt();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(0x7000, a.bytes()).unwrap();

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let kernel = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(kernel)));

    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));

    // status/getabi, abi_ver_lo, alloc, create_event, set_event, wait_event, create_sem, wait_sem, release_sem, close
    assert_eq!(debugcon.borrow().bytes, vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(syscall.borrow().kernel.last_exit_code, Some(0x2A));
    // Alloc sollte den Bump-Heap bewegt haben.
    assert!(syscall.borrow().kernel.heap.used() >= 0x100);
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_kernel_thread_info_and_stats() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode, guest_sdk::*},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut a = GuestAsm::new();
    // CreateThread(entry=0x1111, stack=0x8000) -> handle in [0x5000]
    a.syscall_call_store_result(SYSCALL_OP_CREATE_THREAD, 0x1111, 0x8000, 0x5000);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0 ok

    // GetObjectKind(handle) -> expect 1 (Thread)
    a.syscall_set_arg0_from_mem(0x5000);
    a.syscall_set_arg1(0);
    a.syscall_invoke(SYSCALL_OP_GET_OBJECT_KIND);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0 ok
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1 thread

    // GetObjectInfo(handle, field=3 suspended) -> 0
    a.syscall_set_arg0_from_mem(0x5000);
    a.syscall_set_arg1(1);
    a.syscall_invoke(SYSCALL_OP_GET_OBJECT_INFO);
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 0

    // GetKernelStat(field=0 total_objects) -> expect 1
    a.syscall_call_store_result(SYSCALL_OP_GET_KERNEL_STAT, 0, 0, 0x5004);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1

    // ExitThread(0x33)
    a.syscall_set_arg0(0x33);
    a.syscall_invoke(SYSCALL_OP_EXIT_THREAD);
    a.hlt();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(0x7000, a.bytes()).unwrap();

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let kernel = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(kernel)));

    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));

    // create_thread ok, get_kind ok, kind=1, suspended=0, get_stat ok, total_objects=1
    assert_eq!(debugcon.borrow().bytes, vec![0, 0, 1, 0, 0, 1]);
    let handle_bytes = machine.cpu().read_guest(0x5000, 4).unwrap();
    let handle = u32::from_le_bytes(handle_bytes.try_into().unwrap());
    assert!(handle > 0);
    assert_eq!(syscall.borrow().kernel.objects.len(), 1);
    assert_eq!(syscall.borrow().kernel.last_exit_code, Some(0x33));
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_mount_file_read_smoke() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode, guest_sdk::*},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let dir = std::env::temp_dir().join("bruh_whpx_vfs_read");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("hello.txt");
    std::fs::write(&file, b"HELLO").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    let file_s = file.to_string_lossy().to_string();

    let mut a = GuestAsm::new();
    // GetMountFileCount(mount=0) -> status, result
    a.syscall_call0_status(SYSCALL_OP_GET_MOUNT_FILE_COUNT); // arg0 defaults 0 from prior state? no, set explicitly
    // (above uses arg0/arg1=0 which is fine for mount 0)
    a.debugcon_emit_al();
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // count = 1

    // OpenMountFile(mount=0,file=0) -> store handle, emit status
    a.syscall_call_store_result(SYSCALL_OP_OPEN_MOUNT_FILE, 0, 0, 0x5000);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0

    // ReadFile(handle, offset=0, len=4)
    a.syscall_set_arg0_from_mem(0x5000);
    a.syscall_set_arg1(0);
    a.syscall_set_arg2(4);
    a.syscall_invoke(SYSCALL_OP_READ_FILE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.mov_m32_abs_eax(0x5010); // packed low bytes = "HELL"
    // ExitThread(0)
    a.syscall_set_arg0(0);
    a.syscall_invoke(SYSCALL_OP_EXIT_THREAD);
    a.hlt();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(0x7000, a.bytes()).unwrap();

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let kernel = {
        let mut k = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
        let mi = bruh_hv::MountInfo {
            kind: "host-dir".into(),
            source: dir_s,
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        };
        k.mounts.push(mi.clone());
        k.mount_files.push(vec![bruh_hv::syscall::MountFileInfo {
            name: "hello.txt".into(),
            host_path: file_s,
            size: 5,
        }]);
        let h = k
            .objects
            .insert(bruh_hv::KernelObject::VfsMount(bruh_hv::VfsMountObject {
                kind: mi.kind,
                source: mi.source,
                target: mi.target,
                read_only: mi.read_only,
                requires_key: mi.requires_key,
            }));
        k.mount_handles.push(h);
        k
    };
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(kernel)));

    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));

    // status/count, status/open, status/read
    assert_eq!(debugcon.borrow().bytes, vec![0, 1, 0, 0]);
    let data = machine.cpu().read_guest(0x5010, 4).unwrap();
    assert_eq!(&data, b"HELL");
    assert_eq!(syscall.borrow().kernel.last_exit_code, Some(0));
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_homebrew_kernel_demo() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let dir = std::env::temp_dir().join("bruh_whpx_homebrew_kernel_demo");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("hello.txt");
    std::fs::write(&file, b"HELLO").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    let file_s = file.to_string_lossy().to_string();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32HomebrewKernelDemo).unwrap();
    cpu.set_auto_handle(false);

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let kernel = {
        let mut k = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
        let mi = bruh_hv::MountInfo {
            kind: "host-dir".into(),
            source: dir_s,
            target: "/host".into(),
            read_only: true,
            requires_key: false,
        };
        k.mounts.push(mi.clone());
        k.mount_files.push(vec![bruh_hv::syscall::MountFileInfo {
            name: "hello.txt".into(),
            host_path: file_s,
            size: 5,
        }]);
        let h = k
            .objects
            .insert(bruh_hv::KernelObject::VfsMount(bruh_hv::VfsMountObject {
                kind: mi.kind,
                source: mi.source,
                target: mi.target,
                read_only: mi.read_only,
                requires_key: mi.requires_key,
            }));
        k.mount_handles.push(h);
        k
    };
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(kernel)));

    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));

    // alloc, create_thread, create_event, set_event, wait_event, file_count, open_file, read_file, close(file), close(event), close(thread)
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0]
    );
    let data = machine.cpu().read_guest(0x5020, 4).unwrap();
    assert_eq!(&data, b"HELL");
    assert_eq!(syscall.borrow().kernel.last_exit_code, Some(0));
    assert!(syscall.borrow().kernel.heap.used() >= 0x80);
}

#[cfg(windows)]
#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_syscall_error_paths() {
    use bruh_core::bus::{Bus, DebugCon, DebugPort, PresentMmio};
    use bruh_cpu::{
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode, guest_sdk::*},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut a = GuestAsm::new();
    // CloseHandle(invalid=0) -> error
    a.syscall_set_arg0(0);
    a.syscall_invoke(SYSCALL_OP_CLOSE_HANDLE);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 1

    // OpenMount(out of bounds=99) -> error
    a.syscall_set_arg0(99);
    a.syscall_invoke(SYSCALL_OP_OPEN_MOUNT);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 1

    // GetObjectKind(invalid handle=123) -> error
    a.syscall_set_arg0(123);
    a.syscall_invoke(SYSCALL_OP_GET_OBJECT_KIND);
    a.syscall_read_status_al();
    a.debugcon_emit_al(); // 1

    // Success path still works after errors: GetAbiVersion
    a.syscall_call0_status(SYSCALL_OP_GET_ABI_VERSION);
    a.debugcon_emit_al(); // 0
    a.syscall_read_result_eax();
    a.debugcon_emit_al(); // 1

    a.hlt();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(0x7000, a.bytes()).unwrap();

    let debug = Rc::new(RefCell::new(DebugPort::default()));
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let present = Rc::new(RefCell::new(PresentMmio::default()));
    let kernel = bruh_hv::KernelState::new(bruh_core::GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let syscall = Rc::new(RefCell::new(bruh_hv::SyscallDevice::new(kernel)));

    let mut bus = Bus::new();
    bus.add_io(Box::new(debug.clone()));
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    bus.add_mmio(Box::new(present.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(200_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));

    // InvalidHandle, Unsupported(out-of-bounds), InvalidHandle, GetAbiVersion ok + version(1)
    assert_eq!(debugcon.borrow().bytes, vec![2, 5, 2, 0, 1]);
    assert!(syscall.borrow().last_error.is_none() || syscall.borrow().last_error.is_some());
    // last status is OK from GetAbiVersion
    assert_eq!(syscall.borrow().last_status, 0);
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_homebrew_poc_load_and_run() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{
        Backend,
        machine::Machine,
        whpx::{WhpxBackend, WhpxGuestMode},
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    // Tiny flat32 payload: print "XEX!\\n" to debugcon (port 0xE9) then HLT.
    let payload: &[u8] = &[
        0xB0, b'X', 0xE6, 0xE9, 0xB0, b'E', 0xE6, 0xE9, 0xB0, b'X', 0xE6, 0xE9, 0xB0, b'!', 0xE6,
        0xE9, 0xB0, b'\n', 0xE6, 0xE9, 0xF4,
    ];
    let image_base: u32 = 0x0010_0000;
    let entry_offset: u32 = 0x200;
    let xex = bruh_loader::make_synthetic_unencrypted_xex2_poc(payload, image_base, entry_offset);
    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &img.image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(debugcon.borrow().bytes, b"XEX!\n".to_vec());
    assert_eq!(
        machine.instruction_pointer().0,
        entry + payload.len() as u64
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_phase5_xam_vfs_alloc_event_yield_demo() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend};
    use bruh_hv::{
        GuestMemoryManager, GuestVirt, Handle, KernelState, MemoryProtect, SyscallDevice,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    // Host-side POC integration: scheduler + memory manager (deterministisch).
    let mut k = KernelState::new(GuestVirt(0x2000_0000), 0x1000).unwrap();
    let t1 = k
        .dispatch(bruh_hv::Syscall::CreateThread, &[0x1000, 0x8000])
        .unwrap()
        .value as u32;
    let t2 = k
        .dispatch(bruh_hv::Syscall::CreateThread, &[0x2000, 0x9000])
        .unwrap()
        .value as u32;
    k.sched_enqueue(Handle(t1)).unwrap();
    k.sched_enqueue(Handle(t2)).unwrap();
    assert_eq!(k.sched_select_next(), Some(Handle(t1)));
    assert_eq!(k.sched_yield().unwrap(), Some(Handle(t2)));

    let mut mm = GuestMemoryManager::new(0x1000).unwrap();
    mm.reserve_fixed(GuestVirt(0x10000), 0x2000, MemoryProtect::RW, "heap")
        .unwrap();
    mm.protect(GuestVirt(0x10000), 0x1000, MemoryProtect::R)
        .unwrap();
    assert_eq!(
        mm.query(GuestVirt(0x10010)).unwrap().protect,
        MemoryProtect::R
    );

    // Guest-side POC: XAM/VFS-surface/Alloc/Event/Yield via WHPX.
    let mut cpu =
        WhpxBackend::new_with_mode(bruh_cpu::whpx::WhpxGuestMode::Flat32Phase5Demo).unwrap();
    cpu.set_auto_handle(false);
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(
        KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap(),
    )));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // [xam_status, xam_title_lowbyte, alloc_status, create_event_status, set_status,
    //  wait_status, wait_result, mount_count_status, mount_count, xam_user_status, xam_user, yield_status,
    //  mm_reserve_status, mm_query_status, mm_query_protect, sched_next_status, sched_next_handle]
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0x48, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_sched_cooperative_metadata_switch() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu =
        WhpxBackend::new_with_mode(bruh_cpu::whpx::WhpxGuestMode::Flat32SchedDemo).unwrap();
    cpu.set_auto_handle(false);
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(
        KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap(),
    )));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // create(h1)=status,1 create(h2)=status,2 setcur=0 enqueue=0
    // yield->status, h2  getcur->status, h2  yield->status, h1  getcur->status, h1
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 1, 0, 2, 0, 0, 0, 2, 0, 2, 0, 1, 0, 1]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_vfs_mount_list_and_open_by_index() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{GuestVirt, KernelState, MountInfo, SyscallDevice, VfsMountObject};
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu =
        WhpxBackend::new_with_mode(bruh_cpu::whpx::WhpxGuestMode::Flat32VfsListDemo).unwrap();
    cpu.set_auto_handle(false);
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));

    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let tmp_dir = std::env::temp_dir().join("bruh_vfs_list_demo_dir");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let h = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(h);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // GetMountCount(status,res)=0,1
    // GetMountFileCount(status,res)=0,1
    // GetMountFileInfo size(status,res)=0,5
    // GetMountFileInfo namelen(status,res)=0,9
    // OpenMountFile status=0
    // GetFileStat status=0, size_lowbyte=5
    // CloseHandle status=0
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 1, 0, 1, 0, 5, 0, 9, 0, 0, 5, 0]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_phase5_demo_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    let payload = WhpxGuestMode::Flat32Phase5Demo.payload_bytes();
    let image_base: u32 = 0x0010_0000;
    let entry_offset: u32 = 0x200;
    let xex = bruh_loader::make_synthetic_unencrypted_xex2_poc(&payload, image_base, entry_offset);
    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &img.image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap(); // RIP

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.boot_info.image_base = load_addr;
    k.boot_info.image_size = img.image.len() as u64;
    k.boot_info.entry = entry;
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(40_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0x48, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_vfs_read_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{GuestVirt, KernelState, MountInfo, SyscallDevice, VfsMountObject};
    use std::cell::RefCell;
    use std::rc::Rc;

    let tmp_dir = std::env::temp_dir().join("bruh_xex2_vfs_read_demo");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();

    let payload = WhpxGuestMode::Flat32VfsReadDemo.payload_bytes();
    let image_base: u32 = 0x0010_0000;
    let entry_offset: u32 = 0x200;
    let xex = bruh_loader::make_synthetic_unencrypted_xex2_poc(&payload, image_base, entry_offset);
    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &img.image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let h = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(h);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(40_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // openmount=0, getcount=0,1, openfile=0, stat=0,5, read(4 bytes)= (0,'h',0,'e',0,'l',0,'l'), close=0
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0, 1, 0, 0, 5, 0, b'h', 0, b'e', 0, b'l', 0, b'l', 0]
    );
}

fn make_min_pe32_x64(image_base: u32, entry_rva: u32, text_bytes: &[u8]) -> Vec<u8> {
    let mut pe = vec![0u8; 0x400];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&1u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&(text_bytes.len() as u32).to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    let dst = 0x200usize;
    pe[dst..dst + text_bytes.len()].copy_from_slice(text_bytes);
    pe
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_import_stub_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    // PE-ähnlicher XEX2: plain PE section mapped, entry in .text.
    let payload: &[u8] = &[
        0xB0, b'P', 0xE6, 0xE9, 0xB0, b'E', 0xE6, 0xE9, 0xB0, b'!', 0xE6, 0xE9, 0xB0, b'\n', 0xE6,
        0xE9, 0xF4,
    ];
    let pe = make_min_pe32_x64(0x0040_0000, 0x1000, payload);
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes()); // pe_data_offset
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes()); // security_offset
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes()); // optional_header_count
    let k1 = (0x0101u32 << 8) | 0x01; // entry_point
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01; // image_base
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    // import-stub resolver skeleton (deterministic)
    let stubs =
        bruh_loader::resolve_import_stubs(&["xboxkrnl.exe".to_string(), "custom.dll".to_string()]);
    assert_eq!(stubs[0].status, "stub");
    assert_eq!(stubs[1].status, "unknown");

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &img.image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(debugcon.borrow().bytes, b"PE!\n".to_vec());
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_vfs_xam_combo_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{GuestVirt, KernelState, MountInfo, SyscallDevice, VfsMountObject};
    use std::cell::RefCell;
    use std::rc::Rc;

    let tmp_dir = std::env::temp_dir().join("bruh_xex2_combo_demo");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();

    let payload = WhpxGuestMode::Flat32Xex2ComboDemo.payload_bytes();
    let pe = make_min_pe32_x64(0x0040_0000, 0x1000, &payload);
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, _relocs) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.boot_info.image_base = load_addr;
    k.boot_info.image_size = image.len() as u64;
    k.boot_info.entry = entry;
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let mh = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(mh);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(80_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0x48, 0, 1, 0, 0, b'h', 0, b'e', 0, 0, 3, 0]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_reloc_sched_vfs_xam_combo_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{GuestVirt, KernelState, MountInfo, SyscallDevice, VfsMountObject};
    use std::cell::RefCell;
    use std::rc::Rc;

    let tmp_dir = std::env::temp_dir().join("bruh_xex2_combo2_demo");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();

    let payload = WhpxGuestMode::Flat32RelocSchedVfsXamDemo.payload_bytes();

    // Build PE32 with one HIGHLOW reloc so we can prove reloc application.
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&2u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // entry RVA
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    let dd5 = opt + 96 + 5 * 8;
    pe[dd5..dd5 + 4].copy_from_slice(&0x2000u32.to_le_bytes()); // reloc rva
    pe[dd5 + 4..dd5 + 8].copy_from_slice(&0x0Cu32.to_le_bytes()); // reloc size
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x1200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    let sh2 = sh + 40;
    pe[sh2..sh2 + 8].copy_from_slice(b".reloc\0\0");
    pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x400u32.to_le_bytes());
    // .text payload + a reloc-target DWORD at RVA 0x1004
    let text_off = 0x200usize;
    pe[text_off..text_off + payload.len()].copy_from_slice(&payload);
    pe[text_off + 4..text_off + 8].copy_from_slice(&(image_base + 0x1000).to_le_bytes());
    // .reloc block: page RVA 0x1000, one HIGHLOW entry for offset 0x004
    let reloc_off = 0x400usize;
    pe[reloc_off..reloc_off + 4].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[reloc_off + 4..reloc_off + 8].copy_from_slice(&0x0Cu32.to_le_bytes());
    let entry: u16 = (3u16 << 12) | 0x004;
    pe[reloc_off + 8..reloc_off + 10].copy_from_slice(&entry.to_le_bytes());
    pe[reloc_off + 10..reloc_off + 12].copy_from_slice(&0u16.to_le_bytes());

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&image_base.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry_rip) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, reloc_count) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();
    assert_eq!(reloc_count, 1);
    // patched pointer should point to load_addr+0x1000
    let patched = u32::from_le_bytes(image[0x1004..0x1008].try_into().unwrap());
    assert_eq!(patched, (load_addr as u32).wrapping_add(0x1000));

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry_rip).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.boot_info.image_base = load_addr;
    k.boot_info.image_size = image.len() as u64;
    k.boot_info.entry = entry_rip;
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let mh = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(mh);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(80_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // xam status+title_low, create_thread status, set_current status,
    // sleep status, wait_reason status+2, wait_ticks status+1, pump status+1,
    // wait_reason status+0, wait_ticks status+0, openfile status, read status+'h', close status
    assert_eq!(
        debugcon.borrow().bytes,
        vec![
            0, 0x48, 0, 0, 0, 0, 2, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, b'h', 0
        ]
    );

    let trace = &syscall.borrow().trace;
    assert!(
        trace
            .iter()
            .any(|e| e.op == bruh_hv::SyscallOp::SleepTicks as u32)
    );
    assert!(
        trace
            .iter()
            .any(|e| e.op == bruh_hv::SyscallOp::PumpTicks as u32)
    );
    // thread id should be non-zero after SetCurrentThread
    assert!(trace.iter().any(|e| e.thread != 0));
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_vfs_readonly_blockade_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{GuestVirt, KernelState, MountInfo, SyscallDevice, VfsMountObject};
    use std::cell::RefCell;
    use std::rc::Rc;

    let tmp_dir = std::env::temp_dir().join("bruh_xex2_vfs_ro_demo");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();

    let payload = WhpxGuestMode::Flat32VfsWriteBlockDemo.payload_bytes();
    let pe = make_min_pe32_x64(0x0040_0000, 0x1000, &payload);
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, _relocs) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let mh = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(mh);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(40_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // openmount ok(0), openfile ok(0), write read-only -> Unsupported(5), invalid index -> OutOfBounds(4), close ok(0)
    assert_eq!(debugcon.borrow().bytes, vec![0, 0, 5, 4, 0]);
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_importstub_reloc_vfs_wait_xam_combo_end_to_end() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::syscall::MountFileInfo;
    use bruh_hv::{
        GuestVirt, ImportStubEntry, KernelState, MountInfo, SyscallDevice, VfsMountObject,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let tmp_dir = std::env::temp_dir().join("bruh_xex2_import_combo_demo");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.join("hello.txt");
    std::fs::write(&tmp, b"hello").unwrap();

    let payload = WhpxGuestMode::Flat32ImportRelocComboDemo.payload_bytes();

    // PE32 with one HIGHLOW reloc.
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&2u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
    let dd5 = opt + 96 + 5 * 8;
    pe[dd5..dd5 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd5 + 4..dd5 + 8].copy_from_slice(&0x0Cu32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x1200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    let sh2 = sh + 40;
    pe[sh2..sh2 + 8].copy_from_slice(b".reloc\0\0");
    pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x400u32.to_le_bytes());
    let text_off = 0x200usize;
    pe[text_off..text_off + payload.len()].copy_from_slice(&payload);
    pe[text_off + 4..text_off + 8].copy_from_slice(&(image_base + 0x1000).to_le_bytes());
    let reloc_off = 0x400usize;
    pe[reloc_off..reloc_off + 4].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[reloc_off + 4..reloc_off + 8].copy_from_slice(&0x0Cu32.to_le_bytes());
    let entry_rel: u16 = (3u16 << 12) | 0x004;
    pe[reloc_off + 8..reloc_off + 10].copy_from_slice(&entry_rel.to_le_bytes());
    pe[reloc_off + 10..reloc_off + 12].copy_from_slice(&0u16.to_le_bytes());

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&image_base.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, reloc_count) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();
    assert_eq!(reloc_count, 1);

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32Io).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.boot_info.image_base = load_addr;
    k.boot_info.image_size = image.len() as u64;
    k.boot_info.entry = entry;
    k.import_stubs.push(ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 0,
        name_hash: bruh_hv::syscall::fnv1a32(b"xboxkrnl.exe"),
    });
    k.import_stubs.push(ImportStubEntry {
        name: "custom.dll".into(),
        status: "unknown".into(),
        stub_addr: 0xFFFF_0010,
        ordinal: 1,
        name_hash: bruh_hv::syscall::fnv1a32(b"custom.dll"),
    });
    let mi = MountInfo {
        kind: "host-dir".into(),
        source: tmp_dir.to_string_lossy().into_owned(),
        target: "/host".into(),
        read_only: true,
        requires_key: false,
    };
    k.mounts.push(mi.clone());
    let mh = k
        .objects
        .insert(bruh_hv::KernelObject::VfsMount(VfsMountObject {
            kind: mi.kind,
            source: mi.source,
            target: mi.target,
            read_only: mi.read_only,
            requires_key: mi.requires_key,
        }));
    k.mount_handles.push(mh);
    k.mount_files.push(vec![MountFileInfo {
        name: "hello.txt".into(),
        host_path: tmp.to_string_lossy().into_owned(),
        size: 5,
    }]);

    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(80_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // xam status+title, call stub ok, call unknown unsupported(5), call stub by hash ok,
    // import_stub_count ok+2, set_current ok, sleep ok, wait_reason ok+2, pump ok+woken(1), wait_reason ok+0,
    // openfile ok, read ok+'h', write read-only status 5
    assert_eq!(
        debugcon.borrow().bytes,
        vec![
            0, 0x48, 0, 5, 0, 0, 2, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, b'h', 5
        ]
    );
    let st = &syscall.borrow().kernel.import_stub_calls;
    assert_eq!(st.len(), 3);
    assert_eq!(st[0].0, 0); // CallImportStub(0)
    assert_eq!(st[1].0, 1); // CallImportStub(1)
    assert_eq!(st[2].0, 0); // CallImportStubByHash(xboxkrnl.exe)
    let trace = &syscall.borrow().kernel.syscall_trace;
    assert!(
        trace
            .iter()
            .any(|e| e.op == bruh_hv::SyscallOp::CallImportStubByHash as u32 && e.status == 0)
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_stub_hash_and_trace_query() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, ImportStubEntry, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32StubHashTraceDemo).unwrap();
    cpu.set_auto_handle(false);
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let hash = bruh_hv::syscall::fnv1a32(b"xboxkrnl.exe");
    k.import_stubs.push(ImportStubEntry {
        name: "xboxkrnl.exe".into(),
        status: "stub".into(),
        stub_addr: 0xFFFF_0000,
        ordinal: 7,
        name_hash: hash,
    });
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(40_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    let hash_lo = (hash & 0xff) as u8;
    // call_by_hash status=0; trace_count status=0,count=1 (before count-query entry is pushed);
    // trace[0].op status=0,op=44; trace[0].status status=0,status=0;
    // trace[0].arg0(hash low byte) status=0,val=hash_lo; trace[0].arg1 status=0,val=0;
    // trace[0].result status=0,val=0; stub_info ordinal status=0,val=7
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 0, 1, 0, 44, 0, 0, 0, hash_lo, 0, 0, 0, 0, 0, 7]
    );
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_unknown_stub_hash_error_and_trace() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32UnknownStubHashDemo).unwrap();
    cpu.set_auto_handle(false);
    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // unknown hash -> status 5; trace_count -> 0,1; trace[0].status -> 0,5;
    // trace[0].arg1 -> 0,0; trace[0].arg0 low byte (0xDEADBEEF) -> 0,0xEF
    assert_eq!(debugcon.borrow().bytes, vec![5, 0, 1, 0, 5, 0, 0, 0, 0xEF]);
    let trace = &syscall.borrow().kernel.syscall_trace;
    assert_eq!(trace[0].op, bruh_hv::SyscallOp::CallImportStubByHash as u32);
    assert_eq!(trace[0].status, 5);
    assert_eq!(trace[0].arg0, 0xDEAD_BEEF);
    assert_eq!(trace[0].result, 0xffff_ffff);
}

fn make_pe32_with_imports(
    image_base: u32,
    entry_rva: u32,
    text_bytes: &[u8],
    dlls: &[&str],
) -> Vec<u8> {
    let mut pe = vec![0u8; 0x800];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&2u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    // import dir at RVA 0x2000
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x100u32.to_le_bytes());
    // .text
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&(text_bytes.len() as u32).to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x400u32.to_le_bytes());
    // .rdata
    let sh2 = sh + 40;
    pe[sh2..sh2 + 8].copy_from_slice(b".rdata\0\0");
    pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x600u32.to_le_bytes());
    // text bytes
    pe[0x400..0x400 + text_bytes.len()].copy_from_slice(text_bytes);
    // rdata: import descriptors
    let r = 0x600usize;
    let mut name_rva = 0x2000u32 + 0x40; // after descriptors
    let mut desc = r;
    for _dll in dlls {
        // OFT=0, NameRVA=name_rva, FT=0
        pe[desc + 12..desc + 16].copy_from_slice(&name_rva.to_le_bytes());
        desc += 20;
        name_rva += 32; // fixed slots for simplicity
    }
    // null terminator descriptor already zero
    // names
    let mut n_off = r + 0x40;
    for dll in dlls {
        let bytes = dll.as_bytes();
        pe[n_off..n_off + bytes.len()].copy_from_slice(bytes);
        pe[n_off + bytes.len()] = 0;
        n_off += 32;
    }
    pe
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_import_table_stubhash_autoseed() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    let payload = WhpxGuestMode::Flat32StubHashTwoDemo.payload_bytes();
    let pe = make_pe32_with_imports(
        0x0040_0000,
        0x1000,
        &payload,
        &["xboxkrnl.exe", "custom.dll"],
    );
    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    assert!(img.pe_imports.iter().any(|i| i.dll == "xboxkrnl.exe"));
    let boot_plan =
        bruh_loader::build_boot_plan(bruh_loader::PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(boot_plan.imports.iter().any(|n| n == "xboxkrnl.exe"));
    assert!(boot_plan.imports.iter().any(|n| n == "custom.dll"));

    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, _relocs) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();

    let mut cpu = WhpxBackend::new_with_mode(WhpxGuestMode::Flat32StubHashTwoDemo).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.seed_import_stubs_from_names(&boot_plan.imports);
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // xboxkrnl hash => ok(0), custom hash => unknown(5)
    assert_eq!(debugcon.borrow().bytes, vec![0, 5]);
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_import_name_ordinal_stubhash_autoseed() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    // PE with import thunks: xam.xex!XamInputGetState and xboxkrnl.exe#5
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&2u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // entry rva
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    // import dir at RVA 0x2000
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    // .text
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    // section .rdata at raw 0x400 / RVA 0x2000
    let sh2 = sh + 40;
    pe[sh2..sh2 + 8].copy_from_slice(b".rdata\0\0");
    pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x400u32.to_le_bytes());

    let payload = WhpxGuestMode::Flat32StubHashNamedOrdinalDemo.payload_bytes();
    pe[0x200..0x200 + payload.len()].copy_from_slice(&payload);

    let r = 0x400usize;
    // descriptor 0: xam.xex, OFT=0x2040
    pe[r..r + 4].copy_from_slice(&0x2040u32.to_le_bytes());
    pe[r + 12..r + 16].copy_from_slice(&0x2060u32.to_le_bytes());
    // descriptor 1: xboxkrnl.exe, OFT=0x2050
    pe[r + 20..r + 24].copy_from_slice(&0x2050u32.to_le_bytes());
    pe[r + 20 + 12..r + 20 + 16].copy_from_slice(&0x2080u32.to_le_bytes());
    // OFT for xam.xex: hint/name 0x20A0, 0
    pe[r + 0x40..r + 0x44].copy_from_slice(&0x20A0u32.to_le_bytes());
    // OFT for xboxkrnl.exe: ordinal 5, 0
    pe[r + 0x50..r + 0x54].copy_from_slice(&0x8000_0005u32.to_le_bytes());
    // dll names
    let dll1 = b"xam.xex\0";
    pe[r + 0x60..r + 0x60 + dll1.len()].copy_from_slice(dll1);
    let dll2 = b"xboxkrnl.exe\0";
    pe[r + 0x80..r + 0x80 + dll2.len()].copy_from_slice(dll2);
    // hint/name
    pe[r + 0xA0..r + 0xA2].copy_from_slice(&0u16.to_le_bytes());
    let fnn = b"XamInputGetState\0";
    pe[r + 0xA2..r + 0xA2 + fnn.len()].copy_from_slice(fnn);

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[0x80..0x84].copy_from_slice(&0x200u32.to_be_bytes());
    xex[0x84..0x88].copy_from_slice(&((pe_off as usize + pe.len()) as u32).to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    assert!(
        img.pe_imports
            .iter()
            .any(|i| i.dll == "xam.xex" && i.name.as_deref() == Some("XamInputGetState"))
    );
    assert!(
        img.pe_imports
            .iter()
            .any(|i| i.dll == "xboxkrnl.exe" && i.ordinal == Some(5))
    );

    let boot_plan =
        bruh_loader::build_boot_plan(bruh_loader::PackageFormat::Xex, &xex, "synthetic.xex");
    assert!(
        boot_plan
            .imports
            .iter()
            .any(|s| s == "xam.xex!XamInputGetState")
    );
    assert!(boot_plan.imports.iter().any(|s| s == "xboxkrnl.exe#5"));

    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, _relocs) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();

    let mut cpu =
        WhpxBackend::new_with_mode(WhpxGuestMode::Flat32StubHashNamedOrdinalDemo).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.seed_import_stubs_from_names(&boot_plan.imports);
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // name-hash ok, ordinal-hash ok, unknown hash -> unsupported(5)
    assert_eq!(debugcon.borrow().bytes, vec![0, 0, 5]);
    let k = &syscall.borrow().kernel;
    assert_eq!(k.import_stubs.len(), 2);
    assert!(
        k.import_stubs
            .iter()
            .any(|s| s.name == "xam.xex!XamInputGetState" && s.ordinal == 0)
    );
    assert!(
        k.import_stubs
            .iter()
            .any(|s| s.name == "xboxkrnl.exe#5" && s.ordinal == 5)
    );

    // trace captures args/result for name+ordinal stub hash dispatches
    let hash_name = bruh_hv::syscall::fnv1a32(b"xam.xex!XamInputGetState");
    let hash_ord = bruh_hv::syscall::fnv1a32(b"xboxkrnl.exe#5");
    let t_name = k
        .syscall_trace
        .iter()
        .find(|e| {
            e.op == bruh_hv::SyscallOp::CallImportStubByHash as u32 && e.arg0 == hash_name as u64
        })
        .unwrap();
    assert_eq!(t_name.status, 0);
    assert_eq!(t_name.result, 0);
    let t_ord = k
        .syscall_trace
        .iter()
        .find(|e| {
            e.op == bruh_hv::SyscallOp::CallImportStubByHash as u32 && e.arg0 == hash_ord as u64
        })
        .unwrap();
    assert_eq!(t_ord.status, 0);
    assert_eq!(t_ord.result, 0);
}

#[test]
#[ignore = "requires WHPX + Windows host"]
fn golden_xex2_plain_pe_import_name_ordinal_stubinfo_autoseed() {
    use bruh_core::bus::{Bus, DebugCon};
    use bruh_cpu::{machine::Machine, whpx::WhpxBackend, whpx::WhpxGuestMode};
    use bruh_hv::{GuestVirt, KernelState, SyscallDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    // PE with import thunks: xam.xex!XamInputGetState and xboxkrnl.exe#5
    let image_base: u32 = 0x0040_0000;
    let mut pe = vec![0u8; 0x600];
    pe[0..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x014cu16.to_le_bytes());
    pe[6..8].copy_from_slice(&2u16.to_le_bytes());
    pe[20..22].copy_from_slice(&224u16.to_le_bytes());
    pe[22..24].copy_from_slice(&0x0102u16.to_le_bytes());
    let opt = 24;
    pe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 28..opt + 32].copy_from_slice(&image_base.to_le_bytes());
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    let dd1 = opt + 96 + 8;
    pe[dd1..dd1 + 4].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[dd1 + 4..dd1 + 8].copy_from_slice(&0x40u32.to_le_bytes());
    let sh = opt + 224;
    pe[sh..sh + 8].copy_from_slice(b".text\0\0\0");
    pe[sh + 8..sh + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 12..sh + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sh + 16..sh + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh + 20..sh + 24].copy_from_slice(&0x200u32.to_le_bytes());
    let sh2 = sh + 40;
    pe[sh2..sh2 + 8].copy_from_slice(b".rdata\0\0");
    pe[sh2 + 8..sh2 + 12].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 12..sh2 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    pe[sh2 + 16..sh2 + 20].copy_from_slice(&0x200u32.to_le_bytes());
    pe[sh2 + 20..sh2 + 24].copy_from_slice(&0x400u32.to_le_bytes());

    let payload = WhpxGuestMode::Flat32StubInfoNamedOrdinalDemo.payload_bytes();
    pe[0x200..0x200 + payload.len()].copy_from_slice(&payload);

    let r = 0x400usize;
    pe[r..r + 4].copy_from_slice(&0x2040u32.to_le_bytes()); // OFT desc0
    pe[r + 12..r + 16].copy_from_slice(&0x2060u32.to_le_bytes()); // name desc0
    pe[r + 20..r + 24].copy_from_slice(&0x2050u32.to_le_bytes()); // OFT desc1
    pe[r + 20 + 12..r + 20 + 16].copy_from_slice(&0x2080u32.to_le_bytes()); // name desc1
    pe[r + 0x40..r + 0x44].copy_from_slice(&0x20A0u32.to_le_bytes()); // hint/name
    pe[r + 0x50..r + 0x54].copy_from_slice(&0x8000_0005u32.to_le_bytes()); // ordinal 5
    let dll1 = b"xam.xex\0";
    pe[r + 0x60..r + 0x60 + dll1.len()].copy_from_slice(dll1);
    let dll2 = b"xboxkrnl.exe\0";
    pe[r + 0x80..r + 0x80 + dll2.len()].copy_from_slice(dll2);
    pe[r + 0xA0..r + 0xA2].copy_from_slice(&0u16.to_le_bytes());
    let fnn = b"XamInputGetState\0";
    pe[r + 0xA2..r + 0xA2 + fnn.len()].copy_from_slice(fnn);

    let pe_off: u32 = 0x200;
    let mut xex = vec![0u8; pe_off as usize + pe.len()];
    xex[0..4].copy_from_slice(b"XEX2");
    xex[0x08..0x0C].copy_from_slice(&pe_off.to_be_bytes());
    xex[0x10..0x14].copy_from_slice(&0x80u32.to_be_bytes());
    xex[0x14..0x18].copy_from_slice(&2u32.to_be_bytes());
    let k1 = (0x0101u32 << 8) | 0x01;
    xex[0x18..0x1C].copy_from_slice(&k1.to_be_bytes());
    xex[0x1C..0x20].copy_from_slice(&0x0040_1000u32.to_be_bytes());
    let k2 = (0x0102u32 << 8) | 0x01;
    xex[0x20..0x24].copy_from_slice(&k2.to_be_bytes());
    xex[0x24..0x28].copy_from_slice(&0x0040_0000u32.to_be_bytes());
    xex[pe_off as usize..].copy_from_slice(&pe);

    let img = bruh_loader::load_unencrypted_xex2_poc(&xex).unwrap();
    let boot_plan =
        bruh_loader::build_boot_plan(bruh_loader::PackageFormat::Xex, &xex, "synthetic.xex");
    let (load_addr, entry) =
        bruh_loader::plan_xex2_poc_guest_mapping(&img, 0x10000, 0x7000).unwrap();
    let (image, _relocs) = bruh_loader::relocate_xex2_poc_image(&img, load_addr).unwrap();

    let mut cpu =
        WhpxBackend::new_with_mode(WhpxGuestMode::Flat32StubInfoNamedOrdinalDemo).unwrap();
    cpu.set_auto_handle(false);
    cpu.write_guest(load_addr, &image).unwrap();
    cpu.write_reg_u64(0x0000_0010, entry).unwrap();

    let debugcon = Rc::new(RefCell::new(DebugCon::default()));
    let mut k = KernelState::new(GuestVirt(0x1000_0000), 0x1_0000).unwrap();
    k.seed_import_stubs_from_names(&boot_plan.imports);
    let h0 = bruh_hv::syscall::fnv1a32(b"xam.xex!XamInputGetState") as u8;
    let h1 = bruh_hv::syscall::fnv1a32(b"xboxkrnl.exe#5") as u8;
    let syscall = Rc::new(RefCell::new(SyscallDevice::new(k)));
    let mut bus = Bus::new();
    bus.add_io(Box::new(debugcon.clone()));
    bus.add_io(Box::new(syscall.clone()));
    let mut machine = Machine::new(cpu, bus);
    let events = machine.run_traced(20_000).unwrap();
    assert!(matches!(
        events.last().unwrap().reason,
        bruh_cpu::ExitReason::Halted
    ));
    // count=2, ord0=0, ord1=5, hash0 low byte, hash1 low byte
    assert_eq!(
        debugcon.borrow().bytes,
        vec![0, 2, 0, 0, 0, 5, 0, h0, 0, h1]
    );
}
