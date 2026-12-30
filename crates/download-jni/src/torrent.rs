//! One outbound-only session per mobile transfer. WorkManager owns its lifetime.
use super::{AndroidDownloadEngine, DownloadForgeError};
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions};
use std::{
    num::NonZeroU32,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default, uniffi::Record)]
pub struct TorrentProgress {
    pub downloaded: u64,
    pub total: u64,
    pub finished: bool,
    pub failed: bool,
}

#[derive(uniffi::Object)]
pub struct TorrentTransfer {
    state: Arc<Mutex<TorrentProgress>>,
    stop: CancellationToken,
}

#[uniffi::export]
impl TorrentTransfer {
    pub fn progress(&self) -> TorrentProgress {
        self.state.lock().unwrap().clone()
    }

    pub fn cancel(&self) {
        self.stop.cancel();
    }
}

impl Drop for TorrentTransfer {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

#[uniffi::export]
impl AndroidDownloadEngine {
    /// Accept only a manually confirmed public BTIH. Never use trackers, web
    /// seeds or peer addresses supplied by an arbitrary magnet link.
    pub fn start_public_magnet(
        &self,
        hash: String,
        directory: String,
        limit_kbps: u64,
    ) -> Result<Arc<TorrentTransfer>, DownloadForgeError> {
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(DownloadForgeError::UrlInvalid(
                "Expected a public BitTorrent v1 hash".into(),
            ));
        }
        let folder = PathBuf::from(directory);
        if !folder.is_absolute() || !folder.is_dir() || folder.is_symlink() {
            return Err(DownloadForgeError::PathInvalid(
                "Invalid torrent directory".into(),
            ));
        }
        let state = Arc::new(Mutex::new(TorrentProgress::default()));
        let stop = CancellationToken::new();
        let job = Arc::new(TorrentTransfer {
            state: state.clone(),
            stop: stop.clone(),
        });
        self.handle.spawn(async move {
            let success = run(folder, hash, limit_kbps, &state, stop, None).await;
            let mut progress = state.lock().unwrap();
            progress.failed = !success;
            progress.finished = true;
        });
        Ok(job)
    }
}

async fn run(
    folder: PathBuf,
    hash: String,
    limit: u64,
    state: &Mutex<TorrentProgress>,
    stop: CancellationToken,
    local_test_peer: Option<std::net::SocketAddr>,
) -> bool {
    let opts = SessionOptions {
        dht: local_test_peer
            .is_none()
            .then(|| librqbit::DhtSessionConfig {
                persistence: None,
                ..Default::default()
            }),
        listen: None,
        persistence: None,
        disable_local_service_discovery: true,
        disable_trackers: true,
        peer_limit: Some(32),
        ratelimits: librqbit::limits::LimitsConfig {
            download_bps: NonZeroU32::new(limit.saturating_mul(1024).min(u32::MAX as u64) as u32),
            ..Default::default()
        },
        ..Default::default()
    };
    let Ok(session) = Session::new_with_opts(folder.clone(), opts).await else {
        return false;
    };
    let transfer = async {
        let input = AddTorrent::Url(format!("magnet:?xt=urn:btih:{hash}").into());
        let options = AddTorrentOptions {
            output_folder: Some(folder.to_string_lossy().into_owned()),
            initial_peers: local_test_peer.map(|peer| vec![peer]),
            disable_trackers: true,
            overwrite: false,
            ..Default::default()
        };
        let Ok(Ok(AddTorrentResponse::Added(_, handle))) = tokio::time::timeout(
            Duration::from_secs(180),
            session.add_torrent(input, Some(options)),
        )
        .await
        else {
            return false;
        };
        let done = handle.wait_until_completed();
        tokio::pin!(done);
        loop {
            let stats = handle.stats();
            {
                let mut progress = state.lock().unwrap();
                progress.total = stats.total_bytes;
                progress.downloaded = stats.progress_bytes;
            }
            tokio::select! {
                result = &mut done => {
                    let stats = handle.stats();
                    let mut progress = state.lock().unwrap();
                    progress.total = stats.total_bytes;
                    progress.downloaded = stats.progress_bytes;
                    return result.is_ok() && stats.finished;
                }
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
        }
    };
    let ok = tokio::select! {
        _ = stop.cancelled() => false,
        ok = transfer => ok,
    };
    session.stop().await;
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn public_magnet_download_matches_the_local_seed() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let seed = root.join("seed");
        let out = root.join("out");
        std::fs::create_dir_all(&seed).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let bytes = download_testkit::fixture(256 * 1024);
        let file = seed.join("fixture.bin");
        std::fs::write(&file, &bytes).unwrap();
        let session = Session::new_with_opts(
            seed.clone(),
            SessionOptions {
                dht: None,
                listen: Some(librqbit::ListenerOptions {
                    listen_addr: "127.0.0.1:0".parse().unwrap(),
                    ..Default::default()
                }),
                disable_local_service_discovery: true,
                disable_trackers: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let created = librqbit::create_torrent(
            &file,
            librqbit::CreateTorrentOptions {
                piece_length: Some(16384),
                ..Default::default()
            },
            &librqbit::spawn_utils::BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let AddTorrentResponse::Added(_, handle) = session
            .add_torrent(
                AddTorrent::TorrentFileBytes(created.as_bytes().unwrap().to_vec().into()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(seed.to_string_lossy().into_owned()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
        else {
            panic!("local seed")
        };
        handle.wait_until_completed().await.unwrap();
        let state = Mutex::new(TorrentProgress::default());
        let peer = session.listen_addr().expect("local listener");
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            run(
                out.clone(),
                created.info_hash().as_string(),
                0,
                &state,
                CancellationToken::new(),
                Some(peer),
            ),
        )
        .await;
        session.stop().await;
        assert!(result.unwrap());
        assert_eq!(state.lock().unwrap().downloaded, bytes.len() as u64);
        assert_eq!(std::fs::read(out.join("fixture.bin")).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(root);
    }
}
