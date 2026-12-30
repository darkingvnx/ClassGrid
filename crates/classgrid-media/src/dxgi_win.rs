//! Native Windows DXGI Desktop Duplication capture engine with automatic
//! UAC / Winlogon Secure Desktop recovery (`DXGI_ERROR_ACCESS_LOST`).

#[cfg(windows)]
pub mod dxgi_win {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
        D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::{
        IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST,
        DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    };
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenInputDesktop, SetThreadDesktop, DESKTOP_ACCESS_FLAGS,
        DESKTOP_CONTROL_FLAGS,
    };

    /// Result of attempting to acquire the next desktop frame from DXGI.
    pub enum CaptureOutcome {
        /// New BGRA8888 frame captured (`width`, `height`, tightly packed `bgra` pixels).
        Frame {
            width: u32,
            height: u32,
            bgra: Vec<u8>,
        },
        /// Desktop did not change within `timeout_ms` (emit 0 bytes, 0% encode CPU).
        Unchanged,
        /// UAC prompt, Lock screen, display mode change, or Secure Desktop switch occurred.
        /// Caller must invoke `switch_thread_to_active_input_desktop()` and reinitialize.
        AccessLost,
    }

    /// Switches the calling capture thread onto whichever Windows Desktop currently holds
    /// user input (`Default` OR `Winlogon` during UAC / Ctrl+Alt+Del). Requires `SYSTEM` token.
    pub fn switch_thread_to_active_input_desktop() -> Result<(), String> {
        unsafe {
            let desk = OpenInputDesktop(
                DESKTOP_CONTROL_FLAGS(0),
                false,
                DESKTOP_ACCESS_FLAGS(0x01FF),
            )
                .map_err(|e| format!("OpenInputDesktop failed: {e}"))?;
            let res = SetThreadDesktop(desk)
                .map_err(|e| format!("SetThreadDesktop failed: {e}"));
            let _ = CloseDesktop(desk);
            res
        }
    }

    pub struct DxgiDuplicator {
        pub device: ID3D11Device,
        pub context: ID3D11DeviceContext,
        pub duplication: IDXGIOutputDuplication,
        staging: Option<ID3D11Texture2D>,
        staging_w: u32,
        staging_h: u32,
        output_index: u32,
    }

    impl DxgiDuplicator {
        pub fn new(output_index: u32) -> Result<Self, String> {
            let _ = switch_thread_to_active_input_desktop();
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
                    staging: None,
                    staging_w: 0,
                    staging_h: 0,
                    output_index,
                })
            }
        }

        /// Re-initializes DXGI after `CaptureOutcome::AccessLost` (e.g., UAC Secure Desktop).
        pub fn recover_after_desktop_switch(&mut self) -> Result<(), String> {
            let fresh = Self::new(self.output_index)?;
            *self = fresh;
            Ok(())
        }

        /// Acquires the next changed desktop frame as tightly-packed BGRA8888 pixels.
        /// Properly handles `DXGI_ERROR_WAIT_TIMEOUT` and `DXGI_ERROR_ACCESS_LOST`.
        pub fn acquire_frame_bgra(&mut self, timeout_ms: u32) -> Result<CaptureOutcome, String> {
            unsafe {
                let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut desktop_resource = None;

                let hr = self.duplication.AcquireNextFrame(
                    timeout_ms,
                    &mut frame_info,
                    &mut desktop_resource,
                );

                if let Err(e) = hr {
                    if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                        return Ok(CaptureOutcome::Unchanged);
                    }
                    if e.code() == DXGI_ERROR_ACCESS_LOST {
                        return Ok(CaptureOutcome::AccessLost);
                    }
                    return Err(format!("AcquireNextFrame failed: {e}"));
                }

                // Always release the DXGI frame before returning
                let result = (|| -> Result<CaptureOutcome, String> {
                    if frame_info.AccumulatedFrames == 0 {
                        return Ok(CaptureOutcome::Unchanged);
                    }
                    let res = desktop_resource.ok_or("desktop resource was None")?;
                    let gpu_tex: ID3D11Texture2D = res
                        .cast()
                        .map_err(|e| format!("cast ID3D11Texture2D failed: {e}"))?;

                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    gpu_tex.GetDesc(&mut desc);
                    let w = desc.Width;
                    let h = desc.Height;

                    // Lazily allocate or resize CPU-readable staging texture
                    if self.staging.is_none() || self.staging_w != w || self.staging_h != h {
                        desc.Usage = D3D11_USAGE_STAGING;
                        desc.BindFlags = 0;
                        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                        desc.MiscFlags = 0;
                        let mut stg = None;
                        self.device
                            .CreateTexture2D(&desc, None, Some(&mut stg))
                            .map_err(|e| format!("CreateTexture2D(staging) failed: {e}"))?;
                        self.staging = stg;
                        self.staging_w = w;
                        self.staging_h = h;
                    }

                    let staging = self.staging.as_ref().unwrap();
                    let dst_res: ID3D11Resource = staging.cast().map_err(|e| e.to_string())?;
                    let src_res: ID3D11Resource = gpu_tex.cast().map_err(|e| e.to_string())?;
                    self.context.CopyResource(&dst_res, &src_res);

                    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                    self.context
                        .Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                        .map_err(|e| format!("ID3D11DeviceContext::Map failed: {e}"))?;

                    let row_bytes = (w as usize) * 4;
                    let mut out = vec![0u8; row_bytes * (h as usize)];
                    let src_base = mapped.pData as *const u8;
                    let pitch = mapped.RowPitch as usize;
                    for y in 0..(h as usize) {
                        let src_slice =
                            std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
                        out[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src_slice);
                    }
                    self.context.Unmap(&dst_res, 0);

                    Ok(CaptureOutcome::Frame {
                        width: w,
                        height: h,
                        bgra: out,
                    })
                })();

                let _ = self.duplication.ReleaseFrame();
                result
            }
        }
    }
}
