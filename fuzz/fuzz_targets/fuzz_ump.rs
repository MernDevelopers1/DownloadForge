#![no_main]

use libfuzzer_sys::fuzz_target;
use download_sabr::ump::{read_varint, UmpReader};

fuzz_target!(|data: &[u8]| {
    // 1. Fuzz varint reading
    let _ = read_varint(data);

    // 2. Fuzz UMP reader feed & stream parsing
    let mut reader = UmpReader::new();
    reader.feed(data);
    while let Some(part) = reader.next_part() {
        let _ = part.part_type;
        let _ = part.data.len();
    }
});
