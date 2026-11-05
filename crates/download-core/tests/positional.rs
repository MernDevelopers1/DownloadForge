use download_core::DownloadEngine;
use download_testkit::MockServer;
use std::fs;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn fixture(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31 + 7) & 0xff) as u8).collect()
}

#[tokio::test]
async fn positional_writes_no_assembly_copy() {
    let payload = fixture(1024 * 1024); // 1 MiB
    let server = MockServer::start(payload.clone(), Default::default()).await;

    let dir = std::env::temp_dir().join(format!("df_pos_test_{}", std::process::id()));
    let parts_dir = dir.join("parts");
    let out_dir = dir.join("out");
    fs::create_dir_all(&parts_dir).unwrap();
    fs::create_dir_all(&out_dir).unwrap();

    let engine = DownloadEngine::new(parts_dir.clone()).unwrap();
    let job = engine
        .prepare_job("job_pos_1", &server.url, "pos_file.bin", out_dir.clone(), 8)
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel(100);
    let cancel = CancellationToken::new();

    // Spawn progress consumer
    let progress_drain = tokio::spawn(async move { while let Some(_evt) = rx.recv().await {} });

    let res = tokio::time::timeout(
        Duration::from_secs(10),
        engine.start_download(&job.id, cancel, tx),
    )
    .await
    .expect("download timed out")
    .expect("download failed");

    progress_drain.await.unwrap();

    // Verify final file
    assert!(res.exists(), "final file must exist at destination");
    let downloaded_bytes = fs::read(&res).unwrap();
    assert_eq!(
        downloaded_bytes.len(),
        payload.len(),
        "final file length must match exactly"
    );
    assert_eq!(
        downloaded_bytes, payload,
        "file bytes must match payload exactly"
    );

    // Verify no intermediate .part files ever remained or were created
    let job_dir = parts_dir.join("job_pos_1");
    if job_dir.exists() {
        for entry in fs::read_dir(&job_dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(
                !name.ends_with(".part"),
                "found unexpected intermediate .part file: {}",
                name
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
}
