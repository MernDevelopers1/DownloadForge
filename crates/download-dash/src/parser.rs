use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentRef {
    pub url: String,
    pub range_start: Option<u64>,
    pub range_end: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Representation {
    pub id: String,
    pub kind: TrackKind,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mime_type: String,
    pub codecs: Option<String>,
    pub init_segment: Option<SegmentRef>,
    pub segments: Vec<SegmentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashManifest {
    pub min_buffer_time: Option<String>,
    pub media_presentation_duration: Option<String>,
    pub video_representations: Vec<Representation>,
    pub audio_representations: Vec<Representation>,
}

pub struct RepBuilder {
    pub id: String,
    pub kind: TrackKind,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mime_type: String,
    pub codecs: Option<String>,
    pub base_url: Option<String>,
    pub template: Option<SegmentTemplateInfo>,
    pub init_segment: Option<SegmentRef>,
    pub segments: Vec<SegmentRef>,
}

#[derive(Clone, Default)]
pub struct SegmentTemplateInfo {
    pub timescale: u64,
    pub media: Option<String>,
    pub initialization: Option<String>,
    pub duration: Option<u64>,
    pub start_number: u64,
    pub timeline: Vec<TimelineEntry>,
}

#[derive(Clone)]
pub struct TimelineEntry {
    pub t: Option<u64>,
    pub d: u64,
    pub r: i64,
}

enum TextTarget {
    AdaptationBaseUrl,
    RepBaseUrl,
}

/// Parses an MPD XML document.
pub fn parse_mpd(xml_str: &str, base_url: &str) -> Result<DashManifest, String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let base = Url::parse(base_url).map_err(|e| format!("Invalid base URL: {}", e))?;
    let mut reader = Reader::from_str(xml_str);
    reader.config_mut().trim_text(true);

    let mut video_representations = Vec::new();
    let mut audio_representations = Vec::new();

    let mut current_adapt_set_kind: Option<TrackKind> = None;
    let mut current_adapt_mime: Option<String> = None;
    let mut current_adapt_template: Option<SegmentTemplateInfo> = None;
    let mut current_adapt_base_url: Option<String> = None;

    let mut current_rep: Option<RepBuilder> = None;
    let mut current_text_target: Option<TextTarget> = None;
    let mut current_template: Option<SegmentTemplateInfo> = None;

    let mut buf = Vec::new();

    let finish_representation = |mut rep: RepBuilder,
                                 adapt_template: &Option<SegmentTemplateInfo>,
                                 v_reps: &mut Vec<Representation>,
                                 a_reps: &mut Vec<Representation>| {
        let tmpl = rep.template.clone().or_else(|| adapt_template.clone());
        if rep.segments.is_empty() {
            if let Some(ref t) = tmpl {
                expand_template(&base, &mut rep, t);
            } else if let Some(ref single_url) = rep.base_url {
                let resolved = resolve_url(&base, single_url);
                rep.segments.push(SegmentRef {
                    url: resolved,
                    range_start: None,
                    range_end: None,
                });
            }
        }

        let final_rep = Representation {
            id: rep.id,
            kind: rep.kind,
            bandwidth: rep.bandwidth,
            width: rep.width,
            height: rep.height,
            mime_type: rep.mime_type,
            codecs: rep.codecs,
            init_segment: rep.init_segment,
            segments: rep.segments,
        };

        if final_rep.kind == TrackKind::Video {
            v_reps.push(final_rep);
        } else {
            a_reps.push(final_rep);
        }
    };

    loop {
        let event = reader.read_event_into(&mut buf);
        match event {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = parse_attrs(e)?;

                match name.as_str() {
                    "AdaptationSet" => {
                        let mime = attrs.get("mimeType").cloned();
                        let content_type = attrs.get("contentType").cloned();
                        current_adapt_mime = mime.clone();
                        if let Some(ref ct) = content_type {
                            if ct.starts_with("video") {
                                current_adapt_set_kind = Some(TrackKind::Video);
                            } else if ct.starts_with("audio") {
                                current_adapt_set_kind = Some(TrackKind::Audio);
                            }
                        } else if let Some(ref m) = mime {
                            if m.starts_with("video") {
                                current_adapt_set_kind = Some(TrackKind::Video);
                            } else if m.starts_with("audio") {
                                current_adapt_set_kind = Some(TrackKind::Audio);
                            }
                        }
                    }
                    "Representation" => {
                        let id = attrs
                            .get("id")
                            .cloned()
                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                        let bandwidth = attrs
                            .get("bandwidth")
                            .and_then(|b| b.parse().ok())
                            .unwrap_or(0);
                        let width = attrs.get("width").and_then(|w| w.parse().ok());
                        let height = attrs.get("height").and_then(|h| h.parse().ok());
                        let mime = attrs
                            .get("mimeType")
                            .cloned()
                            .or_else(|| current_adapt_mime.clone())
                            .unwrap_or_default();
                        let codecs = attrs.get("codecs").cloned();

                        let kind = if let Some(k) = current_adapt_set_kind {
                            k
                        } else if mime.starts_with("video") || width.is_some() || height.is_some() {
                            TrackKind::Video
                        } else {
                            TrackKind::Audio
                        };

                        current_rep = Some(RepBuilder {
                            id,
                            kind,
                            bandwidth,
                            width,
                            height,
                            mime_type: mime,
                            codecs,
                            base_url: None,
                            template: current_adapt_template.clone(),
                            init_segment: None,
                            segments: Vec::new(),
                        });
                    }
                    "SegmentTemplate" => {
                        let timescale = attrs
                            .get("timescale")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        let media = attrs.get("media").cloned();
                        let initialization = attrs.get("initialization").cloned();
                        let duration = attrs.get("duration").and_then(|v| v.parse().ok());
                        let start_number = attrs
                            .get("startNumber")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);

                        current_template = Some(SegmentTemplateInfo {
                            timescale,
                            media,
                            initialization,
                            duration,
                            start_number,
                            timeline: Vec::new(),
                        });
                    }
                    "BaseURL" => {
                        if current_rep.is_some() {
                            current_text_target = Some(TextTarget::RepBaseUrl);
                        } else {
                            current_text_target = Some(TextTarget::AdaptationBaseUrl);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = parse_attrs(e)?;

                match name.as_str() {
                    "Representation" => {
                        let id = attrs
                            .get("id")
                            .cloned()
                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                        let bandwidth = attrs
                            .get("bandwidth")
                            .and_then(|b| b.parse().ok())
                            .unwrap_or(0);
                        let width = attrs.get("width").and_then(|w| w.parse().ok());
                        let height = attrs.get("height").and_then(|h| h.parse().ok());
                        let mime = attrs
                            .get("mimeType")
                            .cloned()
                            .or_else(|| current_adapt_mime.clone())
                            .unwrap_or_default();
                        let codecs = attrs.get("codecs").cloned();

                        let kind = if let Some(k) = current_adapt_set_kind {
                            k
                        } else if mime.starts_with("video") || width.is_some() || height.is_some() {
                            TrackKind::Video
                        } else {
                            TrackKind::Audio
                        };

                        let rep = RepBuilder {
                            id,
                            kind,
                            bandwidth,
                            width,
                            height,
                            mime_type: mime,
                            codecs,
                            base_url: None,
                            template: current_adapt_template.clone(),
                            init_segment: None,
                            segments: Vec::new(),
                        };
                        finish_representation(
                            rep,
                            &current_adapt_template,
                            &mut video_representations,
                            &mut audio_representations,
                        );
                    }
                    "SegmentTemplate" => {
                        let timescale = attrs
                            .get("timescale")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        let media = attrs.get("media").cloned();
                        let initialization = attrs.get("initialization").cloned();
                        let duration = attrs.get("duration").and_then(|v| v.parse().ok());
                        let start_number = attrs
                            .get("startNumber")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);

                        let tmpl = SegmentTemplateInfo {
                            timescale,
                            media,
                            initialization,
                            duration,
                            start_number,
                            timeline: Vec::new(),
                        };
                        if let Some(ref mut rep) = current_rep {
                            rep.template = Some(tmpl);
                        } else {
                            current_adapt_template = Some(tmpl);
                        }
                    }
                    "S" => {
                        if let Some(ref mut tmpl) = current_template {
                            let t = attrs.get("t").and_then(|v| v.parse().ok());
                            let d = attrs.get("d").and_then(|v| v.parse().ok()).unwrap_or(0);
                            let r = attrs.get("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                            tmpl.timeline.push(TimelineEntry { t, d, r });
                        } else if let Some(ref mut tmpl) = current_adapt_template {
                            let t = attrs.get("t").and_then(|v| v.parse().ok());
                            let d = attrs.get("d").and_then(|v| v.parse().ok()).unwrap_or(0);
                            let r = attrs.get("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                            tmpl.timeline.push(TimelineEntry { t, d, r });
                        }
                    }
                    "Initialization" => {
                        if let Some(range_str) = attrs.get("range") {
                            let (start, end) = parse_byte_range(range_str);
                            if let Some(ref mut rep) = current_rep {
                                let init_url = rep
                                    .base_url
                                    .clone()
                                    .or_else(|| current_adapt_base_url.clone())
                                    .unwrap_or_default();
                                rep.init_segment = Some(SegmentRef {
                                    url: resolve_url(&base, &init_url),
                                    range_start: start,
                                    range_end: end,
                                });
                            }
                        } else if let Some(source) = attrs.get("sourceURL") {
                            if let Some(ref mut rep) = current_rep {
                                rep.init_segment = Some(SegmentRef {
                                    url: resolve_url(&base, source),
                                    range_start: None,
                                    range_end: None,
                                });
                            }
                        }
                    }
                    "SegmentURL" => {
                        if let Some(media) = attrs.get("media") {
                            let (start, end) = attrs
                                .get("mediaRange")
                                .map(|r| parse_byte_range(r))
                                .unwrap_or((None, None));
                            if let Some(ref mut rep) = current_rep {
                                rep.segments.push(SegmentRef {
                                    url: resolve_url(&base, media),
                                    range_start: start,
                                    range_end: end,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                let text = e.unescape().map_err(|err| err.to_string())?.to_string();
                if let Some(ref target) = current_text_target {
                    match target {
                        TextTarget::AdaptationBaseUrl => {
                            current_adapt_base_url = Some(text);
                        }
                        TextTarget::RepBaseUrl => {
                            if let Some(ref mut rep) = current_rep {
                                rep.base_url = Some(text);
                            }
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "BaseURL" => {
                        current_text_target = None;
                    }
                    "SegmentTemplate" => {
                        if let Some(tmpl) = current_template.take() {
                            if let Some(ref mut rep) = current_rep {
                                rep.template = Some(tmpl);
                            } else {
                                current_adapt_template = Some(tmpl);
                            }
                        }
                    }
                    "Representation" => {
                        if let Some(rep) = current_rep.take() {
                            finish_representation(
                                rep,
                                &current_adapt_template,
                                &mut video_representations,
                                &mut audio_representations,
                            );
                        }
                    }
                    "AdaptationSet" => {
                        current_adapt_set_kind = None;
                        current_adapt_mime = None;
                        current_adapt_template = None;
                        current_adapt_base_url = None;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Error parsing XML: {}", e)),
            _ => {}
        }
        buf.clear();
    }

    Ok(DashManifest {
        min_buffer_time: None,
        media_presentation_duration: None,
        video_representations,
        audio_representations,
    })
}

fn expand_template(base: &Url, rep: &mut RepBuilder, tmpl: &SegmentTemplateInfo) {
    if rep.init_segment.is_none() {
        if let Some(ref init_pattern) = tmpl.initialization {
            let replaced = replace_identifiers(init_pattern, &rep.id, rep.bandwidth, 0, 0);
            rep.init_segment = Some(SegmentRef {
                url: resolve_url(base, &replaced),
                range_start: None,
                range_end: None,
            });
        }
    }

    if let Some(ref media_pattern) = tmpl.media {
        if !tmpl.timeline.is_empty() {
            let mut current_time = 0u64;
            let mut seg_num = tmpl.start_number;

            for entry in &tmpl.timeline {
                if let Some(t) = entry.t {
                    current_time = t;
                }
                let count = if entry.r < 0 { 1 } else { entry.r + 1 };
                for _ in 0..count {
                    let replaced = replace_identifiers(
                        media_pattern,
                        &rep.id,
                        rep.bandwidth,
                        seg_num,
                        current_time,
                    );
                    rep.segments.push(SegmentRef {
                        url: resolve_url(base, &replaced),
                        range_start: None,
                        range_end: None,
                    });
                    current_time += entry.d;
                    seg_num += 1;
                }
            }
        } else if let Some(_dur) = tmpl.duration {
            for num in tmpl.start_number..(tmpl.start_number + 10) {
                let replaced = replace_identifiers(media_pattern, &rep.id, rep.bandwidth, num, 0);
                rep.segments.push(SegmentRef {
                    url: resolve_url(base, &replaced),
                    range_start: None,
                    range_end: None,
                });
            }
        }
    }
}

fn replace_identifiers(
    pattern: &str,
    representation_id: &str,
    bandwidth: u64,
    number: u64,
    time: u64,
) -> String {
    let mut result = pattern.to_string();
    result = result.replace("$RepresentationID$", representation_id);
    result = result.replace("$Bandwidth$", &bandwidth.to_string());
    result = result.replace("$Number$", &number.to_string());
    result = result.replace("$Time$", &time.to_string());
    if let Some(start) = result.find("$Number%") {
        if let Some(end) = result[start..].find('$') {
            let full_spec = &result[start..start + end + 1];
            let fmt_part = &full_spec[8..full_spec.len() - 1];
            if let Some(width_str) = fmt_part.strip_suffix('d') {
                if let Ok(width) = width_str.parse::<usize>() {
                    let formatted = format!("{:0width$}", number, width = width);
                    result = result.replace(full_spec, &formatted);
                }
            }
        }
    }
    result
}

fn parse_byte_range(r: &str) -> (Option<u64>, Option<u64>) {
    let parts: Vec<&str> = r.split('-').collect();
    if parts.len() == 2 {
        let start = parts[0].parse().ok();
        let end = parts[1].parse().ok();
        (start, end)
    } else {
        (None, None)
    }
}

fn resolve_url(base: &Url, relative: &str) -> String {
    if let Ok(abs) = Url::parse(relative) {
        abs.to_string()
    } else if let Ok(joined) = base.join(relative) {
        joined.to_string()
    } else {
        relative.to_string()
    }
}

fn parse_attrs(e: &quick_xml::events::BytesStart) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    for attr in e.attributes() {
        let a = attr.map_err(|err| err.to_string())?;
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let val = a
            .unescape_value()
            .map_err(|err| err.to_string())?
            .to_string();
        map.insert(key, val);
    }
    Ok(map)
}
