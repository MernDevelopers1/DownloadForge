//! Dynamic Chunk Segmentation Engine: IDM's core multi-connection acceleration algorithm.

use crate::segment::{Segment, DEFAULT_MIN_SPLIT_THRESHOLD};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicChunker {
    pub total_bytes: Option<u64>,
    pub max_connections: usize,
    pub min_split_threshold: u64,
    pub segments: Vec<Segment>,
}

impl DynamicChunker {
    /// Initializes dynamic chunker with initial segment distribution.
    pub fn new(total_bytes: Option<u64>, initial_connections: usize, max_connections: usize) -> Self {
        let max_conn = max_connections.max(1);
        let init_conn = initial_connections.clamp(1, max_conn);
        let min_split = DEFAULT_MIN_SPLIT_THRESHOLD;

        let mut segments = Vec::new();

        if let Some(total) = total_bytes {
            if total > 0 {
                // If total size is small, don't create more connections than 1 per 256KB
                let sensible_conn = ((total / (256 * 1024)) as usize).clamp(1, init_conn);
                let chunk_size = total / sensible_conn as u64;

                for i in 0..sensible_conn {
                    let start = i as u64 * chunk_size;
                    let end = if i == sensible_conn - 1 {
                        total - 1
                    } else {
                        (i as u64 + 1) * chunk_size - 1
                    };
                    segments.push(Segment::new(i, start, end));
                }
            } else {
                segments.push(Segment::new(0, 0, 0));
            }
        } else {
            // Streaming / unknown size: single unbound segment
            segments.push(Segment::new(0, 0, u64::MAX));
        }

        Self {
            total_bytes,
            max_connections: max_conn,
            min_split_threshold: min_split,
            segments,
        }
    }

    /// Finds the active segment with the largest remaining byte count and splits it.
    /// Returns the newly allocated Segment if splitting was possible.
    pub fn split_largest_active_segment(&mut self) -> Option<Segment> {
        if self.segments.len() >= self.max_connections {
            return None;
        }

        // Find candidate with largest remaining un-downloaded bytes
        let mut best_idx = None;
        let mut max_remaining = 0u64;

        for (idx, seg) in self.segments.iter().enumerate() {
            if seg.can_split(self.min_split_threshold) {
                let rem = seg.remaining_bytes();
                if rem > max_remaining {
                    max_remaining = rem;
                    best_idx = Some(idx);
                }
            }
        }

        if let Some(idx) = best_idx {
            let next_index = self.segments.len();
            if let Some(new_seg) = self.segments[idx].split(next_index) {
                let cloned = new_seg.clone();
                self.segments.push(new_seg);
                return Some(cloned);
            }
        }

        None
    }

    /// Updates progress for a specific segment.
    pub fn record_progress(&mut self, segment_index: usize, bytes_delta: u64) {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.index == segment_index) {
            seg.downloaded += bytes_delta;
            if seg.current_offset() > seg.end {
                seg.done = true;
            }
        }
    }

    /// Marks a segment as completely downloaded.
    pub fn mark_segment_done(&mut self, segment_index: usize) {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.index == segment_index) {
            seg.done = true;
        }
    }

    /// Returns the total bytes downloaded across all segments so far.
    pub fn total_downloaded(&self) -> u64 {
        self.segments.iter().map(|s| s.downloaded).sum()
    }

    /// Check if all segments have finished downloading.
    pub fn is_all_done(&self) -> bool {
        if let Some(total) = self.total_bytes {
            if total > 0 && self.total_downloaded() >= total {
                return true;
            }
        }
        !self.segments.is_empty() && self.segments.iter().all(|s| s.done || s.remaining_bytes() == 0)
    }

    /// Returns segment indices ordered strictly by their start byte offset.
    /// This is vital for stitching part files in exact consecutive sequence.
    pub fn ordered_segment_indices(&self) -> Vec<usize> {
        let mut sorted = self.segments.clone();
        sorted.sort_by_key(|s| s.start);
        sorted.into_iter().map(|s| s.index).collect()
    }

    /// Verifies that segments cover the complete byte range [0, total - 1] without gaps or overlaps.
    pub fn verify_integrity(&self) -> bool {
        if let Some(total) = self.total_bytes {
            if total == 0 {
                return true;
            }
            let mut sorted = self.segments.clone();
            sorted.sort_by_key(|s| s.start);

            if sorted.is_empty() || sorted[0].start != 0 {
                return false;
            }

            for window in sorted.windows(2) {
                let prev = &window[0];
                let next = &window[1];
                if prev.end + 1 != next.start {
                    return false; // Gap or overlap detected!
                }
            }

            let last = sorted.last().unwrap();
            last.end == total - 1
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_initial_segmentation_no_gaps() {
        // 10 MB file with 4 initial connections
        let total = 10 * 1024 * 1024;
        let chunker = DynamicChunker::new(Some(total), 4, 16);

        assert_eq!(chunker.segments.len(), 4);
        assert!(chunker.verify_integrity());

        // Verify total byte coverage
        let sum_bytes: u64 = chunker.segments.iter().map(|s| s.total_bytes()).sum();
        assert_eq!(sum_bytes, total);
    }

    #[test]
    fn test_dynamic_reallocation_under_load() {
        let total = 20 * 1024 * 1024; // 20 MB
        let mut chunker = DynamicChunker::new(Some(total), 2, 8);

        // Initially 2 segments
        assert_eq!(chunker.segments.len(), 2);
        assert!(chunker.verify_integrity());

        // Worker 0 finishes its 10MB chunk completely
        chunker.record_progress(0, 10 * 1024 * 1024);
        chunker.mark_segment_done(0);
        assert!(chunker.segments[0].done);

        // Worker 0 is now idle. It calls split_largest_active_segment()
        let new_seg = chunker.split_largest_active_segment();
        assert!(new_seg.is_some());
        let new_seg = new_seg.unwrap();
        assert_eq!(new_seg.index, 2);
        assert_eq!(new_seg.start, 15 * 1024 * 1024);
        assert_eq!(new_seg.end, total - 1);

        // There should now be 3 segments, and coverage must remain 100% gapless
        assert_eq!(chunker.segments.len(), 3);
        assert!(chunker.verify_integrity());

        // The ordered indices must reconstruct the file in exact sequential byte order
        let ordered = chunker.ordered_segment_indices();
        assert_eq!(ordered.len(), 3);

        // Segment 0: [0 .. 9.99MB]
        // Segment 1: [10MB .. 14.99MB] (halved)
        // Segment 2: [15MB .. 19.99MB] (new split)
        assert_eq!(ordered, vec![0, 1, 2]);

        // Total byte sum must still equal exactly 20MB
        let sum_bytes: u64 = chunker.segments.iter().map(|s| s.total_bytes()).sum();
        assert_eq!(sum_bytes, total);
    }
}
