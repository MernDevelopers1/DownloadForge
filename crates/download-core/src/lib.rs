//! DownloadForge Core: Multi-connection dynamic segment orchestrator and state engine.

pub mod clock;
pub mod convert;
pub mod dynamic_chunker;
pub mod engine;
pub mod hooks;
pub mod host_limiter;
pub mod limiter;
pub mod logging;
pub mod muxer;
pub mod persist;
pub mod power;
pub mod retry;
pub mod scheduler;
pub mod segment;
pub mod state;

pub use clock::{Clock, SystemClock, TestClock};
pub use dynamic_chunker::DynamicChunker;
pub use engine::{
    DownloadEngine, DownloadJob, EngineConfig, EngineError, ProgressEvent, RecoveredJob,
};
pub use host_limiter::{server_host_key, HostLimiter};
pub use limiter::RateLimiter;
pub use logging::{init_logging, redact_url};
pub use muxer::{extract_audio_to_mp3, find_ffmpeg, mux_video_and_audio, MuxerError};
pub use power::{MockPowerExecutor, PowerAction, PowerError, PowerExecutor, SystemPowerExecutor};
pub use retry::RetryPolicy;
pub use scheduler::{
    NamedQueue, QueueScheduleConfig, QueueScheduler, ScheduleType, SchedulerTickEvent,
};
pub use segment::Segment;
pub use state::{transition, DownloadStatus, StateTransitionError};
pub mod wildcard;
pub use wildcard::{expand_wildcard, expand_wildcard_with_limit, WildcardError};
pub mod urllist;
pub use urllist::{export_csv, export_plain, parse_csv, parse_plain_or_lst, ImportedUrl};
pub mod spider;
pub use spider::{
    extract_html_links, parse_robots_disallow, DiscoveredFile, Spider, SpiderConfig, SpiderError,
};
