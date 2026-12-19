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
