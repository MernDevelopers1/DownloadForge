//! Subprocess spawned by crash recovery integration tests.
//!
//! Downloads a test fixture into the specified data directory using JobStore persistence.
//! When killed via SIGKILL by the parent process, parts and SQLite records are left in
//! whatever state was reached, testing ungraceful crash recovery.

use download_core::engine::DownloadEngine;
use download_core::persist::JobStore;
use std::io::Write;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("Usage: crash_child <url> <data_dir> <filename> <connections>");
        std::process::exit(1);
    }

    let url = args[1].clone();
    let data_dir = PathBuf::from(&args[2]);
    let filename = args[3].clone();
    let connections: usize = args[4].parse().unwrap_or(4);

    let db_path = data_dir.join("downloads.db");
    let parts_dir = data_dir.join("parts");
    let dest_dir = data_dir.join("dest");
    std::fs::create_dir_all(&dest_dir)?;

    let store = JobStore::spawn(&db_path)?;
    let engine = DownloadEngine::new(&parts_dir)?.with_store(store.clone());

    let job = engine
        .prepare_job("crash-job", &url, &filename, dest_dir, connections)
        .await?;

    // Signal to parent that preparation is complete and download is initiating
    println!("READY");
    let _ = std::io::stdout().flush();

    let (tx, mut rx) = tokio::sync::mpsc::channel(100);
    let cancel = CancellationToken::new();

    tokio::spawn(async move {
        while let Some(_event) = rx.recv().await {
            // Drain progress events while downloading
        }
    });

    let _ = engine.start_download(&job.id, cancel, tx).await;

    Ok(())
}

