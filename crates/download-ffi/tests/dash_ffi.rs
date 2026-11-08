use download_dash::MockDashServer;
use download_ffi::*;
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
            .join("df_ffi_dash_test")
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
fn test_ffi_dash_download_lifecycle_and_sha256() {
    let rt = tokio::runtime::Runtime::new().unwrap();

    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="1" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"FFI_DASH_VIDEO_INIT_12345".to_vec();
    let v_seg0 = b"FFI_DASH_VIDEO_CHUNK_0_ABC".to_vec();
    let v_seg1 = b"FFI_DASH_VIDEO_CHUNK_1_DEF".to_vec();

    let mut expected = Vec::new();
    expected.extend_from_slice(&v_init);
    expected.extend_from_slice(&v_seg0);
    expected.extend_from_slice(&v_seg1);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected));

    let server = rt.block_on(async {
        MockDashServer::start(mpd.to_string(), v_init, vec![v_seg0, v_seg1], None, vec![]).await
    });

    let f = Fixture::new("ffi_dash_e2e");
    std::fs::create_dir_all(&f.out).unwrap();

    let manifest_url = format!("{}/manifest.mpd", server.base_url);
    let url_c = CString::new(manifest_url).unwrap();
    let name_c = CString::new("test_dash.mp4").unwrap();
    let out_dir_c = CString::new(f.out.to_str().unwrap()).unwrap();

    let mut job_id_buf = [0i8; 64];

    let rc = unsafe {
        df_download_add_dash(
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
                        // Phase 7 review: a finished DASH job lists all its bytes (it listed 0).
                        assert!(info.total_bytes > 0);
                        assert_eq!(info.downloaded_bytes, info.total_bytes);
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
                        panic!("DASH job entered ERROR status: [{}] {}", err_code, err_msg);
                    }
                }
            }
            unsafe { df_download_list_free(list_ptr, count) };
        }
        if finished {
            break;
        }
    }

    assert!(finished, "DASH job should complete via engine FFI");
    let downloaded_path = final_path.expect("final_path must be present on complete");
    let downloaded_bytes = std::fs::read(&downloaded_path).unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));
    assert_eq!(actual_sha256, expected_sha256);
}

#[test]
fn test_ffi_dash_manifest_inline_and_restart_survival() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="1" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_VIDEO_INIT_HEADER_BIN".to_vec();
    let v_seg0 = b"DASH_VIDEO_SEGMENT_CHUNK_0".to_vec();
    let v_seg1 = b"DASH_VIDEO_SEGMENT_CHUNK_1".to_vec();

    let mut expected_bytes = Vec::new();
    expected_bytes.extend_from_slice(&v_init);
    expected_bytes.extend_from_slice(&v_seg0);
    expected_bytes.extend_from_slice(&v_seg1);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected_bytes));

    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(async {
        MockDashServer::start(mpd.to_string(), v_init, vec![v_seg0, v_seg1], None, vec![]).await
    });

    let dir = std::env::temp_dir()
        .join("df_ffi_dash_manifest_test")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    let parts = dir.join("parts");
    let out = dir.join("out");
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&out).unwrap();

    let parts_c = CString::new(parts.to_str().unwrap()).unwrap();
    let handle = unsafe { df_engine_create(parts_c.as_ptr()) };
    assert!(!handle.is_null());

    let base_url = format!("{}/manifest.mpd", server.base_url);
    let mpd_c = CString::new(mpd).unwrap();
    let base_url_c = CString::new(base_url).unwrap();
    let name_c = CString::new("test_inline_dash.mp4").unwrap();
    let out_dir_c = CString::new(out.to_str().unwrap()).unwrap();

    let mut job_id_buf = [0i8; 64];

    let rc = unsafe {
        df_download_add_dash_manifest(
            handle,
            mpd_c.as_ptr(),
            base_url_c.as_ptr(),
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

    // Verify manifest was saved to parts/<job_id>.mpd
    let manifest_on_disk = parts.join(format!("{}.mpd", job_id));
    assert!(
        manifest_on_disk.exists(),
        "Manifest XML file must exist in parts_dir"
    );
    let content = std::fs::read_to_string(&manifest_on_disk).unwrap();
    assert_eq!(content, mpd);

    // Test engine restart survival: destroy handle, re-create from same parts_dir, verify job is loaded
    unsafe { df_engine_destroy(handle) };

    let new_handle = unsafe { df_engine_create(parts_c.as_ptr()) };
    assert!(!new_handle.is_null());

    // Start download with new engine instance
    let job_id_c = CString::new(job_id.clone()).unwrap();
    let start_rc = unsafe { df_download_start(new_handle, job_id_c.as_ptr()) };
    assert_eq!(start_rc, DF_OK);

    // Poll until complete
    let mut finished = false;
    let mut final_path = None;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut list_ptr: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        let l_rc = unsafe { df_download_list(new_handle, &mut list_ptr, &mut count) };
        if l_rc == DF_OK && !list_ptr.is_null() && count > 0 {
            for i in 0..count {
                let info = unsafe { &*list_ptr.add(i as usize) };
                let current_id = unsafe { CStr::from_ptr(info.id).to_str().unwrap() };
                if current_id == job_id {
                    if info.status == DF_STATUS_COMPLETE {
                        finished = true;
                        assert!(info.total_bytes > 0);
                        assert_eq!(info.downloaded_bytes, info.total_bytes);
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
                        panic!("DASH job entered ERROR status: {}", err_msg);
                    }
                }
            }
            unsafe { df_download_list_free(list_ptr, count) };
        }
        if finished {
            break;
        }
    }

    assert!(
        finished,
        "Restarted DASH manifest job should complete via engine FFI"
    );
    let downloaded_path = final_path.expect("final_path must be present on complete");
    let downloaded_bytes = std::fs::read(&downloaded_path).unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));
    assert_eq!(actual_sha256, expected_sha256);

    unsafe { df_engine_destroy(new_handle) };
    let _ = std::fs::remove_dir_all(&dir);
}
