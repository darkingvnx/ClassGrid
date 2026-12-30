//! Audio Broadcast Engine (F2):
//! - Fixed-point/f32 Stereo Mixer combining Teacher System Loopback + Microphone with soft clipping.
//! - Timestamp-ordered 40ms A/V Sync Jitter Buffer (`AudioJitterBuffer`) riding unified UDP FEC/AEAD.
//! - Native Windows WASAPI Master Mute (`set_system_master_mute`) & WASAPI Loopback Capture.

use std::collections::BTreeMap;

/// Standard Opus framing parameters for ultra-low-latency classroom voice + media audio.
pub const AUDIO_SAMPLE_RATE_HZ: u32 = 48_000;
pub const AUDIO_CHANNELS: u16 = 2;
pub const AUDIO_FRAME_MS: u32 = 20;
pub const AUDIO_TARGET_BITRATE_BPS: u32 = 48_000; // 48 kbps = only 0.048 Mbps!

/// Mixes Teacher's system loopback audio (`sys_pcm`) with microphone audio (`mic_pcm`)
/// using gain scaling and soft-clipping (`tanh`) to prevent distortion spikes.
pub fn mix_pcm_f32_stereo(
    sys_pcm: &[f32],
    mic_pcm: &[f32],
    sys_gain: f32,
    mic_gain: f32,
) -> Vec<f32> {
    let len = sys_pcm.len().max(mic_pcm.len());
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let s = sys_pcm.get(i).copied().unwrap_or(0.0) * sys_gain;
        let m = mic_pcm.get(i).copied().unwrap_or(0.0) * mic_gain;
        let sum = s + m;
        // Soft-limit only above 0.9 to preserve dynamic clarity
        let sample = if sum.abs() > 0.9 {
            sum.tanh()
        } else {
            sum
        };
        out.push(sample.clamp(-1.0, 1.0));
    }
    out
}

/// Ordered audio packet jitter buffer on the Student PC (default target depth = 2 frames = 40ms)
/// to smooth out LAN UDP jitter without introducing noticeable A/V lip-sync lag.
pub struct AudioJitterBuffer {
    packets: BTreeMap<u32, Vec<u8>>, // keyed by capture_ts_us
    target_depth: usize,
    max_depth: usize,
    pub late_or_overflow_drops: u64,
}

impl AudioJitterBuffer {
    pub fn new(target_depth: usize, max_depth: usize) -> Self {
        Self {
            packets: BTreeMap::new(),
            target_depth: target_depth.max(1),
            max_depth: max_depth.max(4),
            late_or_overflow_drops: 0,
        }
    }

    pub fn push(&mut self, capture_ts_us: u32, opus_frame: Vec<u8>) {
        if self.packets.len() >= self.max_depth {
            if let Some(&oldest_ts) = self.packets.keys().next() {
                self.packets.remove(&oldest_ts);
                self.late_or_overflow_drops += 1;
            }
        }
        self.packets.insert(capture_ts_us, opus_frame);
    }

    /// Pops the next chronologically ordered Opus frame once jitter target depth is met
    /// (or forces drain when `force_drain` is true).
    pub fn pop_next(&mut self, force_drain: bool) -> Option<(u32, Vec<u8>)> {
        if !force_drain && self.packets.len() < self.target_depth {
            return None;
        }
        let (&ts, _) = self.packets.iter().next()?;
        let data = self.packets.remove(&ts)?;
        Some((ts, data))
    }

    pub fn len(&self) -> usize {
        self.packets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }
}

#[cfg(windows)]
pub mod win_wasapi {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    /// Mutes or unmutes the default Windows audio render endpoint on a Student workstation
    /// using Core Audio `IAudioEndpointVolume::SetMute` (1-click "Mute All Lab PCs").
    pub fn set_system_master_mute(muted: bool) -> Result<(), String> {
        unsafe {
            let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let res = (|| -> Result<(), String> {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
                let endpoint_vol: IAudioEndpointVolume = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
                endpoint_vol
                    .SetMute(muted, std::ptr::null())
                    .map_err(|e| format!("SetMute({muted}) failed: {e}"))?;
                Ok(())
            })();
            if com_ok {
                CoUninitialize();
            }
            res
        }
    }

    /// Initializes a WASAPI Loopback capture client on Teacher PC to capture system sound
    /// (videos, language listening tests, IDE sounds) at low latency without virtual sound drivers.
    pub fn init_wasapi_loopback_client() -> Result<IAudioClient, String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("Activate(IAudioClient) failed: {e}"))?;

            let mix_fmt = client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat failed: {e}"))?;
            let init_res = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                200_000, // 20ms buffer in 100ns units
                0,
                mix_fmt,
                None,
            );
            CoTaskMemFree(Some(mix_fmt.cast()));
            init_res.map_err(|e| format!("IAudioClient::Initialize(LOOPBACK) failed: {e}"))?;
            Ok(client)
        }
    }
}
