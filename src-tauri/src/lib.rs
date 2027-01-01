mod commands;
mod dpapi;
mod gemini;
mod glass;
mod state;
mod storage;
mod updater;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(state::AppState::new())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = handle
                .path()
                .app_data_dir()
                .map(|dir| storage::settings_load(&dir))
                .unwrap_or_default();

            let toggle_draw = MenuItem::with_id(
                app,
                "tray-toggle-draw",
                "Ekran Çizimini Aç / Kapat",
                true,
                None::<&str>,
            )?;
            let toggle_launcher = MenuItem::with_id(
                app,
                "tray-toggle-launcher",
                "Yüzen Çizim Düğmesini Göster / Gizle",
                true,
                None::<&str>,
            )?;
            let show_main = MenuItem::with_id(
                app,
                "tray-show-main",
                "YKS Studio'yu Göster",
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "tray-quit", "Çıkış", true, None::<&str>)?;

            let menu =
                Menu::with_items(app, &[&toggle_draw, &toggle_launcher, &show_main, &quit])?;

            let icon_bytes = commands::icon_bytes_for_variant(&settings.icon_variant)
                .unwrap_or_else(|_| commands::icon_bytes_for_variant("classic").unwrap());
            let tray_image = tauri::image::Image::from_bytes(icon_bytes)?;

            let tray = TrayIconBuilder::new()
                .icon(tray_image)
                .menu(&menu)
                .tooltip("YKS Studio")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray-toggle-draw" => {
                        let app_clone = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app_clone.state::<state::AppState>();
                            let _ = commands::overlay_toggle_impl(&app_clone, &state);
                        });
                    }
                    "tray-toggle-launcher" => {
                        let currently_visible = commands::LAUNCHER_EXPECTED_VISIBLE
                            .load(std::sync::atomic::Ordering::Acquire);
                        let next_visible = !currently_visible;
                        let _ = commands::launcher_set_visible_impl(app, next_visible);
                        if let Ok(dir) = app.path().app_data_dir() {
                            let app_clone = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let state = app_clone.state::<state::AppState>();
                                let _guard = state.settings_lock().write().await;
                                let _ = tokio::task::spawn_blocking(move || {
                                    let mut s = storage::settings_load(&dir);
                                    s.launcher_visible = next_visible;
                                    let _ = storage::settings_save(&dir, &s);
                                })
                                .await;
                            });
                        }
                    }
                    "tray-show-main" => {
                        if let Some(main_win) = app.get_webview_window("main") {
                            let _ = main_win.unminimize();
                            let _ = main_win.show();
                            let _ = main_win.set_focus();
                        }
                    }
                    "tray-quit" => {
                        glass::shutdown();
                        if let Some(launcher) = app.get_webview_window("floating-launcher") {
                            let _ = launcher.destroy();
                        }
                        if let Some(overlay) = app.get_webview_window("draw-overlay") {
                            let _ = overlay.destroy();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(main_win) = app.get_webview_window("main") {
                            let _ = main_win.unminimize();
                            let _ = main_win.show();
                            let _ = main_win.set_focus();
                        }
                    }
                })
                .build(app)?;

            let state = app.state::<state::AppState>();
            state.set_tray_icon(tray);

            if commands::apply_app_icon(&handle, &state, &settings.icon_variant).is_err() {
                let _ = commands::apply_app_icon(&handle, &state, "classic");
            }
            commands::position_launcher_initial(&handle, &settings);
            commands::install_win_d_guards(&handle);

            let watchdog_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(600));
                loop {
                    interval.tick().await;
                    commands::ensure_launcher_topmost_if_covered(&watchdog_handle);
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("main", tauri::WindowEvent::CloseRequested { .. }) => {
                let app = window.app_handle();
                glass::shutdown();
                if let Some(launcher) = app.get_webview_window("floating-launcher") {
                    let _ = launcher.destroy();
                }
                if let Some(overlay) = app.get_webview_window("draw-overlay") {
                    let _ = overlay.destroy();
                }
                app.exit(0);
            }
            ("draw-overlay", tauri::WindowEvent::Focused(true)) => {
                commands::reassert_launcher_topmost(window.app_handle());
            }
            ("main", tauri::WindowEvent::Focused(true)) => {
                commands::reassert_launcher_topmost(window.app_handle());
            }
            ("floating-launcher", tauri::WindowEvent::ScaleFactorChanged { .. }) => {
                let _ = commands::launcher_clamp_bounds(window.app_handle().clone());
            }
            #[cfg(not(windows))]
            ("floating-launcher", tauri::WindowEvent::Moved(_)) => {
                use std::sync::atomic::{AtomicU64, Ordering};
                use std::time::Duration;

                static MOVE_SEQ: AtomicU64 = AtomicU64::new(0);

                if !commands::LAUNCHER_SNAPPING.load(Ordering::Acquire) {
                    let seq = MOVE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
                    let handle = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(140)).await;
                        if MOVE_SEQ.load(Ordering::SeqCst) != seq {
                            return;
                        }
                        commands::launcher_snap_nearest_edge_animated(handle);
                    });
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::ai_status,
            commands::ai_save_key,
            commands::ai_delete_key,
            commands::ai_test_key,
            commands::ai_list_models,
            commands::ai_analyze,
            commands::ai_chat,
            commands::pdf_gemini,
            commands::pdf_export,
            commands::ai_translate_prompt,
            commands::ai_image_cooldown,
            commands::ai_enhance_prompt,
            commands::ai_generate_image,
            commands::gallery_list,
            commands::gallery_list_meta,
            commands::gallery_read,
            commands::gallery_save,
            commands::gallery_delete,
            commands::gallery_clear,
            commands::save_image_file,
            commands::storage_load,
            commands::storage_save,
            commands::backup_export,
            commands::backup_import,
            commands::set_app_icon,
            commands::settings_load,
            commands::settings_save,
            commands::chat_history_load,
            commands::chat_history_save_session,
            commands::chat_history_set_active,
            commands::chat_history_delete_session,
            commands::chat_history_clear,
            commands::overlay_open,
            commands::overlay_close,
            commands::overlay_toggle,
            commands::overlay_set_passthrough,
            commands::overlay_set_focusable,
            commands::overlay_get_state,
            glass::launcher_surface,
            glass::theme_surface,
            commands::launcher_set_visible,
            commands::launcher_set_expanded,
            commands::launcher_clamp_bounds,
            commands::launcher_set_popover,
            commands::launcher_reset_position,
            updater::app_version,
            updater::update_check,
            updater::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("YKS Studio başlatılırken hata oluştu");
}
