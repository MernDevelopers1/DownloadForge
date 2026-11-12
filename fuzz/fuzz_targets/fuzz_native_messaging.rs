#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let mut cursor = Cursor::new(data);
        while let Ok(Some(payload)) = download_bridge::framing::read_frame(&mut cursor).await {
            let _ = payload.len();
        }
    });
});

