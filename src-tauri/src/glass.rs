//! Each window can only request its own client-area backdrop. No caller-
//! supplied screen coordinates, file output or full-monitor image.
use tauri::{ipc::Response, WebviewWindow};

#[tauri::command]
pub async fn launcher_surface(
    window: WebviewWindow,
    refresh: bool,
    compact: bool,
) -> Result<Response, String> {
    if window.label() != "floating-launcher" {
        return Err("Only the drawing toolbar can request glass".into());
    }
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
        let bytes = desktop::request(hwnd, refresh, compact, false, false).await?;
        Ok(Response::new(bytes))
    }
    #[cfg(not(windows))]
    {
        let _ = (refresh, compact);
        Err("Native glass unavailable".into())
    }
}

#[tauri::command]
pub async fn theme_surface(
    window: WebviewWindow,
    refresh: bool,
    stop: bool,
) -> Result<Response, String> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
        let bytes = desktop::request(hwnd, refresh, false, true, stop).await?;
        Ok(Response::new(bytes))
    }
    #[cfg(not(windows))]
    {
        let _ = (refresh, stop);
        Err("Native glass unavailable".into())
    }
}

#[cfg(windows)]
mod desktop {
    use std::{
        ffi::c_void,
        mem::{size_of, zeroed},
        ptr::null_mut,
        sync::{mpsc, OnceLock},
        time::{Duration, Instant},
    };
    use tokio::sync::oneshot;
    use windows::{
        core::{Interface, PCSTR},
        Win32::{
            Foundation::RECT as WRECT,
            Graphics::{
                Direct3D::{
                    Fxc::D3DCompile, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                },
                Direct3D11::*,
                Dxgi::{
                    Common::{
                        DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY,
                        DXGI_SAMPLE_DESC,
                    },
                    IDXGIAdapter, IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication,
                    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_INVALID_CALL, DXGI_ERROR_NOT_FOUND,
                    DXGI_ERROR_SESSION_DISCONNECTED, DXGI_ERROR_WAIT_TIMEOUT,
                    DXGI_OUTDUPL_FRAME_INFO,
                },
            },
        },
    };
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    };

    const HLSL_DOWNSAMPLE: &[u8] = br#"
cbuffer Crop : register(b0) {
    float4 uvRect;
    float2 halfTexel;
    float2 _pad;
};
struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};
VSOut vs_main(uint id : SV_VertexID) {
    VSOut o;
    float2 p = float2((id << 1) & 2, id & 2);
    o.pos = float4(p * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    o.uv = uvRect.xy + p * uvRect.zw;
    return o;
}
Texture2D srcTex : register(t0);
SamplerState linSmp : register(s0);
float4 ps_main(VSOut i) : SV_TARGET {
    float2 d = halfTexel;
    float3 c = srcTex.Sample(linSmp, i.uv + float2(-d.x, -d.y)).rgb
             + srcTex.Sample(linSmp, i.uv + float2( d.x, -d.y)).rgb
             + srcTex.Sample(linSmp, i.uv + float2(-d.x,  d.y)).rgb
             + srcTex.Sample(linSmp, i.uv + float2( d.x,  d.y)).rgb;
    return float4(c * 0.25, 1.0);
}
"#;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CropConstants {
        uv_rect: [f32; 4],
        half_texel: [f32; 2],
        _pad: [f32; 2],
    }

    struct Request {
        hwnd: usize,
        refresh: bool,
        compact: bool,
        stop: bool,
        reply: oneshot::Sender<Vec<u8>>,
    }

    // The DC, DIB, and D3D11 immediate context never cross threads. One pending
    // request at most, and no work at all when the webview stops asking for frames.
    pub(super) async fn request(
        hwnd: usize,
        refresh: bool,
        compact: bool,
        main: bool,
        stop: bool,
    ) -> Result<Vec<u8>, String> {
        static TOOLBAR: OnceLock<mpsc::SyncSender<Request>> = OnceLock::new();
        static THEME: OnceLock<mpsc::SyncSender<Request>> = OnceLock::new();
        let queue = if main { &THEME } else { &TOOLBAR };
        let worker = queue.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Request>(1);
            std::thread::spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut sampler = Sampler::default();
                    sampler.main = main;
                    let mut job = first;
                    loop {
                        if job.stop {
                            sampler.release();
                            let _ = job.reply.send(vec![0]);
                            break;
                        }
                        let data = sampler.frame(job.hwnd as HWND, job.refresh, job.compact);
                        let _ = job.reply.send(data);
                        // Release exclusion even if the webview reloads or crashes.
                        match rx.recv_timeout(Duration::from_secs(1)) {
                            Ok(next) => job = next,
                            Err(_) => break,
                        }
                    }
                }
            });
            tx
        });
        let (reply, rx) = oneshot::channel();
        worker
            .try_send(Request {
                hwnd,
                refresh,
                compact,
                stop,
                reply,
            })
            .map_err(|_| "Glass busy")?;
        rx.await.map_err(|_| "Glass stopped".into())
    }

    fn write_header(out: &mut Vec<u8>, width: i32, height: i32, origin: Option<(i32, i32)>) {
        out.extend_from_slice(&(width as u16).to_le_bytes());
        out.extend_from_slice(&(height as u16).to_le_bytes());
        if let Some((ox, oy)) = origin {
            out.extend_from_slice(&ox.to_le_bytes());
            out.extend_from_slice(&oy.to_le_bytes());
        }
    }

    #[derive(Clone, Copy)]
    struct CaptureRect {
        pos: POINT,
        w: i32,
        h: i32,
        dst_w: i32,
        dst_h: i32,
    }

    fn encode_bgra_bytes(
        out: &mut Vec<u8>,
        src: &[u8],
        raw_bgra: bool,
        width: i32,
        height: i32,
        origin: Option<(i32, i32)>,
    ) {
        let header_len = if origin.is_some() { 12 } else { 4 };
        out.reserve(header_len + src.len());
        write_header(out, width, height, origin);
        if raw_bgra {
            // Main theme shader swizzles BGRA -> RGB on the GPU.
            out.extend_from_slice(src);
        } else {
            for chunk in src.as_chunks::<4>().0 {
                out.extend_from_slice(&[chunk[2], chunk[1], chunk[0], 255]);
            }
        }
    }

    struct DxgiCapture {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        duplication: IDXGIOutputDuplication,
        desktop_coords: WRECT,
        desktop_tex: Option<ID3D11Texture2D>,
        desktop_srv: Option<ID3D11ShaderResourceView>,
        desktop_w: u32,
        desktop_h: u32,
        desktop_fmt: DXGI_FORMAT,
        has_desktop: bool,
        vs: ID3D11VertexShader,
        ps: ID3D11PixelShader,
        sampler: ID3D11SamplerState,
        cbuffer: ID3D11Buffer,
        rt_tex: Option<ID3D11Texture2D>,
        rt_view: Option<ID3D11RenderTargetView>,
        staging_tex: Option<ID3D11Texture2D>,
        dst_w: u32,
        dst_h: u32,
        scratch: Vec<u8>,
        previous: Vec<u8>,
        last_crop: (i32, i32, i32, i32, u32, u32),
        desktop_revision: u64,
        last_revision: u64,
    }

    impl DxgiCapture {
        fn new_for_rect(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
            unsafe {
                let mut device: Option<ID3D11Device> = None;
                let mut context: Option<ID3D11DeviceContext> = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&[D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .ok()?;
                let device = device?;
                let context = context?;
                let dxgi_device: IDXGIDevice = device.cast().ok()?;
                let adapter: IDXGIAdapter = dxgi_device.GetAdapter().ok()?;

                let mut chosen: Option<(IDXGIOutput1, WRECT)> = None;
                let mut i = 0u32;
                loop {
                    let output = match adapter.EnumOutputs(i) {
                        Ok(o) => o,
                        Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                        Err(_) => break,
                    };
                    i += 1;
                    let Ok(desc) = output.GetDesc() else {
                        continue;
                    };
                    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
                        continue;
                    }
                    let dc = desc.DesktopCoordinates;
                    if left >= dc.left && top >= dc.top && right <= dc.right && bottom <= dc.bottom {
                        if let Ok(out1) = output.cast::<IDXGIOutput1>() {
                            chosen = Some((out1, dc));
                            break;
                        }
                    }
                }
                let (out1, desktop_coords) = chosen?;
                let duplication = out1.DuplicateOutput(&device).ok()?;

                let (vs, ps) = compile_shaders(&device)?;
                let sampler_desc = D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                let mut sampler: Option<ID3D11SamplerState> = None;
                device
                    .CreateSamplerState(&sampler_desc, Some(&mut sampler))
                    .ok()?;

                let cb_desc = D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<CropConstants>() as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    ..Default::default()
                };
                let mut cbuffer: Option<ID3D11Buffer> = None;
                device
                    .CreateBuffer(&cb_desc, None, Some(&mut cbuffer))
                    .ok()?;

                Some(Self {
                    device,
                    context,
                    duplication,
                    desktop_coords,
                    desktop_tex: None,
                    desktop_srv: None,
                    desktop_w: 0,
                    desktop_h: 0,
                    desktop_fmt: DXGI_FORMAT_B8G8R8A8_UNORM,
                    has_desktop: false,
                    vs,
                    ps,
                    sampler: sampler?,
                    cbuffer: cbuffer?,
                    rt_tex: None,
                    rt_view: None,
                    staging_tex: None,
                    dst_w: 0,
                    dst_h: 0,
                    scratch: Vec::new(),
                    previous: Vec::new(),
                    last_crop: (0, 0, 0, 0, 0, 0),
                    desktop_revision: 0,
                    last_revision: 0,
                })
            }
        }

        fn contains(&self, left: i32, top: i32, right: i32, bottom: i32) -> bool {
            let dc = self.desktop_coords;
            left >= dc.left && top >= dc.top && right <= dc.right && bottom <= dc.bottom
        }

        fn ensure_targets(&mut self, dst_w: u32, dst_h: u32) -> Option<()> {
            if self.dst_w == dst_w && self.dst_h == dst_h && self.rt_view.is_some() {
                return Some(());
            }
            unsafe {
                let rt_desc = D3D11_TEXTURE2D_DESC {
                    Width: dst_w,
                    Height: dst_h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                };
                let mut rt_tex: Option<ID3D11Texture2D> = None;
                self.device
                    .CreateTexture2D(&rt_desc, None, Some(&mut rt_tex))
                    .ok()?;
                let rt_tex = rt_tex?;
                let mut rt_view: Option<ID3D11RenderTargetView> = None;
                self.device
                    .CreateRenderTargetView(&rt_tex, None, Some(&mut rt_view))
                    .ok()?;

                let st_desc = D3D11_TEXTURE2D_DESC {
                    Width: dst_w,
                    Height: dst_h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                };
                let mut staging_tex: Option<ID3D11Texture2D> = None;
                self.device
                    .CreateTexture2D(&st_desc, None, Some(&mut staging_tex))
                    .ok()?;

                self.rt_tex = Some(rt_tex);
                self.rt_view = Some(rt_view?);
                self.staging_tex = Some(staging_tex?);
                self.dst_w = dst_w;
                self.dst_h = dst_h;
                Some(())
            }
        }

        /// Returns:
        /// - `Ok(Some(bytes))` for a new frame (or empty vec if unchanged)
        /// - `Ok(None)` if no desktop frame has been acquired yet (fall back to GDI for this frame)
        /// - `Err(())` if DXGI access was lost and the duplicator should be dropped
        fn read(
            &mut self,
            cap: CaptureRect,
            refresh: bool,
            raw_bgra: bool,
            origin: Option<(i32, i32)>,
        ) -> Result<Option<Vec<u8>>, ()> {
            let CaptureRect {
                pos,
                w,
                h,
                dst_w,
                dst_h,
            } = cap;
            unsafe {
                let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource = None;
                let timeout = if self.has_desktop { 0 } else { 40 };
                match self
                    .duplication
                    .AcquireNextFrame(timeout, &mut frame_info, &mut resource)
                {
                    Ok(()) => {
                        let image_changed =
                            !self.has_desktop || frame_info.LastPresentTime != 0;
                        if image_changed {
                            let copy_res = (|| -> Option<()> {
                                let acquired: ID3D11Texture2D = resource?.cast().ok()?;
                                let mut desc = D3D11_TEXTURE2D_DESC::default();
                                acquired.GetDesc(&mut desc);
                                if self.desktop_w != desc.Width
                                    || self.desktop_h != desc.Height
                                    || self.desktop_fmt != desc.Format
                                    || self.desktop_tex.is_none()
                                {
                                    let cache_desc = D3D11_TEXTURE2D_DESC {
                                        Width: desc.Width,
                                        Height: desc.Height,
                                        MipLevels: 1,
                                        ArraySize: 1,
                                        Format: desc.Format,
                                        SampleDesc: DXGI_SAMPLE_DESC {
                                            Count: 1,
                                            Quality: 0,
                                        },
                                        Usage: D3D11_USAGE_DEFAULT,
                                        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                                        ..Default::default()
                                    };
                                    let mut tex: Option<ID3D11Texture2D> = None;
                                    self.device
                                        .CreateTexture2D(&cache_desc, None, Some(&mut tex))
                                        .ok()?;
                                    let tex = tex?;
                                    let mut srv: Option<ID3D11ShaderResourceView> = None;
                                    self.device
                                        .CreateShaderResourceView(&tex, None, Some(&mut srv))
                                        .ok()?;
                                    self.desktop_tex = Some(tex);
                                    self.desktop_srv = Some(srv?);
                                    self.desktop_w = desc.Width;
                                    self.desktop_h = desc.Height;
                                    self.desktop_fmt = desc.Format;
                                }
                                if let Some(tex) = &self.desktop_tex {
                                    self.context.CopyResource(tex, &acquired);
                                    self.has_desktop = true;
                                    self.desktop_revision = self.desktop_revision.wrapping_add(1);
                                }
                                Some(())
                            })();
                            let _ = self.duplication.ReleaseFrame();
                            if copy_res.is_none() {
                                return Err(());
                            }
                        } else {
                            let _ = self.duplication.ReleaseFrame();
                        }
                    }
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                        if !self.has_desktop {
                            return Ok(None);
                        }
                    }
                    Err(e)
                        if e.code() == DXGI_ERROR_ACCESS_LOST
                            || e.code() == DXGI_ERROR_SESSION_DISCONNECTED
                            || e.code() == DXGI_ERROR_INVALID_CALL =>
                    {
                        return Err(());
                    }
                    Err(_) => return Err(()),
                }

                let dst_wu = dst_w as u32;
                let dst_hu = dst_h as u32;
                let crop = (pos.x, pos.y, w, h, dst_wu, dst_hu);
                // If neither desktop pixels nor window crop changed, skip GPU pass entirely.
                if !refresh && self.desktop_revision == self.last_revision && self.last_crop == crop {
                    return Ok(Some(Vec::new()));
                }

                if self.ensure_targets(dst_wu, dst_hu).is_none() {
                    return Err(());
                }

                let inv_dw = 1.0 / (self.desktop_w as f32);
                let inv_dh = 1.0 / (self.desktop_h as f32);
                let rel_x = (pos.x - self.desktop_coords.left) as f32;
                let rel_y = (pos.y - self.desktop_coords.top) as f32;
                let scale_x = w as f32 / dst_w as f32;
                let scale_y = h as f32 / dst_h as f32;
                let half_tx = if scale_x > 1.05 { 0.25 * (scale_x - 1.0) * inv_dw } else { 0.0 };
                let half_ty = if scale_y > 1.05 { 0.25 * (scale_y - 1.0) * inv_dh } else { 0.0 };
                let constants = CropConstants {
                    uv_rect: [
                        rel_x * inv_dw,
                        rel_y * inv_dh,
                        w as f32 * inv_dw,
                        h as f32 * inv_dh,
                    ],
                    half_texel: [half_tx, half_ty],
                    _pad: [0.0, 0.0],
                };
                let mut mapped_cb = D3D11_MAPPED_SUBRESOURCE::default();
                if self
                    .context
                    .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped_cb))
                    .is_err()
                {
                    return Err(());
                }
                *(mapped_cb.pData.cast::<CropConstants>()) = constants;
                self.context.Unmap(&self.cbuffer, 0);

                let vp = D3D11_VIEWPORT {
                    TopLeftX: 0.0,
                    TopLeftY: 0.0,
                    Width: dst_w as f32,
                    Height: dst_h as f32,
                    MinDepth: 0.0,
                    MaxDepth: 1.0,
                };
                let rtv = self.rt_view.as_ref().unwrap();
                let srv = self.desktop_srv.as_ref().unwrap();
                let rt_tex = self.rt_tex.as_ref().unwrap();
                let staging = self.staging_tex.as_ref().unwrap();

                self.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                self.context.IASetInputLayout(None);
                self.context.VSSetShader(&self.vs, None);
                self.context.VSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
                self.context.PSSetShader(&self.ps, None);
                self.context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
                self.context.PSSetShaderResources(0, Some(&[Some(srv.clone())]));
                self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                self.context.RSSetViewports(Some(&[vp]));
                self.context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                self.context.Draw(3, 0);
                // Unbind SRV to avoid hazards with future CopyResource.
                self.context.PSSetShaderResources(0, Some(&[None]));
                self.context.CopyResource(staging, rt_tex);

                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if self
                    .context
                    .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .is_err()
                {
                    return Err(());
                }

                let row_bytes = (dst_wu * 4) as usize;
                let total_bytes = row_bytes * dst_hu as usize;
                self.scratch.resize(total_bytes, 0);
                let pitch = mapped.RowPitch as usize;
                let src_base = mapped.pData.cast::<u8>();
                if pitch == row_bytes {
                    let slice = std::slice::from_raw_parts(src_base, total_bytes);
                    self.scratch.copy_from_slice(slice);
                } else {
                    for y in 0..dst_hu as usize {
                        let src_row = std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
                        let dst_row = &mut self.scratch[y * row_bytes..(y + 1) * row_bytes];
                        dst_row.copy_from_slice(src_row);
                    }
                }
                self.context.Unmap(staging, 0);

                self.last_revision = self.desktop_revision;
                self.last_crop = crop;

                if !refresh && self.scratch == self.previous {
                    return Ok(Some(Vec::new()));
                }
                if self.previous.len() == self.scratch.len() {
                    self.previous.copy_from_slice(&self.scratch);
                } else {
                    self.previous.clear();
                    self.previous.extend_from_slice(&self.scratch);
                }

                let mut out = Vec::new();
                encode_bgra_bytes(&mut out, &self.scratch, raw_bgra, dst_w, dst_h, origin);
                Ok(Some(out))
            }
        }
    }

    fn compile_shaders(device: &ID3D11Device) -> Option<(ID3D11VertexShader, ID3D11PixelShader)> {
        unsafe {
            let mut vs_blob = None;
            D3DCompile(
                HLSL_DOWNSAMPLE.as_ptr().cast::<c_void>(),
                HLSL_DOWNSAMPLE.len(),
                PCSTR::null(),
                None,
                None,
                PCSTR(c"vs_main".as_ptr().cast()),
                PCSTR(c"vs_4_0".as_ptr().cast()),
                0,
                0,
                &mut vs_blob,
                None,
            )
            .ok()?;
            let vs_blob = vs_blob?;
            let vs_bytes =
                std::slice::from_raw_parts(vs_blob.GetBufferPointer().cast::<u8>(), vs_blob.GetBufferSize());
            let mut vs: Option<ID3D11VertexShader> = None;
            device.CreateVertexShader(vs_bytes, None, Some(&mut vs)).ok()?;

            let mut ps_blob = None;
            D3DCompile(
                HLSL_DOWNSAMPLE.as_ptr().cast::<c_void>(),
                HLSL_DOWNSAMPLE.len(),
                PCSTR::null(),
                None,
                None,
                PCSTR(c"ps_main".as_ptr().cast()),
                PCSTR(c"ps_4_0".as_ptr().cast()),
                0,
                0,
                &mut ps_blob,
                None,
            )
            .ok()?;
            let ps_blob = ps_blob?;
            let ps_bytes =
                std::slice::from_raw_parts(ps_blob.GetBufferPointer().cast::<u8>(), ps_blob.GetBufferSize());
            let mut ps: Option<ID3D11PixelShader> = None;
            device.CreatePixelShader(ps_bytes, None, Some(&mut ps)).ok()?;

            Some((vs?, ps?))
        }
    }

    struct Tile {
        dc: HDC,
        dib: HBITMAP,
        old: HGDIOBJ,
        bits: *mut u32,
        width: i32,
        height: i32,
        previous: Vec<u32>,
    }

    impl Drop for Tile {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                DeleteObject(self.dib);
                DeleteDC(self.dc);
            }
        }
    }

    impl Tile {
        fn new(width: i32, height: i32) -> Option<Self> {
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                let mut info: BITMAPINFO = zeroed();
                info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = width;
                info.bmiHeader.biHeight = -height;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut bits = null_mut();
                let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if dib.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old = SelectObject(dc, dib);
                if old.is_null() || bits.is_null() {
                    DeleteDC(dc);
                    DeleteObject(dib);
                    return None;
                }
                Some(Self {
                    dc,
                    dib,
                    old,
                    bits: bits.cast(),
                    width,
                    height,
                    previous: Vec::new(),
                })
            }
        }

        fn read(
            &mut self,
            pos: POINT,
            w: i32,
            h: i32,
            refresh: bool,
            raw_bgra: bool,
            origin: Option<(i32, i32)>,
        ) -> Option<Vec<u8>> {
            unsafe {
                let src = GetDC(null_mut());
                if src.is_null() {
                    return None;
                }
                let ok = if (w, h) == (self.width, self.height) {
                    BitBlt(self.dc, 0, 0, w, h, src, pos.x, pos.y, SRCCOPY | CAPTUREBLT)
                } else {
                    StretchBlt(
                        self.dc,
                        0,
                        0,
                        self.width,
                        self.height,
                        src,
                        pos.x,
                        pos.y,
                        w,
                        h,
                        SRCCOPY | CAPTUREBLT,
                    )
                };
                ReleaseDC(null_mut(), src);
                if ok == 0 || GdiFlush() == 0 {
                    return None;
                }
                // GDI has finished writing the top-down, 32-bit DIB.
                let pixels =
                    std::slice::from_raw_parts(self.bits, (self.width * self.height) as usize);
                if !refresh && pixels == self.previous.as_slice() {
                    return Some(Vec::new());
                }
                if self.previous.len() == pixels.len() {
                    self.previous.copy_from_slice(pixels);
                } else {
                    self.previous.clear();
                    self.previous.extend_from_slice(pixels);
                }
                let byte_len = pixels.len() * 4;
                let raw_bytes = std::slice::from_raw_parts(self.bits.cast::<u8>(), byte_len);
                let mut out = Vec::new();
                encode_bgra_bytes(&mut out, raw_bytes, raw_bgra, self.width, self.height, origin);
                Some(out)
            }
        }
    }

    #[derive(Default)]
    struct Sampler {
        main: bool,
        excluded: usize,
        dxgi: Option<DxgiCapture>,
        dxgi_retry_at: Option<Instant>,
        tile: Option<Tile>,
    }

    impl Drop for Sampler {
        fn drop(&mut self) {
            self.release();
        }
    }

    impl Sampler {
        fn release(&mut self) {
            self.dxgi = None;
            self.dxgi_retry_at = None;
            self.tile = None;
            if self.main && self.excluded != 0 {
                unsafe {
                    SetWindowDisplayAffinity(self.excluded as HWND, WDA_NONE);
                }
                self.excluded = 0;
            }
        }

        fn try_dxgi(
            &mut self,
            cap: CaptureRect,
            refresh: bool,
            origin: Option<(i32, i32)>,
        ) -> Option<Vec<u8>> {
            let (left, top, right, bottom) = (cap.pos.x, cap.pos.y, cap.pos.x + cap.w, cap.pos.y + cap.h);
            if let Some(cap) = &self.dxgi {
                if !cap.contains(left, top, right, bottom) {
                    self.dxgi = None;
                }
            }
            if self.dxgi.is_none() {
                if self.dxgi_retry_at.is_some_and(|t| Instant::now() < t) {
                    return None;
                }
                match DxgiCapture::new_for_rect(left, top, right, bottom) {
                    Some(cap) => {
                        self.dxgi = Some(cap);
                        self.dxgi_retry_at = None;
                    }
                    None => {
                        self.dxgi_retry_at = Some(Instant::now() + Duration::from_secs(3));
                        return None;
                    }
                }
            }
            match self
                .dxgi
                .as_mut()
                .unwrap()
                .read(cap, refresh, self.main, origin)
            {
                Ok(Some(bytes)) => Some(bytes),
                Ok(None) => None, // No initial DXGI frame yet; GDI fallback for this frame.
                Err(()) => {
                    self.dxgi = None;
                    self.dxgi_retry_at = Some(Instant::now() + Duration::from_secs(2));
                    None
                }
            }
        }

        fn frame(&mut self, hwnd: HWND, refresh: bool, compact: bool) -> Vec<u8> {
            // Empty = unchanged, one byte = hidden (0) or unavailable (1).
            // Never sample if the OS cannot exclude our own glass.
            unsafe {
                if IsWindowVisible(hwnd) == 0
                    || IsIconic(hwnd) != 0
                    || (self.main && GetForegroundWindow() != hwnd)
                {
                    self.release();
                    return vec![0];
                }
                if self.excluded != hwnd as usize {
                    if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0 {
                        return vec![1];
                    }
                    self.excluded = hwnd as usize;
                    windows_sys::Win32::Graphics::Dwm::DwmFlush();
                }
                let mut rect: RECT = zeroed();
                let mut pos: POINT = zeroed();
                if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut pos) == 0 {
                    return vec![1];
                }
                let origin = if self.main {
                    let mut wr: RECT = zeroed();
                    if GetWindowRect(hwnd, &mut wr) != 0 {
                        Some((wr.left, wr.top))
                    } else {
                        Some((pos.x, pos.y))
                    }
                } else {
                    None
                };
                let (mut w, h) = (rect.right, rect.bottom);
                if w <= 0
                    || h <= 0
                    || w > 16384
                    || h > 16384
                    || (!self.main && (w > 4096 || h > 1024 || w * h > 1_600_000))
                {
                    return vec![1];
                }
                // Some Windows builds enforce a 136 px minimum window.
                // Only the centred 56 x 228 CSS px rail needs a backdrop.
                if compact {
                    let strip = w.min((h * 56 + 114) / 228).max(1);
                    pos.x += (w - strip) / 2;
                    w = strip;
                }
                let (max_w, max_h) = if self.main {
                    (1440., 900.)
                } else {
                    (1045., 342.)
                };
                let scale = (w as f64 / max_w).max(h as f64 / max_h).max(1.);
                let size = (
                    (w as f64 / scale).round() as i32,
                    (h as f64 / scale).round() as i32,
                );
                // Prefer GPU DXGI Desktop Duplication with bilinear/area downscaling.
                // Falls back cleanly to GDI (multi-monitor span, RDP, DXGI lost/unavailable).
                let cap = CaptureRect {
                    pos,
                    w,
                    h,
                    dst_w: size.0,
                    dst_h: size.1,
                };
                if let Some(bytes) = self.try_dxgi(cap, refresh, origin) {
                    return bytes;
                }
                if self.tile.as_ref().map(|t| (t.width, t.height)) != Some(size) {
                    self.tile = Tile::new(size.0, size.1);
                }
                self.tile
                    .as_mut()
                    .and_then(|t| t.read(pos, w, h, refresh, self.main, origin))
                    .unwrap_or_else(|| vec![1])
            }
        }
    }

    // Requires an unlocked interactive desktop. The probe covers its own
    // sample rectangle with two solid-color test windows, not user content.
    #[test]
    #[ignore]
    fn live_surface() {
        unsafe {
            use windows_sys::Win32::Graphics::Dwm::DwmFlush;
            struct Window(HWND);
            impl Drop for Window {
                fn drop(&mut self) {
                    unsafe {
                        DestroyWindow(self.0);
                    }
                }
            }
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let make = |x, y, w, h, style| {
                let hwnd = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | style,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                assert!(!hwnd.is_null());
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    w,
                    h,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
                UpdateWindow(hwnd);
                Window(hwnd)
            };
            let paint = |wnd: &Window, rgb| {
                let brush = CreateSolidBrush(rgb);
                let dc = GetDC(wnd.0);
                let mut rect = zeroed();
                GetClientRect(wnd.0, &mut rect);
                FillRect(dc, &rect, brush);
                ReleaseDC(wnd.0, dc);
                DeleteObject(brush);
                GdiFlush();
                DwmFlush();
            };
            let back = make(100, 100, 220, 300, 0);
            let front = make(140, 125, 136, 228, WS_EX_NOREDIRECTIONBITMAP);
            paint(&back, 0x0000ff);
            let mut sampler = Sampler::default();
            let frame = sampler.frame(front.0, true, true);
            assert_eq!(frame.len(), 56 * 228 * 4 + 4);
            let i = 4 + 4 * (56 * 110 + 28);
            assert_eq!(&frame[i..i + 4], &[255, 0, 0, 255]);
            assert!(sampler.frame(front.0, false, true).is_empty());
            paint(&back, 0xff0000);
            let mut frame = sampler.frame(front.0, false, true);
            for _ in 0..5 {
                if !frame.is_empty() && &frame[i..i + 4] == &[0, 0, 255, 255] {
                    break;
                }
                DwmFlush();
                frame = sampler.frame(front.0, false, true);
            }
            assert_eq!(&frame[i..i + 4], &[0, 0, 255, 255]);
            let start = std::time::Instant::now();
            let mut payload = frame.len();
            for _ in 0..120 {
                payload += sampler.frame(front.0, false, true).len();
            }
            assert_eq!(payload, frame.len());
            eprintln!(
                "121 static frames ({}): {} bytes vs {} without dedup, elapsed {:?}",
                if sampler.dxgi.is_some() { "DXGI" } else { "GDI" },
                payload,
                frame.len() * 121,
                start.elapsed()
            );
            ShowWindow(front.0, SW_HIDE);
            assert_eq!(sampler.frame(front.0, false, true), vec![0]);
        }
    }
}
