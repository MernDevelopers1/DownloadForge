#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = m3u8_rs::parse_playlist_res(data);
});

