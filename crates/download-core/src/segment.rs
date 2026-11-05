use serde::{Deserialize, Serialize};

/// Minimum remaining bytes required in a segment before it is eligible for dynamic re-splitting.
/// (Default 512 KB, ensures connection overhead does not exceed download gain).
pub const DEFAULT_MIN_SPLIT_THRESHOLD: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Segment {
    /// Unique index of this segment in the download job.
    pub index: usize,
    /// Absolute starting byte offset in the destination file (inclusive).
    pub start: u64,
    /// Absolute ending byte offset in the destination file (inclusive).
    pub end: u64,
    /// Number of bytes downloaded so far for this segment.
    pub downloaded: u64,
    /// Whether this segment has completely finished downloading.
    pub done: bool,
}

impl Segment {
    pub fn new(index: usize, start: u64, end: u64) -> Self {
        Self {
            index,
            start,
            end,
            downloaded: 0,
            done: false,
        }
    }

    /// Total expected byte length of this segment.
    pub fn total_bytes(&self) -> u64 {
        if self.end >= self.start {
            self.end - self.start + 1
        } else {
            0
        }
    }

    /// Current absolute byte offset in the file where the next byte will be written.
    pub fn current_offset(&self) -> u64 {
        self.start + self.downloaded
    }

    /// Remaining bytes left to download in this segment.
    pub fn remaining_bytes(&self) -> u64 {
        if self.done {
            0
        } else if self.is_open_ended() {
            // Unknown size: unbounded until the stream ends. (`u64::MAX - 0 + 1` used to wrap to
            // 0 in release builds, making an unknown-length job look already finished.)
            u64::MAX
        } else {
            let next_offset = self.current_offset();
            if next_offset > self.end {
                0
            } else {
                self.end - next_offset + 1
            }
        }
    }

    /// Check if this segment can be dynamically split.
    pub fn can_split(&self, min_split_bytes: u64) -> bool {
        // An open-ended segment (unknown size) has no meaningful midpoint.
        self.end != u64::MAX && !self.done && self.remaining_bytes() >= min_split_bytes * 2
    }

    /// Whether this segment's byte range is unbounded (unknown total size).
    pub fn is_open_ended(&self) -> bool {
        self.end == u64::MAX
    }

    /// Dynamically split this segment in half to spawn a new segment for an idle connection.
    /// Returns the newly created second-half Segment.
    pub fn split(&mut self, new_index: usize) -> Option<Segment> {
        let remaining = self.remaining_bytes();
        if remaining < 2 {
            return None;
        }

        let half = remaining / 2;
        let split_point = self.current_offset() + half;
        let original_end = self.end;

        // Truncate this segment's boundary to the byte immediately before split_point
        self.end = split_point - 1;

        // Create the new segment covering [split_point, original_end]
        Some(Segment {
            index: new_index,
            start: split_point,
            end: original_end,
            downloaded: 0,
            done: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_segment_creation_and_bounds() {
        let seg = Segment::new(0, 0, 999);
        assert_eq!(seg.total_bytes(), 1000);
        assert_eq!(seg.current_offset(), 0);
        assert_eq!(seg.remaining_bytes(), 1000);
        assert!(!seg.done);
    }

    #[test]
    fn test_segment_progress() {
        let mut seg = Segment::new(0, 100, 299);
        assert_eq!(seg.total_bytes(), 200);
        assert_eq!(seg.remaining_bytes(), 200);

        seg.downloaded += 50;
        assert_eq!(seg.current_offset(), 150);
        assert_eq!(seg.remaining_bytes(), 150);

        seg.downloaded = 200;
        seg.done = true;
        assert_eq!(seg.current_offset(), 300);
        assert_eq!(seg.remaining_bytes(), 0);
    }

    #[test]
    fn test_dynamic_split() {
        // Range 0 to 999 (1000 bytes total)
        let mut seg0 = Segment::new(0, 0, 999);
        // Download 200 bytes, offset is now 200, remaining is 800 bytes
        seg0.downloaded = 200;
        assert_eq!(seg0.remaining_bytes(), 800);

        // Split in half: half = 400. Split point = 200 + 400 = 600
        let seg1 = seg0.split(1).expect("Should split successfully");

        // seg0 should now end at 599. Remaining = 599 - 200 + 1 = 400 bytes
        assert_eq!(seg0.start, 0);
        assert_eq!(seg0.end, 599);
        assert_eq!(seg0.downloaded, 200);
        assert_eq!(seg0.remaining_bytes(), 400);

        // seg1 should cover [600, 999]. Total = 400 bytes
        assert_eq!(seg1.index, 1);
        assert_eq!(seg1.start, 600);
        assert_eq!(seg1.end, 999);
        assert_eq!(seg1.downloaded, 0);
        assert_eq!(seg1.remaining_bytes(), 400);

        // Verify no gaps: seg0.end (599) + 1 == seg1.start (600)
        assert_eq!(seg0.end + 1, seg1.start);
    }
}
