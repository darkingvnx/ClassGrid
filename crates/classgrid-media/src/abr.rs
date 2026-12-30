//! Adaptive Bitrate Controller (ABR) for 1-to-80 Classroom Screen Broadcast (C3).
//!
//! Monitors aggregate classroom packet loss & PLI rate every 2 seconds:
//! - Drops quality tier rapidly when congestion hits (`loss > 3%`) to keep code/text
//!   smooth and readable with zero freezing.
//! - Recovers upward only after 5 consecutive healthy windows (`loss < 0.5%` for 10s)
//!   to prevent bitrate oscillation on noisy 100Mbps switches.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AbrQualityTier {
    /// 1.0 Mbps, 10 fps, 720p — emergency survival mode under extreme LAN congestion.
    Survival = 0,
    /// 1.8 Mbps, 15 fps, 1080p — crisp code/slide mode for heavily loaded 100Mbps switches.
    CongestionSafe = 1,
    /// 3.2 Mbps, 24 fps, 1080p — smooth classroom default.
    Balanced = 2,
    /// 5.0 Mbps, 30 fps, 1080p — maximum sharpness & fluid video playback.
    UltraSharp = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderBitrateProfile {
    pub tier: AbrQualityTier,
    pub target_bitrate_bps: u32,
    pub max_fps: u32,
    pub target_width: u32,
    pub target_height: u32,
}

impl AbrQualityTier {
    pub fn profile(self) -> EncoderBitrateProfile {
        match self {
            Self::UltraSharp => EncoderBitrateProfile {
                tier: self,
                target_bitrate_bps: 5_000_000,
                max_fps: 30,
                target_width: 1920,
                target_height: 1080,
            },
            Self::Balanced => EncoderBitrateProfile {
                tier: self,
                target_bitrate_bps: 3_200_000,
                max_fps: 24,
                target_width: 1920,
                target_height: 1080,
            },
            Self::CongestionSafe => EncoderBitrateProfile {
                tier: self,
                target_bitrate_bps: 1_800_000,
                max_fps: 15,
                target_width: 1920,
                target_height: 1080,
            },
            Self::Survival => EncoderBitrateProfile {
                tier: self,
                target_bitrate_bps: 1_000_000,
                max_fps: 10,
                target_width: 1280,
                target_height: 720,
            },
        }
    }

    fn step_down(self) -> Self {
        match self {
            Self::UltraSharp => Self::Balanced,
            Self::Balanced => Self::CongestionSafe,
            Self::CongestionSafe | Self::Survival => Self::Survival,
        }
    }

    fn step_up(self) -> Self {
        match self {
            Self::Survival => Self::CongestionSafe,
            Self::CongestionSafe => Self::Balanced,
            Self::Balanced | Self::UltraSharp => Self::UltraSharp,
        }
    }
}

/// Hysteresis-guarded ABR controller fed by 2-second classroom telemetry snapshots.
pub struct AdaptiveBitrateController {
    current: AbrQualityTier,
    healthy_streak: u32,
    healthy_windows_to_upgrade: u32,
}

impl AdaptiveBitrateController {
    pub fn new(initial: AbrQualityTier) -> Self {
        Self {
            current: initial,
            healthy_streak: 0,
            healthy_windows_to_upgrade: 5, // 5 × 2s = 10s clean LAN before stepping back up
        }
    }

    pub fn current_profile(&self) -> EncoderBitrateProfile {
        self.current.profile()
    }

    /// Evaluates one 2-second classroom telemetry window.
    /// Returns `Some(new_profile)` if the encoder bitrate/FPS should be reconfigured.
    pub fn evaluate_window(
        &mut self,
        avg_loss_pct: f32,
        pli_requests_in_window: u32,
    ) -> Option<EncoderBitrateProfile> {
        let congested = avg_loss_pct > 3.0 || pli_requests_in_window >= 4;
        if congested {
            self.healthy_streak = 0;
            let next = self.current.step_down();
            if next != self.current {
                self.current = next;
                return Some(self.current.profile());
            }
            return None;
        }

        if avg_loss_pct < 0.5 && pli_requests_in_window == 0 {
            self.healthy_streak = self.healthy_streak.saturating_add(1);
            if self.healthy_streak >= self.healthy_windows_to_upgrade {
                self.healthy_streak = 0;
                let next = self.current.step_up();
                if next != self.current {
                    self.current = next;
                    return Some(self.current.profile());
                }
            }
        } else {
            self.healthy_streak = 0;
        }

        None
    }
}
