//! H.264 Annex-B NAL Unit Parser & Automatic SPS/PPS Keyframe Prepender.
//!
//! Hardware encoders (NVENC / QuickSync / AMF) often emit SPS (NAL 7) and PPS (NAL 8)
//! only once on the very first IDR frame. If a student joins mid-broadcast or loses
//! the initial frame, their hardware decoder will show a **black screen** unless SPS+PPS
//! are prepended to every periodic IDR Keyframe (every 1.5s). `SpsPpsStreamSanitizer`
//! enforces this invariant automatically.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NalUnitType {
    NonIdrSlice, // 1
    IdrSlice,    // 5
    Sei,         // 6
    Sps,         // 7
    Pps,         // 8
    Aud,         // 9
    Other(u8),
}

impl From<u8> for NalUnitType {
    fn from(raw_header: u8) -> Self {
        match raw_header & 0x1F {
            1 => Self::NonIdrSlice,
            5 => Self::IdrSlice,
            6 => Self::Sei,
            7 => Self::Sps,
            8 => Self::Pps,
            9 => Self::Aud,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NalUnit<'a> {
    pub nal_type: NalUnitType,
    /// Slice starting at the NAL header byte (excluding the 3- or 4-byte Annex-B start code).
    pub payload: &'a [u8],
}

/// Splits an H.264 Annex-B access unit into its constituent NAL units.
pub fn parse_annex_b_nals(data: &[u8]) -> Vec<NalUnit<'_>> {
    let mut starts: Vec<(usize, usize)> = Vec::new(); // (start_code_pos, nal_header_pos)
    let mut i = 0usize;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 {
            if data[i + 2] == 1 {
                starts.push((i, i + 3));
                i += 3;
                continue;
            } else if i + 4 <= data.len() && data[i + 2] == 0 && data[i + 3] == 1 {
                starts.push((i, i + 4));
                i += 4;
                continue;
            }
        }
        i += 1;
    }

    let mut units = Vec::with_capacity(starts.len());
    for idx in 0..starts.len() {
        let (_, nal_start) = starts[idx];
        let nal_end = if idx + 1 < starts.len() {
            starts[idx + 1].0
        } else {
            data.len()
        };
        if nal_start < nal_end {
            let payload = &data[nal_start..nal_end];
            units.push(NalUnit {
                nal_type: NalUnitType::from(payload[0]),
                payload,
            });
        }
    }
    units
}

/// Stateful stream sanitizer placed immediately after the H.264 Hardware Encoder:
/// - Caches the latest `SPS` and `PPS` NAL units.
/// - Detects whether an encoded access unit contains an `IDR` Keyframe.
/// - Automatically prepends `[00 00 00 01][SPS][00 00 00 01][PPS]` to any IDR frame
///   that lacks inline SPS/PPS so every late-joining or recovering student decodes immediately!
#[derive(Default)]
pub struct SpsPpsStreamSanitizer {
    cached_sps: Option<Vec<u8>>,
    cached_pps: Option<Vec<u8>>,
}

impl SpsPpsStreamSanitizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_parameter_sets(&self) -> bool {
        self.cached_sps.is_some() && self.cached_pps.is_some()
    }

    /// Processes a raw Annex-B encoded frame. Returns `(sanitized_bytes, is_idr)`.
    pub fn process_encoded_frame(&mut self, annex_b: &[u8]) -> (Vec<u8>, bool) {
        let nals = parse_annex_b_nals(annex_b);
        let mut has_sps = false;
        let mut has_pps = false;
        let mut is_idr = false;

        for nal in &nals {
            match nal.nal_type {
                NalUnitType::Sps => {
                    has_sps = true;
                    self.cached_sps = Some(nal.payload.to_vec());
                }
                NalUnitType::Pps => {
                    has_pps = true;
                    self.cached_pps = Some(nal.payload.to_vec());
                }
                NalUnitType::IdrSlice => {
                    is_idr = true;
                }
                _ => {}
            }
        }

        if is_idr && (!has_sps || !has_pps) {
            let mut out = Vec::with_capacity(annex_b.len() + 128);
            if !has_sps {
                if let Some(sps) = &self.cached_sps {
                    out.extend_from_slice(&[0, 0, 0, 1]);
                    out.extend_from_slice(sps);
                }
            }
            if !has_pps {
                if let Some(pps) = &self.cached_pps {
                    out.extend_from_slice(&[0, 0, 0, 1]);
                    out.extend_from_slice(pps);
                }
            }
            out.extend_from_slice(annex_b);
            return (out, true);
        }

        (annex_b.to_vec(), is_idr)
    }
}
