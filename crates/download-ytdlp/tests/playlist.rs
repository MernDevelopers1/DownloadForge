//! P12F-1: playlist parsing, flattening, bounds, and quality rule.

use download_ytdlp::{parse, parse_playlist, select_quality_height, QualityError, YtdlpError};

const FLAT_PLAYLIST: &str = r#"{
    "_type": "playlist",
    "id": "PLtest123",
    "title": "Sample Ambient Playlist",
    "webpage_url": "https://www.youtube.com/playlist?list=PLtest123",
    "entries": [
        {
            "_type": "url",
            "id": "vid001",
            "title": "Track One",
            "url": "https://www.youtube.com/watch?v=vid001",
            "duration": 182.5
        },
        {
            "_type": "url",
            "id": "vid002",
            "title": "Track Two",
            "url": "https://www.youtube.com/watch?v=vid002",
            "duration": 240.0
        }
    ]
}"#;

const NESTED_PLAYLIST: &str = r#"{
    "_type": "playlist",
    "id": "PLnested",
    "title": "Multi Disc Album",
    "entries": [
        {
            "_type": "url",
            "id": "disc1_01",
            "title": "Disc 1 Track 1",
            "url": "https://example.com/d1t1",
            "duration": 120.0
        },
        {
            "_type": "playlist",
            "id": "disc2",
            "title": "Disc 2 Sub-playlist",
            "entries": [
                {
                    "_type": "url",
                    "id": "disc2_01",
                    "title": "Disc 2 Track 1",
                    "url": "https://example.com/d2t1",
                    "duration": 200.0
                },
                {
                    "_type": "url",
                    "id": "disc2_02",
                    "title": "Disc 2 Track 2",
                    "url": "https://example.com/d2t2",
                    "duration": 210.0
                }
            ]
        }
    ]
}"#;

const UNAVAILABLE_PLAYLIST: &str = r#"{
    "_type": "playlist",
    "id": "PLunavail",
    "title": "Playlist with missing tracks",
    "entries": [
        {
            "_type": "url",
            "id": "avail01",
            "title": "Available Video",
            "url": "https://example.com/avail01",
            "duration": 150.0
        },
        {
            "_type": "url",
            "id": "priv02",
            "title": "[Private video]",
            "url": "https://example.com/priv02",
            "availability": "private"
        },
        {
            "_type": "url",
            "id": "del03",
            "title": "[Deleted video]",
            "url": "https://example.com/del03"
        }
    ]
}"#;

#[test]
fn parse_flat_playlist_extracts_metadata_and_entries() {
    let p = parse_playlist(FLAT_PLAYLIST, 5000).expect("flat playlist should parse");
    assert_eq!(p.id, "PLtest123");
    assert_eq!(p.title, "Sample Ambient Playlist");
    assert_eq!(p.entries.len(), 2);
    assert_eq!(p.entries[0].id, "vid001");
    assert_eq!(p.entries[0].title, "Track One");
    assert_eq!(p.entries[0].duration, Some(182.5));
    assert!(p.entries[0].unavailable_reason.is_none());

    assert_eq!(p.entries[1].id, "vid002");
    assert_eq!(p.entries[1].title, "Track Two");
    assert_eq!(p.entries[1].duration, Some(240.0));
    assert!(p.entries[1].unavailable_reason.is_none());
}

#[test]
fn nested_playlists_are_flattened() {
    let p = parse_playlist(NESTED_PLAYLIST, 5000).expect("nested playlist should flatten");
    assert_eq!(p.title, "Multi Disc Album");
    assert_eq!(p.entries.len(), 3);
    assert_eq!(p.entries[0].id, "disc1_01");
    assert_eq!(p.entries[1].id, "disc2_01");
    assert_eq!(p.entries[2].id, "disc2_02");
}

#[test]
fn unavailable_entries_are_retained_with_reason() {
    let p = parse_playlist(UNAVAILABLE_PLAYLIST, 5000).expect("unavailable entries should parse");
    assert_eq!(p.entries.len(), 3);
    assert!(p.entries[0].unavailable_reason.is_none());

    assert!(p.entries[1].unavailable_reason.is_some());
    let r1 = p.entries[1].unavailable_reason.as_deref().unwrap();
    assert!(r1.to_lowercase().contains("private"));

    assert!(p.entries[2].unavailable_reason.is_some());
    let r2 = p.entries[2].unavailable_reason.as_deref().unwrap();
    assert!(r2.to_lowercase().contains("deleted"));
}

#[test]
fn playlist_entries_exceeding_bound_are_refused() {
    // If bound is 2 and playlist has 3 entries, it must be refused
    let err = parse_playlist(UNAVAILABLE_PLAYLIST, 2).expect_err("should refuse when > limit");
    match err {
        YtdlpError::Failed(msg) => {
            assert!(msg.contains("exceeds limit") || msg.contains("5000") || msg.contains("limit"));
        }
        other => panic!("expected YtdlpError::Failed, got {other:?}"),
    }
}

#[test]
fn parse_refuses_playlist_json_instead_of_silently_picking_first_entry() {
    let json_with_entry = r#"{
        "_type": "playlist",
        "title": "Single In Playlist",
        "entries": [
            {
                "title": "Single Video",
                "ext": "mp4",
                "url": "https://video.example/file.mp4"
            }
        ]
    }"#;
    let err = parse(json_with_entry).expect_err("parse must refuse playlist type");
    match err {
        YtdlpError::Failed(msg) => {
            assert!(msg.contains("several items"), "{msg}");
            assert!(
                !msg.contains("parse_playlist"),
                "no internal names shown to the user: {msg}"
            );
        }
        other => panic!("expected YtdlpError::Failed, got {other:?}"),
    }
}

#[test]
fn quality_rule_720p_selection() {
    // Quality rule: "720p" on entries offering {1080, 720, 480}, {480, 360} and {1080 only}
    // gives 720, 480 and "Skipped: no format ≤ 720p"
    assert_eq!(select_quality_height(&[1080, 720, 480], 720).unwrap(), 720);
    assert_eq!(select_quality_height(&[480, 360], 720).unwrap(), 480);
    let err = select_quality_height(&[1080], 720).expect_err("no format <= 720p");
    assert_eq!(
        err,
        QualityError::NoFormatMatching("Skipped: no format ≤ 720p".into())
    );
}
