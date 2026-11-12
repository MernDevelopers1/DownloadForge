//! Google Video SABR Protocol Buffers messages (prost encoding & decoding).

use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct FormatId {
    #[prost(int32, optional, tag = "1")]
    pub itag: Option<i32>,
    #[prost(uint64, optional, tag = "2")]
    pub last_modified: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub xtags: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TimeRange {
    #[prost(int64, optional, tag = "1")]
    pub start_ticks: Option<i64>,
    #[prost(int64, optional, tag = "2")]
    pub duration_ticks: Option<i64>,
    #[prost(int32, optional, tag = "3")]
    pub timescale: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct BufferedRange {
    #[prost(message, optional, tag = "1")]
    pub format_id: Option<FormatId>,
    #[prost(int64, optional, tag = "2")]
    pub start_time_ms: Option<i64>,
    #[prost(int64, optional, tag = "3")]
    pub duration_ms: Option<i64>,
    #[prost(int32, optional, tag = "4")]
    pub start_segment_index: Option<i32>,
    #[prost(int32, optional, tag = "5")]
    pub end_segment_index: Option<i32>,
    #[prost(message, optional, tag = "6")]
    pub time_range: Option<TimeRange>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VideoFormatCapability {
    #[prost(int32, optional, tag = "1")]
    pub video_codec: Option<i32>,
    #[prost(bool, optional, tag = "2")]
    pub efficient: Option<bool>,
    #[prost(int32, optional, tag = "3")]
    pub max_height: Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub max_width: Option<i32>,
    #[prost(int32, optional, tag = "11")]
    pub max_framerate: Option<i32>,
    #[prost(int32, optional, tag = "12")]
    pub max_bitrate_bps: Option<i32>,
    #[prost(bool, optional, tag = "15")]
    pub is_10_bit_supported: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AudioFormatCapability {
    #[prost(int32, optional, tag = "1")]
    pub audio_codec: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub num_channels: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub max_bitrate_bps: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct MediaCapabilities {
    #[prost(message, repeated, tag = "1")]
    pub video_format_capabilities: Vec<VideoFormatCapability>,
    #[prost(message, repeated, tag = "2")]
    pub audio_format_capabilities: Vec<AudioFormatCapability>,
    #[prost(int32, optional, tag = "5")]
    pub hdr_mode_bitmask: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ClientAbrState {
    #[prost(int64, optional, tag = "13")]
    pub time_since_last_manual_format_selection_ms: Option<i64>,
    #[prost(int32, optional, tag = "16")]
    pub last_manual_selected_resolution: Option<i32>,
    #[prost(int32, optional, tag = "21")]
    pub sticky_resolution: Option<i32>,
    #[prost(bool, optional, tag = "22")]
    pub client_viewport_is_flexible: Option<bool>,
    #[prost(int64, optional, tag = "23")]
    pub bandwidth_estimate: Option<i64>,
    #[prost(int64, optional, tag = "28")]
    pub player_time_ms: Option<i64>,
    #[prost(int64, optional, tag = "29")]
    pub time_since_last_seek: Option<i64>,
    #[prost(int32, optional, tag = "34")]
    pub visibility: Option<i32>,
    #[prost(int64, optional, tag = "36")]
    pub elapsed_wall_time_ms: Option<i64>,
    #[prost(message, optional, tag = "38")]
    pub media_capabilities: Option<MediaCapabilities>,
    #[prost(int64, optional, tag = "39")]
    pub time_since_last_action_ms: Option<i64>,
    #[prost(int32, optional, tag = "40")]
    pub enabled_track_types_bitfield: Option<i32>,
    #[prost(bool, optional, tag = "46")]
    pub drc_enabled: Option<bool>,
    #[prost(string, optional, tag = "69")]
    pub audio_track_id: Option<String>,
    #[prost(bool, optional, tag = "70")]
    pub enable_sabr_host_fallback: Option<bool>,
    #[prost(bool, optional, tag = "71")]
    pub enable_voice_boost: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ClientInfo {
    #[prost(string, optional, tag = "1")]
    pub hl: Option<String>,
    #[prost(string, optional, tag = "12")]
    pub device_make: Option<String>,
    #[prost(string, optional, tag = "13")]
    pub device_model: Option<String>,
    #[prost(int32, optional, tag = "16")]
    pub client_name: Option<i32>,
    #[prost(string, optional, tag = "17")]
    pub client_version: Option<String>,
    #[prost(string, optional, tag = "18")]
    pub os_name: Option<String>,
    #[prost(string, optional, tag = "19")]
    pub os_version: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SabrContext {
    #[prost(int32, optional, tag = "1")]
    pub r#type: Option<i32>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub value: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StreamerContext {
    #[prost(message, optional, tag = "1")]
    pub client_info: Option<ClientInfo>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub po_token: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub playback_cookie: Option<Vec<u8>>,
    #[prost(message, repeated, tag = "5")]
    pub sabr_contexts: Vec<SabrContext>,
    #[prost(int32, repeated, tag = "6")]
    pub unsent_sabr_contexts: Vec<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VideoPlaybackAbrRequest {
    #[prost(message, optional, tag = "1")]
    pub client_abr_state: Option<ClientAbrState>,
    #[prost(message, repeated, tag = "2")]
    pub initialization_format_ids: Vec<FormatId>,
    #[prost(message, repeated, tag = "3")]
    pub buffered_ranges: Vec<BufferedRange>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub video_playback_ustreamer_config: Option<Vec<u8>>,
    #[prost(message, repeated, tag = "16")]
    pub selected_audio_format_ids: Vec<FormatId>,
    #[prost(message, repeated, tag = "17")]
    pub selected_video_format_ids: Vec<FormatId>,
    #[prost(message, optional, tag = "19")]
    pub streamer_context: Option<StreamerContext>,
}

#[derive(Clone, PartialEq, Message)]
pub struct MediaHeader {
    #[prost(uint32, optional, tag = "1")]
    pub header_id: Option<u32>,
    #[prost(string, optional, tag = "2")]
    pub video_id: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub itag: Option<i32>,
    #[prost(uint64, optional, tag = "4")]
    pub lmt: Option<u64>,
    #[prost(string, optional, tag = "5")]
    pub xtags: Option<String>,
    #[prost(int64, optional, tag = "6")]
    pub segment_byte_range_start: Option<i64>,
    #[prost(bool, optional, tag = "8")]
    pub is_initialization_segment: Option<bool>,
    #[prost(int32, optional, tag = "9")]
    pub segment_num: Option<i32>,
    #[prost(int64, optional, tag = "10")]
    pub bitrate_bps: Option<i64>,
    #[prost(int64, optional, tag = "11")]
    pub start_ms: Option<i64>,
    #[prost(int64, optional, tag = "12")]
    pub duration_ms: Option<i64>,
    #[prost(message, optional, tag = "13")]
    pub format_id: Option<FormatId>,
    #[prost(int64, optional, tag = "14")]
    pub segment_length_bytes: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FormatInitializationMetadata {
    #[prost(string, optional, tag = "1")]
    pub video_id: Option<String>,
    #[prost(message, optional, tag = "2")]
    pub format_id: Option<FormatId>,
    #[prost(int64, optional, tag = "3")]
    pub end_time_ms: Option<i64>,
    #[prost(int64, optional, tag = "4")]
    pub end_segment_num: Option<i64>,
    #[prost(string, optional, tag = "5")]
    pub mime_type: Option<String>,
    #[prost(int64, optional, tag = "9")]
    pub end_time_ticks: Option<i64>,
    #[prost(int64, optional, tag = "10")]
    pub end_time_timescale: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SabrError {
    #[prost(string, optional, tag = "1")]
    pub r#type: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub code: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SabrRedirect {
    #[prost(string, optional, tag = "1")]
    pub url: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct NextRequestPolicy {
    #[prost(int32, optional, tag = "1")]
    pub target_audio_readahead_ms: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub target_video_readahead_ms: Option<i32>,
    #[prost(bytes = "vec", optional, tag = "7")]
    pub playback_cookie: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SabrContextUpdate {
    #[prost(int32, optional, tag = "1")]
    pub r#type: Option<i32>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub value: Option<Vec<u8>>,
}

/// UMP part 58: whether the stream needs attestation (1 ok, 2 pending, 3 required).
#[derive(Clone, PartialEq, Message)]
pub struct StreamProtectionStatus {
    #[prost(int32, optional, tag = "1")]
    pub status: Option<i32>,
}
