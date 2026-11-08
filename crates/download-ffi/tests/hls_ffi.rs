use download_ffi::*;
use download_hls::MockHlsServer;
use sha2::{Digest, Sha256};
use std::ffi::{CStr, CString};
use std::path::PathBuf;

struct Fixture {
    handle: DfEngineHandle,
    out: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir()
            .join("df_ffi_hls_test")
            .join(name)
            .join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let parts = dir.join("parts");
        let parts_c = CString::new(parts.to_str().unwrap()).unwrap();
        let handle = unsafe { df_engine_create(parts_c.as_ptr()) };
        assert!(!handle.is_null());
        Self {
            handle,
            out: dir.join("out"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.handle) };
        let _ = std::fs::remove_dir_all(self.out.parent().unwrap());
    }
}

#[test]
fn test_ffi_hls_download_lifecycle_and_sha256() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let seg1 = b"FFI_HLS_SEGMENT_A_12345".to_vec();
    let seg2 = b"FFI_HLS_SEGMENT_B_67890".to_vec();

    let mut expected = Vec::new();
    expected.extend_from_slice(&seg1);
    expected.extend_from_slice(&seg2);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected));

    let server =
        rt.block_on(async { MockHlsServer::start(vec![seg1, seg2], None, false, None).await });

    let f = Fixture::new("ffi_hls_e2e");
    std::fs::create_dir_all(&f.out).unwrap();

    let playlist_url = format!("{}/master.m3u8", server.base_url);
    let url_c = CString::new(playlist_url).unwrap();
    let name_c = CString::new("test_stream.ts").unwrap();
    let out_dir_c = CString::new(f.out.to_str().unwrap()).unwrap();

    let mut job_id_buf = [0i8; 64];

    let rc = unsafe {
        df_download_add_hls(
            f.handle,
            url_c.as_ptr(),
            name_c.as_ptr(),
            out_dir_c.as_ptr(),
            2,
            std::ptr::null(),
            job_id_buf.as_mut_ptr(),
            job_id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);

    let job_id = unsafe {
        CStr::from_ptr(job_id_buf.as_ptr())
            .to_str()
            .unwrap()
            .to_string()
    };
    assert!(!job_id.is_empty());

    let start_rc = unsafe { df_download_start(f.handle, job_id_buf.as_ptr()) };
    assert_eq!(start_rc, DF_OK);

    // Poll until complete
    let mut finished = false;
    let mut final_path = None;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut list_ptr: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        let l_rc = unsafe { df_download_list(f.handle, &mut list_ptr, &mut count) };
        if l_rc == DF_OK && !list_ptr.is_null() && count > 0 {
            for i in 0..count {
                let info = unsafe { &*list_ptr.add(i as usize) };
                let current_id = unsafe { CStr::from_ptr(info.id).to_str().unwrap() };
                if current_id == job_id {
                    if info.status == DF_STATUS_COMPLETE {
                        finished = true;
                        if !info.final_path.is_null() {
                            final_path = Some(unsafe {
                                CStr::from_ptr(info.final_path)
                                    .to_str()
                                    .unwrap()
                                    .to_string()
                            });
                        }
                    } else if info.status == DF_STATUS_ERROR {
                        let err_msg = if !info.error_message.is_null() {
                            unsafe { CStr::from_ptr(info.error_message).to_str().unwrap() }
                        } else {
                            "unknown error"
                        };
                        let err_code = if !info.error_code.is_null() {
                            unsafe { CStr::from_ptr(info.error_code).to_str().unwrap() }
                        } else {
                            ""
                        };
                        panic!("HLS job entered ERROR status: [{}] {}", err_code, err_msg);
                    }
                }
            }
            unsafe { df_download_list_free(list_ptr, count) };
        }
        if finished {
            break;
        }
    }

    assert!(finished, "HLS job should complete via engine FFI");
    let downloaded_path = final_path.expect("final_path must be present on complete");
    let downloaded_bytes = std::fs::read(&downloaded_path).unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));
    assert_eq!(actual_sha256, expected_sha256);
}
