//! Each window can only request its own client-area backdrop. No caller-
//! supplied screen coordinates, file output or full-monitor image.
use tauri::{ipc::Response, WebviewWindow};

#[tauri::command]
pub async fn launcher_surface(
    window: WebviewWindow,
    refresh: bool,
    compact: bool,
    stop: Option<bool>,
) -> Result<Response, String> {
    if window.label() != "floating-launcher" {
        return Err("Only the drawing toolbar can request glass".into());
    }
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
        let bytes = desktop::request(hwnd, refresh, compact, false, stop.unwrap_or(false)).await?;
        Ok(Response::new(bytes))
    }
    #[cfg(not(windows))]
    {
        let _ = (refresh, compact, stop);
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

pub fn shutdown() {
    #[cfg(windows)]
    desktop::shutdown();
}

#[cfg(windows)]
mod desktop {
    use std::{
        ffi::c_void,
        mem::zeroed,
        ptr::null_mut,
        sync::{mpsc, OnceLock},
        time::Duration,
    };
    use tokio::sync::oneshot;
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::*,
        UI::{Magnification::*, WindowsAndMessaging::*},
    };

    struct Request {
        main: bool,
        hwnd: usize,
        refresh: bool,
        compact: bool,
        stop: bool,
        reply: oneshot::Sender<Vec<u8>>,
    }

    struct Worker {
        tx: mpsc::SyncSender<Request>,
        thread: std::thread::JoinHandle<()>,
    }
    static WORKER: OnceLock<std::sync::Mutex<Option<Worker>>> = OnceLock::new();

    pub(super) fn shutdown() {
        // Destroy the hidden controls and uninitialize on the creating thread
        // before Windows unloads Magnification.dll.
        let slot = WORKER.get_or_init(|| std::sync::Mutex::new(None));
        let worker = slot.lock().ok().and_then(|mut guard| guard.take());
        if let Some(Worker { tx, thread }) = worker {
            drop(tx);
            let _ = thread.join();
        }
    }

    // Both controls live on one thread, with at most one queued frame per client.
    pub(super) async fn request(
        hwnd: usize,
        refresh: bool,
        compact: bool,
        main: bool,
        stop: bool,
    ) -> Result<Vec<u8>, String> {
        let worker = WORKER.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Request>(2);
            let thread = std::thread::spawn(move || unsafe {
                if MagInitialize() == 0 {
                    return;
                }
                let mut samplers = [
                    Sampler::default(),
                    Sampler {
                        main: true,
                        ..Default::default()
                    },
                ];
                loop {
                    let mut msg = zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(job) => {
                            let sampler = &mut samplers[job.main as usize];
                            let data = if job.stop {
                                sampler.release();
                                vec![0]
                            } else {
                                sampler.frame(job.hwnd as HWND, job.refresh, job.compact)
                            };
                            let _ = job.reply.send(data);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                drop(samplers);
                MagUninitialize();
            });
            std::sync::Mutex::new(Some(Worker { tx, thread }))
        });
        let (reply, rx) = oneshot::channel();
        worker
            .lock()
            .map_err(|_| "Glass stopped")?
            .as_ref()
            .ok_or("Glass stopped")?
            .tx
            .try_send(Request {
                main,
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

    // Windows calls this synchronously from MagSetWindowSource. The callback
    // borrows OS pixels only for this call and publishes no desktop-wide image.
    #[derive(Default)]
    struct Frame {
        active: bool,
        width: usize,
        height: usize,
        ready: bool,
        pixels: Vec<u8>,
    }

    thread_local! {
        static FRAME: std::cell::RefCell<Frame> = Default::default();
    }

    unsafe extern "system" fn receive(
        _: HWND,
        src: *mut c_void,
        header: MAGIMAGEHEADER,
        _: *mut c_void,
        _: MAGIMAGEHEADER,
        _: RECT,
        _: RECT,
        _: HRGN,
    ) -> i32 {
        FRAME.with(|slot| {
            let Ok(mut frame) = slot.try_borrow_mut() else {
                return 0;
            };
            let (w, h) = (header.width as usize, header.height as usize);
            let stride = header.stride as usize;
            let offset = header.offset as usize;
            if src.is_null()
                || !frame.active
                || (w, h) != (frame.width, frame.height)
                || w == 0
                || h == 0
                || stride < w * 4
                || offset
                    .saturating_add(stride.saturating_mul(h - 1))
                    .saturating_add(w * 4)
                    > header.cbSize
                || header.cbSize > isize::MAX as usize
            {
                return 0;
            }
            let bytes = std::slice::from_raw_parts(src.cast::<u8>(), header.cbSize);
            frame.pixels.clear();
            for y in 0..h {
                let start = offset + y * stride;
                frame.pixels.extend_from_slice(&bytes[start..start + w * 4]);
            }
            frame.ready = true;
            1
        })
    }

    struct Lens {
        host: HWND,
        control: HWND,
        target: HWND,
        size: (i32, i32),
    }

    impl Drop for Lens {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.host);
            }
        }
    }

    impl Lens {
        unsafe fn new(mut target: HWND, w: i32, h: i32) -> Option<Self> {
            // Never show this host. Only its child sees the filter list.
            let host = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                windows_sys::core::w!("STATIC"),
                null_mut(),
                WS_POPUP,
                0,
                0,
                w,
                h,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if host.is_null() {
                return None;
            }
            let control = CreateWindowExW(
                0,
                WC_MAGNIFIER,
                null_mut(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                w,
                h,
                host,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            let lens = Self {
                host,
                control,
                target,
                size: (w, h),
            };
            if control.is_null()
                || MagSetWindowFilterList(control, MW_FILTERMODE_EXCLUDE, 1, &mut target) == 0
                || MagSetImageScalingCallback(control, Some(receive)) == 0
            {
                return None;
            }
            Some(lens)
        }

        unsafe fn read(&self, pos: POINT, buf: &mut Vec<u8>) -> bool {
            let (w, h) = self.size;
            FRAME.with(|slot| {
                let mut f = slot.borrow_mut();
                f.active = true;
                f.width = w as usize;
                f.height = h as usize;
                f.ready = false;
                std::mem::swap(&mut f.pixels, buf);
            });
            let ok = MagSetWindowSource(
                self.control,
                RECT {
                    left: pos.x,
                    top: pos.y,
                    right: pos.x + w,
                    bottom: pos.y + h,
                },
            );
            FRAME.with(|slot| {
                let mut f = slot.borrow_mut();
                f.active = false;
                std::mem::swap(&mut f.pixels, buf);
                ok != 0 && f.ready
            })
        }
    }

    #[derive(Default)]
    struct Sampler {
        main: bool,
        lens: Option<Lens>,
        current: Vec<u8>,
        last: Vec<u8>,
    }

    impl Sampler {
        fn release(&mut self) {
            *self = Self {
                main: self.main,
                ..Default::default()
            };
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
                if w as i64 * h as i64 > 34_000_000 {
                    return vec![1];
                }
                if self.lens.as_ref().map(|l| (l.target, l.size)) != Some((hwnd, (w, h))) {
                    self.release();
                    self.lens = Lens::new(hwnd, w, h);
                }
                let Some(lens) = &self.lens else {
                    return vec![1];
                };
                if !lens.read(pos, &mut self.current) {
                    self.release();
                    return vec![1];
                }
                if !refresh && self.current == self.last {
                    return Vec::new();
                }
                std::mem::swap(&mut self.current, &mut self.last);
                let mut out = Vec::new();
                if size == (w, h) {
                    encode_bgra_bytes(&mut out, &self.last, self.main, w, h, origin);
                } else {
                    let (dw, dh) = size;
                    write_header(&mut out, dw, dh, origin);
                    out.reserve((dw * dh * 4) as usize);
                    for y in 0..dh {
                        let row = ((2 * y + 1) * h / (2 * dh)) * w;
                        for x in 0..dw {
                            let i = ((row + (2 * x + 1) * w / (2 * dw)) * 4) as usize;
                            let px = &self.last[i..i + 4];
                            if self.main {
                                out.extend_from_slice(px);
                            } else {
                                out.extend_from_slice(&[px[2], px[1], px[0], 255]);
                            }
                        }
                    }
                }
                out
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
            let front = make(140, 125, 136, 228, 0);
            assert_ne!(MagInitialize(), 0);
            paint(&front, 0x00ff00);
            paint(&back, 0x0000ff);
            let mut sampler = Sampler::default();
            std::thread::sleep(Duration::from_millis(100));
            let frame = sampler.frame(front.0, true, true);
            let mut affinity = 99;
            assert_ne!(GetWindowDisplayAffinity(front.0, &mut affinity), 0);
            assert_eq!(affinity, WDA_NONE);
            let screen = GetDC(null_mut());
            assert_eq!(GetPixel(screen, 208, 235), 0x00ff00);
            ReleaseDC(null_mut(), screen);
            assert_eq!(frame.len(), 56 * 228 * 4 + 4);
            let i = 4 + 4 * (56 * 110 + 28);
            assert_eq!(&frame[i..i + 4], &[255, 0, 0, 255]);
            assert!(sampler.frame(front.0, false, true).is_empty());
            paint(&back, 0xff0000);
            std::thread::sleep(Duration::from_millis(80));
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
                "local filter",
                payload,
                frame.len() * 121,
                start.elapsed()
            );
            ShowWindow(front.0, SW_HIDE);
            assert_eq!(sampler.frame(front.0, false, true), vec![0]);
            MagUninitialize();
        }
    }
}
