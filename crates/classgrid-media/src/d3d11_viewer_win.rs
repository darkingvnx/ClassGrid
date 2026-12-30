//! Lightweight Direct3D 11 `IDXGISwapChain1` Broadcast Viewer for `ClassGrid.SessionHost.exe`.
//! Renders incoming decoded frames directly to a native Win32 HWND without WebView2 or GDI overhead.

#[cfg(windows)]
pub mod viewer_win {
    use windows::core::Interface;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
    };
    use windows::Win32::Graphics::Dxgi::{
        IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH,
        DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    };

    /// Hardware-accelerated Direct3D 11 SwapChain viewer bound to a Win32 HWND.
    pub struct D3D11BroadcastViewer {
        _device: ID3D11Device,
        context: ID3D11DeviceContext,
        swap_chain: IDXGISwapChain1,
        width: u32,
        height: u32,
    }

    impl D3D11BroadcastViewer {
        pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self, String> {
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
                .map_err(|e| format!("D3D11CreateDevice(viewer) failed: {e}"))?;

                let device = device.ok_or("D3D11 device None")?;
                let context = context.ok_or("D3D11 context None")?;

                let dxgi_dev: IDXGIDevice = device.cast().map_err(|e| e.to_string())?;
                let adapter = dxgi_dev.GetAdapter().map_err(|e| e.to_string())?;
                let factory: IDXGIFactory2 =
                    adapter.GetParent().map_err(|e| format!("GetParent(IDXGIFactory2): {e}"))?;

                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    Stereo: false.into(),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    Flags: 0,
                };

                let swap_chain = factory
                    .CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)
                    .map_err(|e| format!("CreateSwapChainForHwnd failed: {e}"))?;

                Ok(Self {
                    _device: device,
                    context,
                    swap_chain,
                    width,
                    height,
                })
            }
        }

        /// Uploads a BGRA8888 frame to the swap chain backbuffer and presents immediately.
        pub fn present_bgra(&self, bgra: &[u8]) -> Result<(), String> {
            let expected = (self.width as usize) * (self.height as usize) * 4;
            if bgra.len() < expected {
                return Err("BGRA frame smaller than viewer swapchain dimensions".into());
            }
            unsafe {
                let backbuffer: ID3D11Texture2D = self
                    .swap_chain
                    .GetBuffer(0)
                    .map_err(|e| format!("GetBuffer(0) failed: {e}"))?;
                let dst: ID3D11Resource = backbuffer.cast().map_err(|e| e.to_string())?;
                self.context.UpdateSubresource(
                    &dst,
                    0,
                    None,
                    bgra.as_ptr().cast(),
                    self.width * 4,
                    0,
                );
                self.swap_chain
                    .Present(0, DXGI_PRESENT(0))
                    .ok()
                    .map_err(|e| format!("SwapChain Present failed: {e}"))?;
                Ok(())
            }
        }
    }
}
