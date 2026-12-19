#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Interpret bytes as u32 LE stream
    let mut dwords = Vec::with_capacity(data.len() / 4);
    for chunk in data.chunks_exact(4) {
        dwords.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    // Format-layer parsing must not panic.
    for pkt in bruh_gpu::iter_type3_packets(&dwords) {
        if let Ok(pkt) = pkt {
            let _ = bruh_gpu::decode_poc_command(pkt.header, pkt.payload);
        }
    }
    // Execution-layer buffer decode must not panic.
    let mut gpu = bruh_gpu::SoftwareGpu::new(16, 16);
    let _ = gpu.execute_buffer(&dwords);

    // Simulate ring wraparound: split stream into two halves and reassemble as wrapped ring.
    if !dwords.is_empty() {
        let split = (data.first().copied().unwrap_or(0) as usize) % dwords.len();
        let mut ring = Vec::with_capacity(dwords.len());
        ring.extend_from_slice(&dwords[split..]);
        ring.extend_from_slice(&dwords[..split]);
        let mut gpu2 = bruh_gpu::SoftwareGpu::new(16, 16);
        let _ = gpu2.execute_buffer(&ring);
    }
});
