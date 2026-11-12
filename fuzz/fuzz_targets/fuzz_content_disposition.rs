#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = download_files::parse_content_disposition(s);
        let _ = download_files::resolve_download_filename(
            "test_suggestion",
            Some(s),
            "https://example.com/fallback.bin",
            Some("application/octet-stream"),
        );
    }
});
