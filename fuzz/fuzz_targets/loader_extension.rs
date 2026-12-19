#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Extension-Erkennung muss robust gegen beliebige UTF-8/ASCII-Inputs sein.
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = bruh_loader::detect_format_from_extension(s);
    }
    // Auch Lossy-Pfad darf nicht paniken.
    let lossy = String::from_utf8_lossy(data);
    let _ = bruh_loader::detect_format_from_extension(&lossy);
});
