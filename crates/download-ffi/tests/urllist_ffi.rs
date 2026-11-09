//! URL list import through the FFI (P8-2).

use download_ffi::*;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

fn import(content: &str, hint: &str) -> Vec<serde_json::Value> {
    let c = CString::new(content).unwrap();
    let h = CString::new(hint).unwrap();
    let mut out: *mut c_char = std::ptr::null_mut();
    let rc = unsafe { df_urllist_import(c.as_ptr(), h.as_ptr(), &mut out) };
    assert_eq!(rc, DF_OK);
    let json = unsafe { CStr::from_ptr(out) }.to_str().unwrap().to_string();
    unsafe { df_string_free(out) };
    serde_json::from_str(&json).unwrap()
}

// Review fix: an explicit "txt" hint was overridden when the first line contained "," and
// "url", which cut a URL with a comma in its query at the comma.
#[test]
fn explicit_txt_hint_is_not_sniffed_as_csv() {
    let items = import("https://ok.example/get?redirect_url=a,b\n", "txt");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["url"], "https://ok.example/get?redirect_url=a,b");
}

#[test]
fn csv_hint_reads_columns_and_unsafe_schemes_are_dropped() {
    let items = import(
        "url,filename\nfile:///etc/passwd,p\n\"https://ok.example/a,b.zip\",a.zip\n",
        "csv",
    );
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["url"], "https://ok.example/a,b.zip");
    assert_eq!(items[0]["filename"], "a.zip");
}
