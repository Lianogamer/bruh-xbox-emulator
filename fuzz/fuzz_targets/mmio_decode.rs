#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Darf nie paniken/crashen, egal welche Bytes reinkommen.
    let _ = bruh_cpu::x86_decode::decode_instruction_len(data, data.len());
    let _ = bruh_cpu::x86_decode::decode_store_source(data);
    let _ = bruh_cpu::x86_decode::decode_load_destination(data);

    // Auch mit abgeschnittener "available"-Länge.
    if !data.is_empty() {
        let avail = data[0] as usize % (data.len() + 1);
        let _ = bruh_cpu::x86_decode::decode_instruction_len(data, avail);
    }
});
