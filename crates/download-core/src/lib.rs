//! DownloadForge Core: Multi-connection dynamic segment orchestrator and state engine.

pub mod dynamic_chunker;
pub mod engine;
pub mod segment;
pub mod state;

pub use dynamic_chunker::DynamicChunker;
pub use engine::DownloadEngine;
pub use segment::Segment;
pub use state::DownloadStatus;
