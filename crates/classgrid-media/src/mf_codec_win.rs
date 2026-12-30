//! Windows Media Foundation Hardware H.264 Encoder (NVENC / Intel QuickSync / AMD AMF)
//! and D3D11VA Hardware H.264 Decoder with automatic Software MFT fallback.

#[cfg(windows)]
pub mod mf_win {
    use crate::h264_nal::SpsPpsStreamSanitizer;
    use windows::core::GUID;
    use windows::Win32::Media::MediaFoundation::{
        eAVEncH264VProfile_Main, IMFActivate, IMFMediaType, IMFSample, IMFTransform,
        MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFShutdown, MFStartup,
        MFTEnumEx, MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
        MFMediaType_Video, MFT_CATEGORY_VIDEO_DECODER, MFT_CATEGORY_VIDEO_ENCODER,
        MFT_ENUM_FLAG_ASYNCMFT, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
        MFT_ENUM_FLAG_SYNCMFT, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
        MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFT_REGISTER_TYPE_INFO,
        MFSTARTUP_NOSOCKET, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
        MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
        MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_SUBTYPE,
        MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
    };

    /// Encoder configuration tuned for crisp 1080p classroom text/code broadcasting.
    #[derive(Debug, Clone, Copy)]
    pub struct H264EncoderConfig {
        pub width: u32,
        pub height: u32,
        pub fps: u32,
        /// Target average bitrate in bits/sec (e.g. `4_000_000` = 4 Mbps).
        pub bitrate_bps: u32,
    }

    impl Default for H264EncoderConfig {
        fn default() -> Self {
            Self {
                width: 1920,
                height: 1080,
                fps: 30,
                bitrate_bps: 4_000_000,
            }
        }
    }

    /// RAII lifecycle guard for COM + Windows Media Foundation.
    pub struct MfRuntimeGuard {
        com_inited: bool,
    }

    impl MfRuntimeGuard {
        pub fn init() -> Result<Self, String> {
            unsafe {
                let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                let com_inited = com_hr.is_ok();
                MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
                    .map_err(|e| format!("MFStartup failed: {e}"))?;
                Ok(Self { com_inited })
            }
        }
    }

    impl Drop for MfRuntimeGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                if self.com_inited {
                    CoUninitialize();
                }
            }
        }
    }

    fn pack_u64(hi: u32, lo: u32) -> u64 {
        ((hi as u64) << 32) | (lo as u64)
    }

    /// Enumerates and activates the best matching Media Foundation Transform (Hardware first,
    /// automatically falling back to Software MFT on legacy lab GPUs).
    unsafe fn activate_mft(
        category: GUID,
        input_subtype: GUID,
        output_subtype: GUID,
    ) -> Result<(IMFTransform, bool), String> {
        let in_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: input_subtype,
        };
        let out_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: output_subtype,
        };

        // 1. Try Hardware MFT first (NVENC / Intel QuickSync / AMD AMF / D3D11VA)
        for (flags, is_hw) in [
            (MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, true),
            (
                MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
                false,
            ),
        ] {
            let mut activates_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            let enum_res = MFTEnumEx(
                category,
                flags,
                Some(&in_info),
                Some(&out_info),
                &mut activates_ptr,
                &mut count,
            );
            if enum_res.is_ok() && count > 0 && !activates_ptr.is_null() {
                let slice = std::slice::from_raw_parts(activates_ptr, count as usize);
                let mut activated: Option<IMFTransform> = None;
                for item in slice {
                    if let Some(act) = item {
                        if let Ok(mft) = act.ActivateObject::<IMFTransform>() {
                            activated = Some(mft);
                            break;
                        }
                    }
                }
                // Release COM pointers inside array before freeing array
                let mut_slice = std::slice::from_raw_parts_mut(activates_ptr, count as usize);
                for item in mut_slice {
                    let _ = item.take();
                }
                CoTaskMemFree(Some(activates_ptr.cast()));

                if let Some(mft) = activated {
                    // Unlock async hardware MFTs (NVENC / QSV / AMF require this attribute)
                    if let Ok(attrs) = mft.GetAttributes() {
                        let _ = attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
                        let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
                    }
                    return Ok((mft, is_hw));
                }
            }
        }

        Err("No compatible Media Foundation H.264 MFT (HW or SW) found".into())
    }

    /// Hardware-accelerated H.264 Low-Latency Encoder (NVENC / QuickSync / AMF + SW fallback).
    /// Automatically prepends `[SPS][PPS]` on every IDR Keyframe via `SpsPpsStreamSanitizer`.
    pub struct MfH264Encoder {
        mft: IMFTransform,
        pub is_hardware: bool,
        cfg: H264EncoderConfig,
        sanitizer: SpsPpsStreamSanitizer,
    }

    impl MfH264Encoder {
        pub fn new(cfg: H264EncoderConfig) -> Result<Self, String> {
            unsafe {
                let (mft, is_hardware) = activate_mft(
                    MFT_CATEGORY_VIDEO_ENCODER,
                    MFVideoFormat_NV12,
                    MFVideoFormat_H264,
                )?;

                // Configure Output Media Type (H.264 Main Profile, low latency)
                let out_type: IMFMediaType =
                    MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(out): {e}"))?;
                out_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetUINT32(&MF_MT_AVG_BITRATE, cfg.bitrate_bps)
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(cfg.width, cfg.height))
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(cfg.fps, 1))
                    .map_err(|e| e.to_string())?;
                out_type
                    .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)
                    .map_err(|e| e.to_string())?;
                mft.SetOutputType(0, &out_type, 0)
                    .map_err(|e| format!("SetOutputType(H264) failed: {e}"))?;

                // Configure Input Media Type (NV12)
                let in_type: IMFMediaType =
                    MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(in): {e}"))?;
                in_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(cfg.width, cfg.height))
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(cfg.fps, 1))
                    .map_err(|e| e.to_string())?;
                mft.SetInputType(0, &in_type, 0)
                    .map_err(|e| format!("SetInputType(NV12) failed: {e}"))?;

                mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                    .map_err(|e| format!("BEGIN_STREAMING failed: {e}"))?;
                mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                    .map_err(|e| format!("START_OF_STREAM failed: {e}"))?;

                Ok(Self {
                    mft,
                    is_hardware,
                    cfg,
                    sanitizer: SpsPpsStreamSanitizer::new(),
                })
            }
        }

        /// Feeds one NV12 frame into the hardware MFT and returns `(annex_b_bytes, is_idr)`
        /// when output is ready.
        pub fn encode_nv12(
            &mut self,
            nv12: &[u8],
            sample_time_100ns: i64,
        ) -> Result<Option<(Vec<u8>, bool)>, String> {
            unsafe {
                let sample = create_sample_from_bytes(
                    nv12,
                    sample_time_100ns,
                    10_000_000 / (self.cfg.fps.max(1) as i64),
                )?;
                self.mft
                    .ProcessInput(0, &sample, 0)
                    .map_err(|e| format!("Encoder ProcessInput failed: {e}"))?;

                let Some(raw_bytes) = pull_mft_output(&self.mft)? else {
                    return Ok(None);
                };

                let (sanitized, is_idr) = self.sanitizer.process_encoded_frame(&raw_bytes);
                Ok(Some((sanitized, is_idr)))
            }
        }
    }

    /// Hardware-accelerated H.264 Decoder (D3D11VA/DXVA2 + automatic SW fallback)
    /// for ultra-lightweight Student Agent broadcast playback (< 3% CPU on 10-year-old PCs).
    pub struct MfH264Decoder {
        mft: IMFTransform,
        pub is_hardware: bool,
    }

    impl MfH264Decoder {
        pub fn new(width: u32, height: u32) -> Result<Self, String> {
            unsafe {
                let (mft, is_hardware) = activate_mft(
                    MFT_CATEGORY_VIDEO_DECODER,
                    MFVideoFormat_H264,
                    MFVideoFormat_NV12,
                )?;

                let in_type = MFCreateMediaType().map_err(|e| e.to_string())?;
                in_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                    .map_err(|e| e.to_string())?;
                in_type
                    .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
                    .map_err(|e| e.to_string())?;
                mft.SetInputType(0, &in_type, 0)
                    .map_err(|e| format!("Decoder SetInputType(H264): {e}"))?;

                select_nv12_output_type(&mft)?;

                mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                    .map_err(|e| e.to_string())?;
                mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                    .map_err(|e| e.to_string())?;

                Ok(Self { mft, is_hardware })
            }
        }

        /// Feeds an Annex-B H.264 access unit and returns decoded NV12 pixels if available.
        /// Automatically handles `MF_E_TRANSFORM_STREAM_CHANGE` on Teacher resolution switches.
        pub fn decode_annex_b(
            &mut self,
            annex_b: &[u8],
            sample_time_100ns: i64,
        ) -> Result<Option<Vec<u8>>, String> {
            unsafe {
                let sample = create_sample_from_bytes(annex_b, sample_time_100ns, 333_333)?;
                self.mft
                    .ProcessInput(0, &sample, 0)
                    .map_err(|e| format!("Decoder ProcessInput failed: {e}"))?;

                match pull_mft_output(&self.mft) {
                    Ok(opt) => Ok(opt),
                    Err(e) if e == "STREAM_CHANGE" => {
                        select_nv12_output_type(&self.mft)?;
                        pull_mft_output(&self.mft)
                    }
                    Err(e) => Err(e),
                }
            }
        }
    }

    unsafe fn select_nv12_output_type(mft: &IMFTransform) -> Result<(), String> {
        for idx in 0..32u32 {
            if let Ok(avail) = mft.GetOutputAvailableType(0, idx) {
                if let Ok(sub) = avail.GetGUID(&MF_MT_SUBTYPE) {
                    if sub == MFVideoFormat_NV12 {
                        mft.SetOutputType(0, &avail, 0)
                            .map_err(|e| format!("Decoder SetOutputType(NV12): {e}"))?;
                        return Ok(());
                    }
                }
            } else {
                break;
            }
        }
        Err("Decoder did not expose NV12 output media type".into())
    }

    unsafe fn create_sample_from_bytes(
        bytes: &[u8],
        time_100ns: i64,
        duration_100ns: i64,
    ) -> Result<IMFSample, String> {
        let sample = MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32)
            .map_err(|e| format!("MFCreateMemoryBuffer: {e}"))?;

        let mut ptr: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut ptr, None, None)
            .map_err(|e| format!("IMFMediaBuffer::Lock: {e}"))?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        buffer.Unlock().map_err(|e| e.to_string())?;
        buffer
            .SetCurrentLength(bytes.len() as u32)
            .map_err(|e| e.to_string())?;

        sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
        sample.SetSampleTime(time_100ns).map_err(|e| e.to_string())?;
        sample
            .SetSampleDuration(duration_100ns)
            .map_err(|e| e.to_string())?;
        Ok(sample)
    }

    unsafe fn pull_mft_output(mft: &IMFTransform) -> Result<Option<Vec<u8>>, String> {
        let info = mft
            .GetOutputStreamInfo(0)
            .map_err(|e| format!("GetOutputStreamInfo: {e}"))?;

        // MFT_OUTPUT_STREAM_PROVIDES_SAMPLES = 0x100
        let provides_samples = (info.dwFlags & 0x100) != 0;
        let out_sample = if provides_samples {
            None
        } else {
            let s = MFCreateSample().map_err(|e| e.to_string())?;
            let b = MFCreateMemoryBuffer(info.cbSize.max(256 * 1024))
                .map_err(|e| e.to_string())?;
            s.AddBuffer(&b).map_err(|e| e.to_string())?;
            Some(s)
        };

        let mut out_buf = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: std::mem::ManuallyDrop::new(out_sample),
            dwStatus: 0,
            pEvents: std::mem::ManuallyDrop::new(None),
        }];
        let mut status = 0u32;

        let res = mft.ProcessOutput(0, &mut out_buf, &mut status);
        let sample_opt = std::mem::ManuallyDrop::into_inner(out_buf[0].pSample.clone());
        let _ = std::mem::ManuallyDrop::into_inner(out_buf[0].pEvents.clone());

        if let Err(e) = res {
            if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return Ok(None);
            }
            if e.code() == MF_E_TRANSFORM_STREAM_CHANGE {
                return Err("STREAM_CHANGE".into());
            }
            return Err(format!("ProcessOutput failed: {e}"));
        }

        let Some(sample) = sample_opt else {
            return Ok(None);
        };
        let contig = sample
            .ConvertToContiguousBuffer()
            .map_err(|e| format!("ConvertToContiguousBuffer: {e}"))?;

        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len = 0u32;
        contig
            .Lock(&mut ptr, None, Some(&mut cur_len))
            .map_err(|e| e.to_string())?;
        let data = std::slice::from_raw_parts(ptr, cur_len as usize).to_vec();
        contig.Unlock().map_err(|e| e.to_string())?;
        Ok(Some(data))
    }
}
