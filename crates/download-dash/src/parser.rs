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
    Mpd,
    Period,
    Adaptation,
    Rep,
}

/// The BaseURL chain (MPD > Period > AdaptationSet > Representation) applied to `root`.
fn effective_base(root: &Url, chain: &[&Option<String>]) -> Url {
    let mut base = root.clone();
    for b in chain.iter().filter_map(|b| b.as_deref()) {
        if let Ok(u) = base.join(b.trim()) {
            base = u;
        }
    }
    base
}

/// A Representation's SegmentTemplate inherits what it leaves out from its AdaptationSet's.
fn merge_template(
    rep: SegmentTemplateInfo,
    adapt: &Option<SegmentTemplateInfo>,
) -> SegmentTemplateInfo {
    let Some(a) = adapt else { return rep };
    SegmentTemplateInfo {
        media: rep.media.or_else(|| a.media.clone()),
        initialization: rep.initialization.or_else(|| a.initialization.clone()),
        duration: rep.duration.or(a.duration),
        timeline: if rep.timeline.is_empty() {
            a.timeline.clone()
        } else {
            rep.timeline
        },
        ..rep
    }
}

/// Parses an MPD XML document.
pub fn parse_mpd(xml_str: &str, base_url: &str) -> Result<DashManifest, String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let base = Url::parse(base_url).map_err(|e| format!("Invalid base URL: {}", e))?;
    let mut reader = Reader::from_str(xml_str);
    let mut base_text = String::new();

    let mut video_representations = Vec::new();
    let mut audio_representations = Vec::new();

    let mut current_adapt_set_kind: Option<TrackKind> = None;
    let mut current_adapt_mime: Option<String> = None;
    let mut current_adapt_template: Option<SegmentTemplateInfo> = None;
    let mut current_adapt_base_url: Option<String> = None;
    let mut mpd_base_url: Option<String> = None;
    let mut period_base_url: Option<String> = None;
    let mut in_period = false;
    let mut in_adapt = false;
    let mut periods = 0usize;
    // Subtitle/text AdaptationSets are not audio: skipped (they used to be muxed as audio).
    let mut current_adapt_is_text = false;

    let mut current_rep: Option<RepBuilder> = None;
    let mut current_text_target: Option<TextTarget> = None;
    let mut current_template: Option<SegmentTemplateInfo> = None;

    let mut buf = Vec::new();
    // Presentation length (MPD@mediaPresentationDuration, or Period@duration), needed to know how
    // many segments a duration-based SegmentTemplate has.
    let presentation_secs = std::cell::Cell::new(None::<f64>);
    let template_error = std::cell::RefCell::new(None::<String>);

    // `base` is the effective BaseURL of the Representation's parents; SegmentURL and
    // Initialization URLs were kept as written and are resolved here.
    let finish_representation = |mut rep: RepBuilder,
                                 parent_base: &Url,
                                 adapt_template: &Option<SegmentTemplateInfo>,
                                 v_reps: &mut Vec<Representation>,
                                 a_reps: &mut Vec<Representation>| {
        let base = effective_base(parent_base, &[&rep.base_url]);
        for seg in rep.segments.iter_mut() {
            seg.url = resolve_url(&base, &seg.url);
        }
        if let Some(init) = rep.init_segment.as_mut() {
            init.url = resolve_url(&base, &init.url);
        }
        let tmpl = match rep.template.clone() {
            Some(t) => Some(merge_template(t, adapt_template)),
            None => adapt_template.clone(),
        };
        if rep.segments.is_empty() {
            if let Some(ref t) = tmpl {
                if let Err(e) = expand_template(&base, &mut rep, t, presentation_secs.get()) {
                    template_error.borrow_mut().get_or_insert(e);
                }
            } else if rep.base_url.is_some() {
                // SegmentBase / a single file: the file already starts with its init bytes, so
                // they are not fetched (and written) a second time.
                rep.init_segment = None;
                rep.segments.push(SegmentRef {
                    url: base.to_string(),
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
                    "MPD" => {
                        if let Some(d) = attrs.get("mediaPresentationDuration") {
                            presentation_secs.set(iso8601_secs(d));
                        }
                    }
                    "Period" => {
                        periods += 1;
                        in_period = true;
                        if let Some(d) = attrs.get("duration").and_then(|d| iso8601_secs(d)) {
                            presentation_secs.set(Some(d));
                        }
                    }
                    "AdaptationSet" => {
                        in_adapt = true;
                        let mime = attrs.get("mimeType").cloned();
                        let content_type = attrs.get("contentType").cloned();
                        current_adapt_is_text = content_type.as_deref() == Some("text")
                            || mime.as_deref().is_some_and(|m| {
                                m.starts_with("text/") || m.contains("ttml") || m.contains("vtt")
                            });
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
                        base_text.clear();
                        current_text_target = Some(if current_rep.is_some() {
                            TextTarget::Rep
                        } else if in_adapt {
                            TextTarget::Adaptation
                        } else if in_period {
                            TextTarget::Period
                        } else {
                            TextTarget::Mpd
                        });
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
                        if !current_adapt_is_text {
                            let parent = effective_base(
                                &base,
                                &[&mpd_base_url, &period_base_url, &current_adapt_base_url],
                            );
                            finish_representation(
                                rep,
                                &parent,
                                &current_adapt_template,
                                &mut video_representations,
                                &mut audio_representations,
                            );
                        }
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
                                let _ = init_url; // resolved against the rep's BaseURL later
                                rep.init_segment = Some(SegmentRef {
                                    url: String::new(),
                                    range_start: start,
                                    range_end: end,
                                });
                            }
                        } else if let Some(source) = attrs.get("sourceURL") {
                            if let Some(ref mut rep) = current_rep {
                                rep.init_segment = Some(SegmentRef {
                                    url: source.clone(),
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
                                    url: media.clone(),
                                    range_start: start,
                                    range_end: end,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) if current_text_target.is_some() => {
                base_text.push_str(&e.xml10_content().map_err(|err| err.to_string())?);
            }
            Ok(Event::CData(ref e)) if current_text_target.is_some() => {
                base_text.push_str(&e.decode().map_err(|err| err.to_string())?);
            }
            Ok(Event::GeneralRef(ref e)) if current_text_target.is_some() => {
                if let Some(ch) = e.resolve_char_ref().map_err(|err| err.to_string())? {
                    base_text.push(ch);
                } else {
                    let name = e.decode().map_err(|err| err.to_string())?;
                    base_text.push_str(
                        quick_xml::escape::resolve_xml_entity(&name)
                            .ok_or("Unknown XML entity in BaseURL")?,
                    );
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "BaseURL" => {
                        let text = base_text.trim().to_owned();
                        if let Some(target) =
                            current_text_target.take().filter(|_| !text.is_empty())
                        {
                            match target {
                                TextTarget::Mpd => mpd_base_url = Some(text),
                                TextTarget::Period => period_base_url = Some(text),
                                TextTarget::Adaptation => current_adapt_base_url = Some(text),
                                TextTarget::Rep => {
                                    if let Some(rep) = &mut current_rep {
                                        rep.base_url = Some(text);
                                    }
                                }
                            }
                        }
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
                        if let Some(rep) = current_rep.take().filter(|_| !current_adapt_is_text) {
                            let parent = effective_base(
                                &base,
                                &[&mpd_base_url, &period_base_url, &current_adapt_base_url],
                            );
                            finish_representation(
                                rep,
                                &parent,
                                &current_adapt_template,
                                &mut video_representations,
                                &mut audio_representations,
                            );
                        }
                    }
                    "Period" => {
                        in_period = false;
                        period_base_url = None;
                    }
                    "AdaptationSet" => {
                        in_adapt = false;
                        current_adapt_is_text = false;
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

    if periods > 1 {
        // Joining periods is not implemented; one period alone would be a silently short file.
        return Err(format!(
            "this MPD has {periods} periods; multi-period streams are not supported yet"
        ));
    }
    if let Some(e) = template_error.into_inner() {
        return Err(e);
    }
    Ok(DashManifest {
        min_buffer_time: None,
        media_presentation_duration: presentation_secs.get().map(|s| format!("PT{s}S")),
        video_representations,
        audio_representations,
    })
}

/// Seconds in an ISO 8601 duration as used by DASH (`PnDTnHnMnS`; years/months are refused).
fn iso8601_secs(s: &str) -> Option<f64> {
    let rest = s.trim().strip_prefix('P')?;
    let (days, time) = match rest.split_once('T') {
        Some((d, t)) => (d, t),
        None => (rest, ""),
    };
    let mut total = 0.0;
    let mut num = String::new();
    for c in days.chars() {
        match c {
            'D' => total += num.parse::<f64>().ok()? * 86400.0,
            'W' => total += num.parse::<f64>().ok()? * 604800.0,
            c if c.is_ascii_digit() || c == '.' => {
                num.push(c);
                continue;
            }
            _ => return None,
        }
        num.clear();
    }
    if !num.is_empty() {
        return None;
    }
    for c in time.chars() {
        match c {
            'H' => total += num.parse::<f64>().ok()? * 3600.0,
            'M' => total += num.parse::<f64>().ok()? * 60.0,
            'S' => total += num.parse::<f64>().ok()?,
            c if c.is_ascii_digit() || c == '.' => {
                num.push(c);
                continue;
            }
            _ => return None,
        }
        num.clear();
    }
    num.is_empty().then_some(total)
}

fn expand_template(
    base: &Url,
    rep: &mut RepBuilder,
    tmpl: &SegmentTemplateInfo,
    presentation_secs: Option<f64>,
) -> Result<(), String> {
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

            let timescale = tmpl.timescale.max(1);
            for (i, entry) in tmpl.timeline.iter().enumerate() {
                if let Some(t) = entry.t {
                    current_time = t;
                }
                let count = if entry.r >= 0 {
                    entry.r + 1
                } else {
                    // r = -1: repeat until the next S@t, or the end of the period.
                    if entry.d == 0 {
                        return Err("SegmentTimeline entry with d=0".into());
                    }
                    let end = match tmpl.timeline.get(i + 1).and_then(|n| n.t) {
                        Some(t) => t,
                        None => {
                            let secs = presentation_secs.ok_or_else(|| {
                                "an open-ended SegmentTimeline needs the presentation length"
                                    .to_string()
                            })?;
                            (secs * timescale as f64).round() as u64
                        }
                    };
                    let n = end.saturating_sub(current_time).div_ceil(entry.d);
                    if n == 0 || n > 1_000_000 {
                        return Err(format!("implausible segment count {n}"));
                    }
                    n as i64
                };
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
        } else if let Some(dur) = tmpl.duration.filter(|d| *d > 0) {
            // Every segment of the presentation; never a guess (a short count used to truncate
            // the video silently and still report it complete).
            let secs = presentation_secs.ok_or_else(|| {
                "the MPD gives no presentation length (live streams are not supported)".to_string()
            })?;
            let timescale = tmpl.timescale.max(1) as f64;
            let count = (secs * timescale / dur as f64).ceil() as u64;
            if count == 0 || count > 1_000_000 {
                return Err(format!("implausible segment count {count}"));
            }
            for num in tmpl.start_number..(tmpl.start_number + count) {
                let replaced = replace_identifiers(media_pattern, &rep.id, rep.bandwidth, num, 0);
                rep.segments.push(SegmentRef {
                    url: resolve_url(base, &replaced),
                    range_start: None,
                    range_end: None,
                });
            }
        }
    }
    Ok(())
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
        // The closing `$` comes after the opening one (searching from `start` found the opener).
        if let Some(end) = result[start + 1..].find('$').map(|e| e + 1) {
            let full_spec = result[start..start + end + 1].to_string();
            let full_spec = full_spec.as_str();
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
            .normalized_value(quick_xml::XmlVersion::default())
            .map_err(|err| err.to_string())?
            .to_string();
        map.insert(key, val);
    }
    Ok(map)
}

#[cfg(test)]
mod review_tests {
    use super::*;

    fn mpd(duration_attr: &str, template: &str) -> String {
        format!(
            r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" {duration_attr}><Period>
<AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1" width="1" height="1">{template}</Representation></AdaptationSet>
</Period></MPD>"#
        )
    }

    /// A duration-based SegmentTemplate covers the whole presentation, not 10 segments.
    #[test]
    fn duration_templates_cover_the_whole_presentation() {
        let m = parse_mpd(
            &mpd(r#"mediaPresentationDuration="PT1M1.5S""#, r#"<SegmentTemplate media="s$Number$.m4s" startNumber="1" duration="2000" timescale="1000"/>"#),
            "http://h/x.mpd",
        )
        .unwrap();
        let segs = &m.video_representations[0].segments;
        assert_eq!(segs.len(), 31); // ceil(61.5 / 2)
        assert!(segs[0].url.ends_with("/s1.m4s") && segs[30].url.ends_with("/s31.m4s"));
        let m = parse_mpd(
            &mpd(
                r#"mediaPresentationDuration="PT2H""#,
                r#"<SegmentTemplate media="s$Number$.m4s" duration="4"/>"#,
            ),
            "http://h/x.mpd",
        )
        .unwrap();
        assert_eq!(m.video_representations[0].segments.len(), 1800);
    }

    /// Without a known length (live/unbounded), refusing beats guessing and truncating.
    #[test]
    fn unknown_length_is_refused() {
        assert!(parse_mpd(
            &mpd(
                "",
                r#"<SegmentTemplate media="s$Number$.m4s" duration="2"/>"#
            ),
            "http://h/x.mpd"
        )
        .is_err());
    }

    /// `$Number%05d$` used to panic (slice 8..0).
    #[test]
    fn padded_numbers_are_formatted() {
        assert_eq!(
            replace_identifiers("seg-$Number%05d$.m4s", "v", 1, 42, 0),
            "seg-00042.m4s"
        );
        assert_eq!(
            replace_identifiers(
                "$RepresentationID$/$Number%03d$-$Time$.m4s",
                "v1",
                1,
                7,
                900
            ),
            "v1/007-900.m4s"
        );
    }

    #[test]
    fn iso8601_durations_parse() {
        assert_eq!(iso8601_secs("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(iso8601_secs("P1DT1S"), Some(86401.0));
        assert_eq!(iso8601_secs("PT0S"), Some(0.0));
        assert_eq!(iso8601_secs("1H"), None);
    }

    // ---- Phase 7 independent review: each failed before its fix. ----

    #[test]
    fn base_url_preserves_split_query_and_entity_references() {
        let xml = r#"<MPD type="static" mediaPresentationDuration="PT4S"><Period>
        <AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1">
        <BaseURL> movie.mp4?a=1&amp;b=&#50;<![CDATA[&c=3]]> </BaseURL>
        </Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_mpd(xml, "https://example.test/x.mpd").unwrap();
        assert_eq!(
            m.video_representations[0].segments[0].url,
            "https://example.test/movie.mp4?a=1&b=2&c=3"
        );
        assert!(parse_mpd(
            &xml.replace("&amp;", "&unknown;"),
            "https://example.test/x.mpd"
        )
        .is_err());
    }

    /// BaseURL at every level (MPD > Period > AdaptationSet > Representation) applies to
    /// template, SegmentList and init URLs (they resolved against the MPD URL).
    #[test]
    fn base_urls_chain_through_every_level() {
        let xml = r#"<MPD type="static" mediaPresentationDuration="PT4S"><BaseURL>https://cdn.example/root/</BaseURL><Period><BaseURL>p1/</BaseURL>
<AdaptationSet mimeType="video/mp4"><BaseURL>video/</BaseURL>
<SegmentTemplate media="s$Number$.m4s" initialization="init.mp4" duration="2"/>
<Representation id="v" bandwidth="1"><BaseURL>hd/</BaseURL></Representation></AdaptationSet>
<AdaptationSet mimeType="audio/mp4"><Representation id="a" bandwidth="1"><BaseURL>https://other.example/a/</BaseURL>
<SegmentList><Initialization sourceURL="ai.mp4"/><SegmentURL media="a1.m4s"/></SegmentList></Representation></AdaptationSet>
</Period></MPD>"#;
        let m = parse_mpd(xml, "https://origin.example/path/x.mpd").unwrap();
        let v = &m.video_representations[0];
        assert_eq!(
            v.segments[0].url,
            "https://cdn.example/root/p1/video/hd/s1.m4s"
        );
        assert_eq!(
            v.init_segment.as_ref().unwrap().url,
            "https://cdn.example/root/p1/video/hd/init.mp4"
        );
        let a = &m.audio_representations[0];
        assert_eq!(a.segments[0].url, "https://other.example/a/a1.m4s");
        assert_eq!(
            a.init_segment.as_ref().unwrap().url,
            "https://other.example/a/ai.mp4"
        );
    }

    /// `<S r="-1">` repeats to the next S@t or the end of the period (it gave one segment).
    #[test]
    fn open_ended_timeline_repeats_to_the_end() {
        let m = parse_mpd(
            &mpd(
                r#"mediaPresentationDuration="PT10S""#,
                r#"<SegmentTemplate media="s$Time$.m4s" timescale="1000"><SegmentTimeline><S t="0" d="2000" r="-1"/></SegmentTimeline></SegmentTemplate>"#,
            ),
            "http://h/x.mpd",
        )
        .unwrap();
        assert_eq!(m.video_representations[0].segments.len(), 5);
        let m = parse_mpd(
            &mpd(
                r#"mediaPresentationDuration="PT10S""#,
                r#"<SegmentTemplate media="s$Time$.m4s" timescale="1000"><SegmentTimeline><S t="0" d="1000" r="-1"/><S t="3000" d="1000"/></SegmentTimeline></SegmentTemplate>"#,
            ),
            "http://h/x.mpd",
        )
        .unwrap();
        let segs = &m.video_representations[0].segments;
        assert_eq!(segs.len(), 4);
        assert!(segs[3].url.ends_with("/s3000.m4s"));
    }

    /// SegmentBase (one file with an init range): the file is fetched once, without writing its
    /// init bytes twice.
    #[test]
    fn segment_base_files_are_not_prefixed_with_their_init_again() {
        let m = parse_mpd(
            &mpd(
                r#"mediaPresentationDuration="PT10S""#,
                r#"<BaseURL>v.mp4</BaseURL><SegmentBase indexRange="801-900"><Initialization range="0-800"/></SegmentBase>"#,
            ),
            "http://h/d/x.mpd",
        )
        .unwrap();
        let v = &m.video_representations[0];
        assert!(v.init_segment.is_none());
        assert_eq!(v.segments.len(), 1);
        assert_eq!(v.segments[0].url, "http://h/d/v.mp4");
    }

    /// A Representation's partial SegmentTemplate inherits `media` from its AdaptationSet.
    #[test]
    fn representation_templates_inherit_from_the_adaptation_set() {
        let xml = r#"<MPD type="static" mediaPresentationDuration="PT4S"><Period><AdaptationSet mimeType="video/mp4">
<SegmentTemplate media="s$Number$.m4s" duration="2"/>
<Representation id="v" bandwidth="1"><SegmentTemplate startNumber="0"/></Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_mpd(xml, "http://h/x.mpd").unwrap();
        let segs = &m.video_representations[0].segments;
        assert_eq!(segs.len(), 2);
        assert!(segs[0].url.ends_with("/s0.m4s"));
    }

    /// Multi-period MPDs are refused (one period alone was a silently short file); subtitle
    /// AdaptationSets are not taken for audio.
    #[test]
    fn multi_period_is_refused_and_text_tracks_are_not_audio() {
        let two = r#"<MPD type="static" mediaPresentationDuration="PT4S"><Period duration="PT2S"><AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1"><BaseURL>a.mp4</BaseURL></Representation></AdaptationSet></Period>
<Period duration="PT2S"><AdaptationSet mimeType="video/mp4"><Representation id="w" bandwidth="1"><BaseURL>b.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>"#;
        assert!(parse_mpd(two, "http://h/x.mpd")
            .unwrap_err()
            .contains("periods"));
        let subs = r#"<MPD type="static" mediaPresentationDuration="PT4S"><Period><AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1"><BaseURL>a.mp4</BaseURL></Representation></AdaptationSet>
<AdaptationSet contentType="text" mimeType="text/vtt"><Representation id="en" bandwidth="1"><BaseURL>en.vtt</BaseURL></Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_mpd(subs, "http://h/x.mpd").unwrap();
        assert!(m.audio_representations.is_empty());
    }
}
