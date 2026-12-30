pub mod dxgi_win;
pub mod scaler;

use std::time::{Duration, Instant};

use classgrid_proto::media::FrameKind;
use xxhash_rust::xxh3::xxh3_64;

#[cfg(windows)]
pub use dxgi_win::dxgi_win::{switch_thread_to_active_input_desktop, CaptureOutcome, DxgiDuplicator};
pub use scaler::{compute_dirty_bounding_rect, downscale_bgra, extract_dirty_tile, DirtyRect};

/// Configuration for Variable Frame Rate (VFR) + Periodic IDR + Hybrid Sharp-Text Refine.
#[derive(Debug, Clone, Copy)]
pub struct BroadcastPipelineConfig {
    pub idr_interval: Duration,
    /// If screen remains static for this duration after motion, emit 1 lossless/sharp text refine tile.
    pub sharp_text_settle_delay: Duration,
    pub max_fps: u32,
}

impl Default for BroadcastPipelineConfig {
    fn default() -> Self {
        Self {
            idr_interval: Duration::from_millis(1500),
            sharp_text_settle_delay: Duration::from_millis(400),
            max_fps: 30,
        }
    }
}

/// Decision made for each capture tick to minimize bandwidth & CPU while guaranteeing
/// crisp code/text readability and rapid recovery (< 1.5s) from packet drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeDecision {
    /// Screen unchanged and already sharp -> emit 0 bytes (0% GPU/network load).
    SkipStatic,
    /// Emit an IDR Keyframe (periodic 1.5s or in response to coalesced PLI request).
    EmitIdrKeyframe,
    /// Emit a normal H.264/HEVC P-frame.
    EmitDeltaPFrame,
    /// Screen settled after motion -> emit 1 crisp lossless Sharp-Text refine frame.
    EmitSharpTextTile,
}

/// Stateful VFR & Hybrid Sharp-Text scheduler used by the Teacher Broadcast pipeline.
pub struct AdaptiveFrameScheduler {
    cfg: BroadcastPipelineConfig,
    last_frame_hash: Option<u64>,
    last_idr_at: Option<Instant>,
    last_motion_at: Option<Instant>,
    sharp_text_sent_for_current_static: bool,
    pending_pli_coalesce_since: Option<Instant>,
}

impl AdaptiveFrameScheduler {
    pub fn new(cfg: BroadcastPipelineConfig) -> Self {
        Self {
            cfg,
            last_frame_hash: None,
            last_idr_at: None,
            last_motion_at: None,
            sharp_text_sent_for_current_static: false,
            pending_pli_coalesce_since: None,
        }
    }

    /// Registers a PLI (Picture Loss Indication) from any of the 80 students.
    /// Multiple PLIs arriving within a 300ms window are coalesced into a single IDR Keyframe.
    pub fn register_pli(&mut self, now: Instant) {
        self.pending_pli_coalesce_since.get_or_insert(now);
    }

    /// Computes XXHash3-64 over a frame/thumbnail buffer to detect unchanged frames in nanoseconds.
    pub fn hash_frame(pixels: &[u8]) -> u64 {
        xxh3_64(pixels)
    }

    /// Decides what frame type (if any) to encode on this tick.
    pub fn decide(&mut self, frame_hash: u64, now: Instant) -> EncodeDecision {
        let changed = self.last_frame_hash != Some(frame_hash);

        if let Some(pli_since) = self.pending_pli_coalesce_since {
            if now.duration_since(pli_since) >= Duration::from_millis(300) {
                self.pending_pli_coalesce_since = None;
                self.last_frame_hash = Some(frame_hash);
                self.last_idr_at = Some(now);
                return EncodeDecision::EmitIdrKeyframe;
            }
        }

        let idr_due = self
            .last_idr_at
            .map(|t| now.duration_since(t) >= self.cfg.idr_interval)
            .unwrap_or(true);

        if idr_due && (changed || self.last_idr_at.is_none()) {
            self.last_frame_hash = Some(frame_hash);
            self.last_idr_at = Some(now);
            self.last_motion_at = Some(now);
            self.sharp_text_sent_for_current_static = false;
            return EncodeDecision::EmitIdrKeyframe;
        }

        if changed {
            self.last_frame_hash = Some(frame_hash);
            self.last_motion_at = Some(now);
            self.sharp_text_sent_for_current_static = false;
            return EncodeDecision::EmitDeltaPFrame;
        }

        if !self.sharp_text_sent_for_current_static {
            if let Some(motion_at) = self.last_motion_at {
                if now.duration_since(motion_at) >= self.cfg.sharp_text_settle_delay {
                    self.sharp_text_sent_for_current_static = true;
                    return EncodeDecision::EmitSharpTextTile;
                }
            }
        }

        EncodeDecision::SkipStatic
    }

    pub fn decision_to_frame_kind(decision: EncodeDecision) -> Option<FrameKind> {
        match decision {
            EncodeDecision::SkipStatic => None,
            EncodeDecision::EmitIdrKeyframe => Some(FrameKind::IdrKeyframe),
            EncodeDecision::EmitDeltaPFrame => Some(FrameKind::DeltaPFrame),
            EncodeDecision::EmitSharpTextTile => Some(FrameKind::SharpTextTile),
        }
    }
}

/// Computes deterministic staggered thumbnail phase offset (`0..interval_ms`) per machine
/// so 80 students never burst thumbnails to the Teacher NIC on the exact same millisecond.
pub fn staggered_thumbnail_offset_ms(machine_id: &str, interval_ms: u32) -> u64 {
    if interval_ms == 0 {
        return 0;
    }
    xxh3_64(machine_id.as_bytes()) % (interval_ms as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_scheduler_emits_idr_delta_sharp_text_and_skips_static() {
        let mut sched = AdaptiveFrameScheduler::new(BroadcastPipelineConfig::default());
        let t0 = Instant::now();

        let h1 = AdaptiveFrameScheduler::hash_frame(b"slide-1");
        assert_eq!(sched.decide(h1, t0), EncodeDecision::EmitIdrKeyframe);

        let h2 = AdaptiveFrameScheduler::hash_frame(b"slide-2-typing");
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(50)),
            EncodeDecision::EmitDeltaPFrame
        );
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(150)),
            EncodeDecision::SkipStatic
        );
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(500)),
            EncodeDecision::EmitSharpTextTile
        );
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(700)),
            EncodeDecision::SkipStatic
        );

        let h3 = AdaptiveFrameScheduler::hash_frame(b"slide-3");
        assert_eq!(
            sched.decide(h3, t0 + Duration::from_millis(1700)),
            EncodeDecision::EmitIdrKeyframe
        );
    }

    #[test]
    fn pli_requests_coalesce_into_single_idr() {
        let mut sched = AdaptiveFrameScheduler::new(BroadcastPipelineConfig::default());
        let t0 = Instant::now();
        let h1 = AdaptiveFrameScheduler::hash_frame(b"frame");
        let _ = sched.decide(h1, t0);

        sched.register_pli(t0 + Duration::from_millis(100));
        sched.register_pli(t0 + Duration::from_millis(150));
        assert_eq!(
            sched.decide(h1, t0 + Duration::from_millis(200)),
            EncodeDecision::SkipStatic
        );
        assert_eq!(
            sched.decide(h1, t0 + Duration::from_millis(450)),
            EncodeDecision::EmitIdrKeyframe
        );
    }

    #[test]
    fn downscaler_and_dirty_rect_extract_changed_region() {
        // 16x8 BGRA frame
        let mut prev = vec![10u8; 16 * 8 * 4];
        let mut curr = prev.clone();
        // Modify a 3x2 patch at (x=4..=6, y=2..=3)
        for y in 2..=3 {
            for x in 4..=6 {
                let off = (y * 16 + x) * 4;
                curr[off..off + 4].copy_from_slice(&[200, 100, 50, 255]);
            }
        }

        let rect = compute_dirty_bounding_rect(&prev, &curr, 16, 8).unwrap();
        assert_eq!(
            rect,
            DirtyRect {
                x: 4,
                y: 2,
                width: 3,
                height: 2
            }
        );

        let tile = extract_dirty_tile(&curr, 16, rect);
        assert_eq!(tile.len(), 3 * 2 * 4);
        assert_eq!(&tile[0..4], &[200, 100, 50, 255]);

        // Downscale 16x8 -> 4x2
        let thumb = downscale_bgra(&curr, 16, 8, 4, 2);
        assert_eq!(thumb.len(), 4 * 2 * 4);

        // Identical frames -> None
        prev.copy_from_slice(&curr);
        assert!(compute_dirty_bounding_rect(&prev, &curr, 16, 8).is_none());
    }
}
