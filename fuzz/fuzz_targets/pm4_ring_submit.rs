#![no_main]

use libfuzzer_sys::fuzz_target;
use bruh_core::bus::{GpuPocMmio, MmioDevice, GpuPocSubmission};
use bruh_gpu::SoftwareGpu;

fn le_u32(b: &[u8], off: usize) -> u32 {
    let Some(s) = b.get(off..off+4) else { return 0; };
    u32::from_le_bytes([s[0], s[1], s[2], s[3]])
}

fn read_ring_words(mem: &[u8], gpa: u64, size_dwords: u32, read_ptr: u32, write_ptr: u32, max_steps: u32) -> (Vec<u32>, u32) {
    let mut out = Vec::new();
    if size_dwords == 0 { return (out, read_ptr); }
    let size = size_dwords;
    if size.is_power_of_two() {
        let mask = size - 1;
        let available = write_ptr.wrapping_sub(read_ptr).min(size).min(max_steps);
        for i in 0..available {
            let slot = read_ptr.wrapping_add(i) & mask;
            let addr = (gpa as usize).wrapping_add((slot as usize) * 4);
            let w = if let Some(s) = mem.get(addr..addr+4) { u32::from_le_bytes([s[0],s[1],s[2],s[3]]) } else { 0 };
            out.push(w);
        }
        return (out, read_ptr.wrapping_add(available));
    }
    // legacy modulo path
    let mut rp = read_ptr % size;
    let wp = write_ptr % size;
    let available = if wp >= rp { wp - rp } else { size - rp + wp };
    let steps = available.min(size).min(max_steps);
    for _ in 0..steps {
        let addr = (gpa as usize).wrapping_add((rp as usize) * 4);
        let w = if let Some(s) = mem.get(addr..addr+4) { u32::from_le_bytes([s[0],s[1],s[2],s[3]]) } else { 0 };
        out.push(w);
        rp = (rp + 1) % size;
    }
    (out, rp)
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 16 { return; }
    // Layout: control header + guest memory bytes.
    // header (16 bytes): gpa_lo(u32), size_dwords(u32), read_ptr(u32), write_ptr(u32)
    let gpa = (le_u32(data, 0) as u64) & 0xFFFF; // keep small for mem indexing
    let size_dwords = le_u32(data, 4);
    let read_ptr = le_u32(data, 8);
    let write_ptr = le_u32(data, 12);
    let mem = &data[16..];
    let mem_len = mem.len().min(4096);
    let mem = &mem[..mem_len];

    let mut dev = GpuPocMmio::default();
    // Program MMIO ring registers (doorbell + ring bytes + wraparound sequences).
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x10), 4, gpa as u64);          // RING_BASE_LO
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x14), 4, 0u64);                   // RING_BASE_HI
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x18), 4, size_dwords as u64);         // RING_SIZE_DWORDS
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x1C), 4, read_ptr as u64);            // RING_READ_PTR
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x20), 4, write_ptr as u64);           // RING_WRITE_PTR
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x04), 4, 2u64);                   // DOORBELL_RING

    let pending = dev.take_pending();
    let mut gpu = SoftwareGpu::new(16, 16);
    if let Some(GpuPocSubmission::Ring { gpa: rgpa, size_dwords: rs, read_ptr: rp, write_ptr: wp }) = pending {
        let (dwords, new_rp) = read_ring_words(mem, rgpa, rs, rp, wp, 4096);
        let _ = gpu.execute_buffer(&dwords);
        // simulate device state update
        dev.ring_read_ptr = new_rp;
        dev.busy = false;
        dev.present_count = gpu.present_count as u32;
        dev.executed_cmds = gpu.present_count as u32; // harmless POC metric
        let _ = &dev;
    }

    // Second submission: mutate write_ptr/read_ptr to force wraparound/overlap sequences.
    let wp2 = le_u32(data, 8) ^ 0x5A5A_5A5A; // derived
    let rp2 = dev.ring_read_ptr;
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x1C), 4, rp2 as u64);
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x20), 4, wp2 as u64);
    let _ = dev.mmio_write(bruh_core::GuestPhys(0x04), 4, 2u64);
    if let Some(GpuPocSubmission::Ring { gpa: rgpa, size_dwords: rs, read_ptr: rp, write_ptr: wp }) = dev.take_pending() {
        let (dwords, new_rp) = read_ring_words(mem, rgpa, rs, rp, wp, 4096);
        let _ = gpu.execute_buffer(&dwords);
        dev.ring_read_ptr = new_rp;
        dev.busy = false;
        let _ = &dev;
    }

    // Also fuzz linear doorbell path from the same bytes.
    let mut dev2 = GpuPocMmio::default();
    let cmd_gpa = gpa;
    let cmd_len = (mem_len / 4) as u32;
    let _ = dev2.mmio_write(bruh_core::GuestPhys(0x08), 4, cmd_gpa as u64);
    let _ = dev2.mmio_write(bruh_core::GuestPhys(0x0C), 4, 0u64);
    let _ = dev2.mmio_write(bruh_core::GuestPhys(0x24), 4, cmd_len as u64);
    let _ = dev2.mmio_write(bruh_core::GuestPhys(0x04), 4, 1u64);
    if let Some(GpuPocSubmission::Linear { gpa: lgpa, len_dwords }) = dev2.take_pending() {
        let mut dwords = Vec::new();
        let max = (len_dwords as usize).min(4096);
        for i in 0..max {
            let addr = (lgpa as usize).wrapping_add(i*4);
            if let Some(s) = mem.get(addr..addr+4) { dwords.push(u32::from_le_bytes([s[0],s[1],s[2],s[3]])); } else { break; }
        }
        let mut gpu2 = SoftwareGpu::new(16,16);
        let _ = gpu2.execute_buffer(&dwords);
    }
});
