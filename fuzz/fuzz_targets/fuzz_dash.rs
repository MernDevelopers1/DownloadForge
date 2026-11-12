#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(xml_str) = std::str::from_utf8(data) {
        let _ = download_dash::parser::parse_mpd(xml_str, "https://example.com/manifest.mpd");
    }
});

