mod commands;
mod dpapi;
mod gemini;
mod state;
mod storage;
mod updater;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(state::AppState::new())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::ai_status,
            commands::ai_save_key,
            commands::ai_delete_key,
            commands::ai_test_key,
            commands::ai_list_models,
            commands::ai_analyze,
            commands::ai_chat,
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
            updater::app_version,
            updater::update_check,
            updater::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("TYT Studio başlatılırken hata oluştu");
}
