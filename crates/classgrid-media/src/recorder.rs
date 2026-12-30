//! Zero-CPU-Reencode Lecture Recorder (F4).
//!
//! Writes already-encoded H.264 Annex-B video frames and Opus audio packets directly to disk
//! in a compact indexed `.cgrec` container (0% extra CPU encoding overhead during live teaching),
//! and provides a fast Annex-B `.h264` track extractor for immediate playback or FFmpeg remuxing.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

pub const RECORD_MAGIC: [u8; 4] = *b"CGRC";
pub const TRACK_VIDEO_H264: u8 = 1;
pub const TRACK_AUDIO_OPUS: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordStats {
    pub video_frames: u64,
    pub idr_keyframes: u64,
    pub audio_frames: u64,
    pub total_bytes_written: u64,
}

/// Zero-reencode streaming recorder capturing live H.264 + Opus broadcast packets.
pub struct RawStreamRecorder {
    writer: BufWriter<File>,
    stats: RecordStats,
}

impl RawStreamRecorder {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> std::io::Result<Self> {
        let f = File::create(path)?;
        let mut writer = BufWriter::with_capacity(128 * 1024, f);
        // 16-byte header: [4B Magic][4B width][4B height][4B fps]
        writer.write_all(&RECORD_MAGIC)?;
        writer.write_all(&width.to_le_bytes())?;
        writer.write_all(&height.to_le_bytes())?;
        writer.write_all(&fps.to_le_bytes())?;

        Ok(Self {
            writer,
            stats: RecordStats {
                video_frames: 0,
                idr_keyframes: 0,
                audio_frames: 0,
                total_bytes_written: 16,
            },
        })
    }

    /// Appends one already-encoded H.264 Annex-B frame (0% CPU encode cost).
    pub fn write_video_frame(
        &mut self,
        pts_us: u64,
        is_idr: bool,
        annex_b: &[u8],
    ) -> std::io::Result<()> {
        self.write_packet(TRACK_VIDEO_H264, u8::from(is_idr), pts_us, annex_b)?;
        self.stats.video_frames += 1;
        if is_idr {
            self.stats.idr_keyframes += 1;
        }
        Ok(())
    }

    /// Appends one already-encoded Opus audio packet.
    pub fn write_audio_frame(&mut self, pts_us: u64, opus_bytes: &[u8]) -> std::io::Result<()> {
        self.write_packet(TRACK_AUDIO_OPUS, 0, pts_us, opus_bytes)?;
        self.stats.audio_frames += 1;
        Ok(())
    }

    fn write_packet(
        &mut self,
        track_id: u8,
        flags: u8,
        pts_us: u64,
        payload: &[u8],
    ) -> std::io::Result<()> {
        self.writer.write_all(&[track_id, flags])?;
        self.writer.write_all(&pts_us.to_le_bytes())?;
        self.writer.write_all(&(payload.len() as u32).to_le_bytes())?;
        self.writer.write_all(payload)?;
        self.stats.total_bytes_written += 14 + payload.len() as u64;
        Ok(())
    }

    pub fn flush_and_finish(mut self) -> std::io::Result<RecordStats> {
        self.writer.flush()?;
        Ok(self.stats)
    }
}

/// Extracts the raw H.264 Annex-B elementary bitstream from a `.cgrec` lecture recording
/// (playable directly in VLC or remuxable to `.mp4` in < 1s with zero transcoding).
pub fn extract_h264_track(cgrec_path: &Path, out_h264_path: &Path) -> std::io::Result<u64> {
    let mut reader = BufReader::new(File::open(cgrec_path)?);
    let mut hdr = [0u8; 16];
    reader.read_exact(&mut hdr)?;
    if hdr[0..4] != RECORD_MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid .cgrec magic header",
        ));
    }

    let mut out = BufWriter::new(File::create(out_h264_path)?);
    let mut extracted_frames = 0u64;
    let mut pkt_hdr = [0u8; 14];

    loop {
        match reader.read_exact(&mut pkt_hdr) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
        let track_id = pkt_hdr[0];
        let len = u32::from_le_bytes(pkt_hdr[10..14].try_into().unwrap()) as usize;
        let mut payload = vec![0u8; len];
        reader.read_exact(&mut payload)?;

        if track_id == TRACK_VIDEO_H264 {
            out.write_all(&payload)?;
            extracted_frames += 1;
        }
    }
    out.flush()?;
    Ok(extracted_frames)
}
