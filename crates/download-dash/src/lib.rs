//! `download-dash`: Native MPEG-DASH download engine.
//!
//! Parses Dynamic Adaptive Streaming over HTTP (.mpd) manifests,
//! resolves SegmentTemplate, SegmentList, and SegmentBase byte ranges,
//! downloads media representations in parallel, and muxes them via FFmpeg.

pub mod downloader;
pub mod mock;
pub mod parser;

pub use downloader::{DashDownloader, DashError, DashProgress};
pub use mock::MockDashServer;
pub use parser::{DashManifest, Representation, TrackKind};

