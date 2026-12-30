use std::time::{Duration, Instant};

use classgrid_proto::media::FrameKind;
use xxhash_rust::xxh3::xxh3_64;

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

        // Check coalesced PLI trigger (debounce 300ms to prevent IDR storms)
        if let Some(pli_since) = self.pending_pli_coalesce_since {
            if now.duration_since(pli_since) >= Duration::from_millis(300) {
                self.pending_pli_coalesce_since = None;
                self.last_frame_hash = Some(frame_hash);
                self.last_idr_at = Some(now);
                return EncodeDecision::EmitIdrKeyframe;
            }
        }

        // First frame or periodic IDR interval elapsed -> force IDR so late joiners
        // or dropped-packet clients recover in <= 1.5s.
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

        // Screen is static: after 400ms settle time, emit one lossless Sharp-Text refine tile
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

/// Native Windows DXGI Desktop Duplication initializer (compiles only on Windows).
/// Handles `DXGI_ERROR_ACCESS_LOST` cleanly when UAC / Winlogon desktop switches occur.
#[cfg(windows)]
pub mod dxgi_win {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::Dxgi::{
        IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST,
    };

    pub struct DxgiDuplicator {
        pub device: ID3D11Device,
        pub context: ID3D11DeviceContext,
        pub duplication: IDXGIOutputDuplication,
    }

    impl DxgiDuplicator {
        pub fn new(output_index: u32) -> Result<Self, String> {
            unsafe {
                let mut device = None;
                let mut context = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;

                let device = device.ok_or("D3D11 device was None")?;
                let context = context.ok_or("D3D11 context was None")?;
                let dxgi_device: IDXGIDevice = device
                    .cast()
                    .map_err(|e| format!("cast IDXGIDevice failed: {e}"))?;
                let adapter = dxgi_device
                    .GetAdapter()
                    .map_err(|e| format!("GetAdapter failed: {e}"))?;
                let output = adapter
                    .EnumOutputs(output_index)
                    .map_err(|e| format!("EnumOutputs({output_index}) failed: {e}"))?;
                let output1: IDXGIOutput1 = output
                    .cast()
                    .map_err(|e| format!("cast IDXGIOutput1 failed: {e}"))?;
                let duplication = output1
                    .DuplicateOutput(&device)
                    .map_err(|e| format!("DuplicateOutput failed: {e}"))?;

                Ok(Self {
                    device,
                    context,
                    duplication,
                })
            }
        }

        pub fn is_access_lost(hr: windows::core::HRESULT) -> bool {
            hr == DXGI_ERROR_ACCESS_LOST
        }
    }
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

        // Motion: new frame -> Delta P-frame
        let h2 = AdaptiveFrameScheduler::hash_frame(b"slide-2-typing");
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(50)),
            EncodeDecision::EmitDeltaPFrame
        );

        // Unchanged for 100ms -> skip
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(150)),
            EncodeDecision::SkipStatic
        );

        // Static for >= 400ms -> emit 1 crisp Sharp-Text refine tile
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(500)),
            EncodeDecision::EmitSharpTextTile
        );

        // Subsequent static ticks -> 0 bytes emitted!
        assert_eq!(
            sched.decide(h2, t0 + Duration::from_millis(700)),
            EncodeDecision::SkipStatic
        );

        // Periodic IDR after >= 1500ms on next change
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

        // 10 students send PLI within 100ms
        sched.register_pli(t0 + Duration::from_millis(100));
        sched.register_pli(t0 + Duration::from_millis(150));
        assert_eq!(
            sched.decide(h1, t0 + Duration::from_millis(200)),
            EncodeDecision::SkipStatic
        );
        // After 300ms debounce window -> emits exactly 1 IDR
        assert_eq!(
            sched.decide(h1, t0 + Duration::from_millis(450)),
            EncodeDecision::EmitIdrKeyframe
        );
    }
}
