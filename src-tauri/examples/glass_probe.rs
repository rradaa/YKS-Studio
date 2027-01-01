// Interactive Windows-only integration check. Run with --wide to test the dock.
// A second process paints test colors while the real WebView2 toolbar moves.
#[cfg(windows)]
#[path = "../src/glass.rs"]
mod glass;
fn main() {
    #[cfg(windows)]
    check::run();
}

#[cfg(windows)]
mod check {
    use super::glass;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use tauri::Manager;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    static PASSED: AtomicBool = AtomicBool::new(false);

    fn paint(wide: bool) {
        let (width, height) = if wide { (1120, 190) } else { (310, 380) };
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class.as_ptr(),
                null(),
                WS_POPUP,
                130,
                130,
                width,
                height,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            ShowWindow(h, SW_SHOWNOACTIVATE);
            SetWindowPos(
                h,
                HWND_TOPMOST,
                130,
                130,
                width,
                height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            let mut rect = std::mem::zeroed();
            GetClientRect(h, &mut rect);
            let start = Instant::now();
            while start.elapsed().as_secs() < 11 {
                let mut msg = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                let ms = start.elapsed().as_millis();
                let color = if ms % 800 < 400 { 0x0000ff } else { 0xff0000 };
                let brush = CreateSolidBrush(color | (((ms / 12) % 80) as u32) << 8);
                let dc = GetDC(h);
                FillRect(dc, &rect, brush);
                ReleaseDC(h, dc);
                DeleteObject(brush);
                GdiFlush();
                std::thread::sleep(Duration::from_millis(12));
            }
            DestroyWindow(h);
        }
    }

    #[tauri::command]
    fn probe_result(
        app: tauri::AppHandle,
        red: u32,
        blue: u32,
        frames: u32,
        gpu: bool,
        changed: bool,
        metrics: String,
    ) {
        println!("WebView2 red={red} blue={blue} frames/3s={frames} gpu={gpu} renderedBoth={changed} {metrics}");
        PASSED.store(
            red > 1 && blue > 1 && frames > 5 && gpu && changed,
            Ordering::Relaxed,
        );
        app.exit(0);
    }

    pub fn run() {
        let wide = std::env::args().any(|a| a == "--wide");
        if std::env::args().any(|a| a == "--paint") {
            paint(wide);
            return;
        }
        let mut back = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--paint")
            .arg(if wide { "--wide" } else { "--rail" })
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let mut ctx = tauri::generate_context!();
        let config = ctx.config_mut();
        config.identifier = "com.tytstudio.glass-test".into();
        config
            .app
            .windows
            .retain(|w| w.label == "floating-launcher");
        tauri::Builder::default().invoke_handler(tauri::generate_handler![glass::launcher_surface,probe_result])
    .setup(move |app|{
        let w=app.get_webview_window("floating-launcher").unwrap();
        w.set_position(tauri::PhysicalPosition::new(175,175))?;
        w.show()?;
        w.set_always_on_top(true)?;
        std::thread::spawn(move||{
            std::thread::sleep(Duration::from_millis(900));
            if wide {
                w.set_size(tauri::LogicalSize::new(836.,102.)).unwrap();
                w.eval("launcherRoot.classList.remove('is-collapsed'); launcherRoot.classList.add('is-expanded'); compactRail.hidden=true; dockPanel.hidden=false;").unwrap();
                std::thread::sleep(Duration::from_millis(600));
            }
            w.eval(r##"(()=>{
             const source=document.querySelector('.optic-scene');
             const gl=document.querySelector('.optic-output')?.getContext('webgl2');
             const wide=!document.querySelector('#dockPanel').hidden;
             const x=wide?390:document.querySelector('#compactRail').offsetLeft+12,y=wide?49:90;
             let red=0,blue=0,frames=0,r=false,b=false,mr=0,mb=0,ma=0;
             if(gl){
               const out=document.createElement('canvas').getContext('2d',{willReadFrequently:true});
               out.canvas.width=innerWidth;out.canvas.height=innerHeight;
               const sampleFrame=()=>{
                 frames++;
                 out.drawImage(gl.canvas,0,0,innerWidth,innerHeight);
                 const px=out.getImageData(x,y,1,1).data;
                 ma=Math.max(ma,px[3]);mr=Math.max(mr,px[0]-px[2]);mb=Math.max(mb,px[2]-px[0]);
                 if(px[0]>px[2]+60)r=true;
                 if(px[2]>px[0]+60)b=true;
               };
               const draw=gl.drawArrays.bind(gl);
               gl.drawArrays=(...a)=>{ draw(...a); sampleFrame(); };
               const drawInst=gl.drawArraysInstanced.bind(gl);
               gl.drawArraysInstanced=(...a)=>{ drawInst(...a); sampleFrame(); };
             }
             setInterval(()=>{
               const px=source.getContext('2d').getImageData(x,y,1,1).data;
               if(px[0]>240 && px[2]<8)red++;
               if(px[2]>240 && px[0]<8)blue++;
             },50);
             setTimeout(()=>window.__TAURI__.core.invoke('probe_result',{red,blue,frames,gpu:!!gl,changed:r&&b, metrics:[innerWidth,innerHeight,gl.canvas.width,gl.canvas.height,mr,mb,ma,gl.getError()].join(',')}),3000);
            })()"##).unwrap();
            for step in 0..90 {
                w.set_position(tauri::PhysicalPosition::new(175+step%45,175)).unwrap();
                std::thread::sleep(Duration::from_millis(24));
            }
            std::thread::sleep(Duration::from_secs(3));
            w.app_handle().exit(1);
        });
        Ok(())
    }).build(ctx).unwrap().run_return(|_,_|{});
        let _ = back.kill();
        let _ = back.wait();
        assert!(PASSED.load(Ordering::Relaxed));
    }
}
