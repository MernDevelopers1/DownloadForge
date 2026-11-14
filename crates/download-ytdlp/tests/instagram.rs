//! P12F-2: Instagram photo, carousel, and photo+music tests.

use download_ytdlp::instagram::{
    extension_of, media_id, parse_media_info, shortcode, InstagramItemKind,
};

#[test]
fn shortcode_parsing_and_media_id() {
    assert_eq!(
        shortcode("https://www.instagram.com/p/De0d6zjze-2/?utm_source=ig_web_copy_link"),
        Some("De0d6zjze-2")
    );
    assert_eq!(
        shortcode("https://instagram.com/reel/DfCzywPB9gC"),
        Some("DfCzywPB9gC")
    );
    assert_eq!(
        shortcode("https://www.instagram.com/creator/p/Dfmz93XygN0/"),
        Some("Dfmz93XygN0")
    );
    assert_eq!(shortcode("https://m.instagram.com/tv/C1_x/"), Some("C1_x"));
    assert_eq!(shortcode("https://www.instagram.com/creator/"), None);
    assert_eq!(shortcode("https://evil.com/p/De0d6zjze-2/"), None);

    assert_eq!(media_id("De0d6zjze-2").unwrap(), "4013964752333959094");
    assert_eq!(media_id("A").unwrap(), "0");
    assert_eq!(media_id("_").unwrap(), "63");
}

#[test]
fn extension_and_cdn_format_detection() {
    assert_eq!(
        extension_of(
            "https://scontent.cdninstagram.com/v/t51/1_n.jpg?stp=dst-jpg",
            "bin"
        ),
        "jpg"
    );
    assert_eq!(
        extension_of(
            "https://scontent.cdninstagram.com/v/t51/1_n.heic?stp=dst-webp_s1080x1080",
            "jpg"
        ),
        "webp"
    );
    assert_eq!(
        extension_of("https://scontent.cdninstagram.com/v/t51/photo.png", "jpg"),
        "png"
    );
    assert_eq!(
        extension_of("https://scontent.cdninstagram.com/v/t51/noext", "jpg"),
        "jpg"
    );
}

#[test]
fn single_photo_parsing() {
    let json = r#"{
        "items": [{
            "code": "PHOTO123",
            "user": { "username": "alice" },
            "image_versions2": {
                "candidates": [
                    { "url": "https://scontent.cdninstagram.com/thumb.jpg?stp=dst-jpg", "width": 320, "height": 320 },
                    { "url": "https://scontent.cdninstagram.com/large.jpg?stp=dst-jpg", "width": 1080, "height": 1080 }
                ]
            }
        }]
    }"#;

    let post = parse_media_info(json, "PHOTO123").unwrap();
    assert_eq!(post.user, "alice");
    assert_eq!(post.shortcode, "PHOTO123");
    assert_eq!(post.items.len(), 1);
    assert_eq!(post.items[0].kind, InstagramItemKind::Photo);
    assert_eq!(post.items[0].filename, "alice_PHOTO123.jpg");
    assert_eq!(
        post.items[0].url,
        "https://scontent.cdninstagram.com/large.jpg?stp=dst-jpg"
    );
    assert_eq!(post.items[0].width, Some(1080));
    assert_eq!(post.items[0].height, Some(1080));
}

#[test]
fn carousel_of_4_items_parsing() {
    let json = r#"{
        "items": [{
            "code": "CAROUSEL4",
            "user": { "username": "bob" },
            "carousel_media": [
                {
                    "image_versions2": {
                        "candidates": [
                            { "url": "https://scontent.cdninstagram.com/p1.jpg?stp=dst-jpg", "width": 1080, "height": 1080 }
                        ]
                    }
                },
                {
                    "video_versions": [
                        { "url": "https://scontent.cdninstagram.com/v2.mp4", "width": 1080, "height": 1920 }
                    ]
                },
                {
                    "image_versions2": {
                        "candidates": [
                            { "url": "https://scontent.cdninstagram.com/p3.webp?stp=dst-webp", "width": 1080, "height": 1080 }
                        ]
                    }
                },
                {
                    "image_versions2": {
                        "candidates": [
                            { "url": "https://scontent.cdninstagram.com/p4.jpg?stp=dst-jpg", "width": 1080, "height": 1080 }
                        ]
                    }
                }
            ]
        }]
    }"#;

    let post = parse_media_info(json, "CAROUSEL4").unwrap();
    assert_eq!(post.user, "bob");
    assert_eq!(post.items.len(), 4);

    assert_eq!(post.items[0].filename, "001 - bob_CAROUSEL4.jpg");
    assert_eq!(post.items[0].kind, InstagramItemKind::Photo);

    assert_eq!(post.items[1].filename, "002 - bob_CAROUSEL4.mp4");
    assert_eq!(post.items[1].kind, InstagramItemKind::Video);

    assert_eq!(post.items[2].filename, "003 - bob_CAROUSEL4.webp");
    assert_eq!(post.items[2].kind, InstagramItemKind::Photo);

    assert_eq!(post.items[3].filename, "004 - bob_CAROUSEL4.jpg");
    assert_eq!(post.items[3].kind, InstagramItemKind::Photo);
}

#[test]
fn photo_with_music_parsing() {
    let json = r#"{
        "items": [{
            "code": "PHOTOMUSIC",
            "user": { "username": "claire" },
            "image_versions2": {
                "candidates": [
                    { "url": "https://scontent.cdninstagram.com/photo.jpg?stp=dst-jpg", "width": 1080, "height": 1350 }
                ]
            },
            "music_metadata": {
                "music_info": {
                    "music_asset_info": {
                        "title": "Summer Vibes",
                        "progressive_download_url": "https://scontent.cdninstagram.com/audio.m4a"
                    }
                }
            }
        }]
    }"#;

    let post = parse_media_info(json, "PHOTOMUSIC").unwrap();
    assert_eq!(post.items.len(), 2);
    assert_eq!(post.items[0].filename, "001 - claire_PHOTOMUSIC.jpg");
    assert_eq!(post.items[0].kind, InstagramItemKind::Photo);

    assert_eq!(
        post.items[1].filename,
        "002 - claire_PHOTOMUSIC - Audio.m4a"
    );
    assert_eq!(post.items[1].kind, InstagramItemKind::Audio);
    assert_eq!(
        post.items[1].url,
        "https://scontent.cdninstagram.com/audio.m4a"
    );
}

#[test]
fn single_video_parsing() {
    let json = r#"{
        "items": [{
            "code": "VIDEO123",
            "user": { "username": "dan" },
            "video_versions": [
                { "url": "https://scontent.cdninstagram.com/v_low.mp4", "width": 480, "height": 854 },
                { "url": "https://scontent.cdninstagram.com/v_high.mp4", "width": 1080, "height": 1920 }
            ]
        }]
    }"#;

    let post = parse_media_info(json, "VIDEO123").unwrap();
    assert_eq!(post.user, "dan");
    assert_eq!(post.shortcode, "VIDEO123");
    assert_eq!(post.items.len(), 1);
    assert_eq!(post.items[0].kind, InstagramItemKind::Video);
    assert_eq!(post.items[0].filename, "dan_VIDEO123.mp4");
    assert_eq!(
        post.items[0].url,
        "https://scontent.cdninstagram.com/v_high.mp4"
    );
    assert_eq!(post.items[0].width, Some(1080));
    assert_eq!(post.items[0].height, Some(1920));
}
