pub mod abr;
pub mod annotation;
pub mod audio;
pub mod d3d11_viewer_win;
pub mod dxgi_win;
pub mod h264_nal;
pub mod letterbox;
pub mod mf_codec_win;
pub mod nv12;
pub mod recorder;
pub mod scaler;

use std::time::{Duration, Instant};

use classgrid_proto::media::FrameKind;
use xxhash_rust::xxh3::xxh3_64;

pub use abr::{AbrQualityTier, AdaptiveBitrateController, EncoderBitrateProfile};
pub use annotation::{AnnotationCanvasState, Stroke};
pub use audio::{mix_pcm_f32_stereo, AudioJitterBuffer};
#[cfg(windows)]
pub use d3d11_viewer_win::viewer_win::D3D11BroadcastViewer;
#[cfg(windows)]
pub use dxgi_win::dxgi_win::{switch_thread_to_active_input_desktop, CaptureOutcome, DxgiDuplicator};
pub use h264_nal::{parse_annex_b_nals, NalUnit, NalUnitType, SpsPpsStreamSanitizer};
pub use letterbox::{compute_letterbox_viewport, map_viewport_click_to_source_norm, LetterboxViewport};
#[cfg(windows)]
pub use mf_codec_win::mf_win::{H264EncoderConfig, MfH264Decoder, MfH264Encoder, MfRuntimeGuard};
pub use nv12::{bgra_to_nv12, nv12_to_bgra};
pub use recorder::{extract_h264_track, RawStreamRecorder, RecordStats};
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
    SkipStatic,
    EmitIdrKeyframe,
    EmitDeltaPFrame,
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

    pub fn register_pli(&mut self, now: Instant) {
        self.pending_pli_coalesce_since.get_or_insert(now);
    }

    pub fn hash_frame(pixels: &[u8]) -> u64 {
        xxh3_64(pixels)
    }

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
        let mut prev = vec![10u8; 16 * 8 * 4];
        let mut curr = prev.clone();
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

        let thumb = downscale_bgra(&curr, 16, 8, 4, 2);
        assert_eq!(thumb.len(), 4 * 2 * 4);

        prev.copy_from_slice(&curr);
        assert!(compute_dirty_bounding_rect(&prev, &curr, 16, 8).is_none());
    }

    #[test]
    fn bgra_to_nv12_and_back_preserves_primary_colors() {
        // 4x4 pure red BGRA image (B=0, G=0, R=255, A=255)
        let mut bgra = Vec::with_capacity(4 * 4 * 4);
        for _ in 0..16 {
            bgra.extend_from_slice(&[0u8, 0, 255, 255]);
        }
        let nv12 = bgra_to_nv12(&bgra, 4, 4).unwrap();
        assert_eq!(nv12.len(), 4 * 4 * 3 / 2);

        let restored = nv12_to_bgra(&nv12, 4, 4).unwrap();
        assert_eq!(restored.len(), bgra.len());
        // BT.601 studio-range quantization tolerance <= 4/255
        assert!(restored[0] <= 4, "B should be near 0, got {}", restored[0]);
        assert!(restored[1] <= 4, "G should be near 0, got {}", restored[1]);
        assert!(restored[2] >= 250, "R should be near 255, got {}", restored[2]);
        assert_eq!(restored[3], 255);
    }

    #[test]
    fn sps_pps_sanitizer_prepends_parameter_sets_to_periodic_idr() {
        let mut sanitizer = SpsPpsStreamSanitizer::new();

        // Frame 1: Initial keyframe contains SPS (0x67) + PPS (0x68) + IDR (0x65)
        let first_idr: Vec<u8> = [
            &[0, 0, 0, 1, 0x67, 0x4D, 0x40, 0x28][..],
            &[0, 0, 0, 1, 0x68, 0xEE, 0x3C, 0x80][..],
            &[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x01][..],
        ]
        .concat();
        let (out1, is_idr1) = sanitizer.process_encoded_frame(&first_idr);
        assert!(is_idr1);
        assert!(sanitizer.has_parameter_sets());
        assert_eq!(out1, first_idr);

        // Frame 2: Delta P-frame (0x41) passes untouched
        let p_frame = vec![0, 0, 0, 1, 0x41, 0x9A, 0x22, 0x33];
        let (out2, is_idr2) = sanitizer.process_encoded_frame(&p_frame);
        assert!(!is_idr2);
        assert_eq!(out2, p_frame);

        // Frame 3: Periodic IDR emitted by HW encoder WITHOUT inline SPS/PPS!
        let bare_idr = vec![0, 0, 0, 1, 0x65, 0x99, 0x77, 0x55];
        let (out3, is_idr3) = sanitizer.process_encoded_frame(&bare_idr);
        assert!(is_idr3);
        let nals = parse_annex_b_nals(&out3);
        assert_eq!(nals.len(), 3);
        assert_eq!(nals[0].nal_type, NalUnitType::Sps);
        assert_eq!(nals[1].nal_type, NalUnitType::Pps);
        assert_eq!(nals[2].nal_type, NalUnitType::IdrSlice);
    }

    #[test]
    fn audio_mixer_and_jitter_buffer_order_packets_cleanly() {
        let mixed = mix_pcm_f32_stereo(&[0.5, 0.8], &[0.5, 0.8], 1.0, 1.0);
        assert_eq!(mixed.len(), 2);
        assert!(mixed[0] > 0.7 && mixed[0] <= 1.0);
        assert!(mixed[1] <= 1.0, "soft clipping must prevent > 1.0 distortion");

        let mut jb = AudioJitterBuffer::new(2, 6);
        jb.push(40_000, vec![2]);
        assert!(jb.pop_next(false).is_none(), "waits for 2-packet 40ms target depth");
        jb.push(20_000, vec![1]); // out-of-order earlier timestamp!
        let (ts1, d1) = jb.pop_next(false).unwrap();
        assert_eq!((ts1, d1), (20_000, vec![1]));
        let (ts2, d2) = jb.pop_next(true).unwrap();
        assert_eq!((ts2, d2), (40_000, vec![2]));
    }

    #[test]
    fn annotation_state_and_pip_window_geometry() {
        use classgrid_proto::control::{AnnotationCommand, BroadcastViewerMode};
        let mut canvas = AnnotationCanvasState::new();
        canvas.apply(AnnotationCommand::AddStroke {
            stroke_id: 1,
            color_rgba: 0xFF00_00FF,
            thickness_px: 3.0,
            points: vec![(-0.2, 0.5), (1.4, 0.8)],
        });
        assert_eq!(canvas.strokes().len(), 1);
        assert_eq!(canvas.strokes()[0].points, vec![(0.0, 0.5), (1.0, 0.8)]);

        canvas.apply(AnnotationCommand::UndoLast);
        assert!(canvas.strokes().is_empty());

        let (x, y, w, h) = AnnotationCanvasState::compute_viewer_rect(
            BroadcastViewerMode::WindowedPip { width: 640, height: 360 },
            1920,
            1080,
        );
        assert_eq!((x, y, w, h), (1920 - 640 - 24, 24, 640, 360));
    }

    #[test]
    fn zero_reencode_recorder_writes_cgrec_and_extracts_h264() {
        let tmp = std::env::temp_dir().join(format!("classgrid_rec_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let rec_path = tmp.join("lesson01.cgrec");
        let h264_path = tmp.join("lesson01.h264");

        let idr = [0u8, 0, 0, 1, 0x65, 0x11, 0x22];
        let pfr = [0u8, 0, 0, 1, 0x41, 0x33, 0x44];
        let mut rec = RawStreamRecorder::create(&rec_path, 1920, 1080, 30).unwrap();
        rec.write_video_frame(0, true, &idr).unwrap();
        rec.write_audio_frame(20_000, &[0xAA, 0xBB]).unwrap();
        rec.write_video_frame(33_333, false, &pfr).unwrap();
        let stats = rec.flush_and_finish().unwrap();
        assert_eq!(stats.video_frames, 2);
        assert_eq!(stats.idr_keyframes, 1);
        assert_eq!(stats.audio_frames, 1);

        let count = extract_h264_track(&rec_path, &h264_path).unwrap();
        assert_eq!(count, 2);
        let raw_h264 = std::fs::read(&h264_path).unwrap();
        assert_eq!(raw_h264, [&idr[..], &pfr[..]].concat());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn abr_steps_down_on_congestion_and_recovers_after_healthy_streak() {
        let mut abr = AdaptiveBitrateController::new(AbrQualityTier::UltraSharp);
        assert_eq!(abr.current_profile().target_bitrate_bps, 5_000_000);

        // Congestion (>3% loss) steps down immediately to Balanced (3.2 Mbps)
        let down = abr.evaluate_window(4.5, 2).expect("must step down");
        assert_eq!(down.tier, AbrQualityTier::Balanced);
        assert_eq!(down.target_bitrate_bps, 3_200_000);

        // 4 healthy windows not enough yet (hysteresis prevents oscillation)
        for _ in 0..4 {
            assert!(abr.evaluate_window(0.1, 0).is_none());
        }
        // 5th consecutive healthy window upgrades back to UltraSharp
        let up = abr.evaluate_window(0.0, 0).expect("must step back up");
        assert_eq!(up.tier, AbrQualityTier::UltraSharp);
    }

    #[test]
    fn letterbox_preserves_16_9_on_4_3_monitor_and_maps_clicks() {
        // 1920x1080 Teacher -> 1280x1024 legacy 4:3 lab monitor
        let vp = compute_letterbox_viewport(1920, 1080, 1280, 1024);
        assert_eq!(vp.x, 0);
        assert_eq!(vp.width, 1280);
        assert_eq!(vp.height, 720);
        assert_eq!(vp.y, 152); // (1024 - 720) / 2 top & bottom black bars

        // Click inside top black letterbox bar -> ignored (None)
        assert!(map_viewport_click_to_source_norm(640.0, 50.0, vp).is_none());
        // Click at exact center of viewport -> (0.5, 0.5)
        let (xn, yn) = map_viewport_click_to_source_norm(640.0, 152.0 + 360.0, vp).unwrap();
        assert!((xn - 0.5).abs() < 0.001 && (yn - 0.5).abs() < 0.001);
    }
}
