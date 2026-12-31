mod commands;
mod db;
mod models;
mod placement;
mod scene;
mod sherpa_ffi;
mod supertonic;
mod theme_bg;
mod voices;

use db::DbState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // 初始化安装版语音根目录（dev 仍用仓库内 voice_data，安装版用用户数据目录+随包资源）
            voices::init_voice_roots(app.handle());
            // 初始化双层数据库并注入全局状态
            let conn = db::init_db(&*app)?;
            app.manage(DbState {
                conn: std::sync::Arc::new(std::sync::Mutex::new(conn)),
            });
            // 活跃使用会话（窗口关闭/退出时 Rust 端兜底结算，阶段28加固）
            app.manage(commands::ActiveSession::default());
            Ok(())
        })
        .on_window_event(|window, event| {
            // 点✕关窗/进程正常退出前兜底结算本次使用时长，不依赖前端心跳
            if let tauri::WindowEvent::Destroyed = event {
                commands::settle_active_session(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::db_health,
            commands::get_word_count,
            commands::fetch_test_words,
            commands::fetch_learning_words,
            commands::get_learning_counts,
            // 单词审查（阶段51）：四块计数 + 未审查/已审查取词
            commands::get_audit_counts,
            commands::fetch_audit_words,
            commands::list_modules,
            commands::export_words,
            commands::compare_words,
            commands::mark_word_learned,
            commands::srs_on_answer,
            commands::srs_due_count,
            commands::srs_due_counts,
            commands::fetch_srs_words,
            commands::fetch_memory_words,
            commands::save_memory_record,
            commands::get_memory_best,
            commands::get_memory_leaderboard,
            commands::get_word_map,
            commands::get_word_table_counts,
            commands::get_module_type_counts,
            commands::search_word_map,
            commands::get_growth_profile,
            commands::get_seen_growth_stage,
            commands::set_seen_growth_stage,
            commands::fetch_battle_words,
            commands::get_battle_progress,
            commands::save_battle_progress,
            commands::create_capsule,
            commands::record_mode_answer,
            commands::get_due_capsules,
            commands::get_capsules,
            commands::mark_capsule_opened,
            commands::login_user,
            commands::get_user,
            commands::get_random_word,
            voices::get_word_audio,
            voices::get_voice_status,
            voices::get_render_status,
            voices::get_render_overview,
            voices::start_render_batch,
            // 缓存管理与渲染取消（阶段38）
            voices::cancel_render,
            voices::get_cache_stats,
            voices::clear_cache,
            voices::get_voice_test_words,
            voices::clear_word_audio,
            // 纠正发音（阶段44）：上传/读取/取消覆盖某词的发音音频
            voices::set_word_audio_override,
            voices::get_word_audio_override,
            voices::delete_word_audio_override,
            supertonic::synthesize_word,
            commands::begin_usage,
            commands::get_usage_info,
            commands::touch_usage,
            commands::end_usage,
            commands::exit_app,
            commands::submit_test,
            commands::get_record_details,
            commands::reset_mode_progress,
            commands::reset_test_scope,
            commands::reset_srs_progress,
            commands::reset_mistake_book,
            commands::list_mistake_words,
            // 分级考试（CEFR A1-C1）
            placement::get_placement_exam_config,
            placement::generate_placement_exam,
            placement::submit_placement_exam,
            placement::get_placement_exam_history,
            placement::get_placement_exam_details,
            commands::get_history,
            commands::get_leaderboard,
            commands::import_json,
                        commands::list_import_history,
            // 单词管理（阶段31）
            commands::search_words,
            commands::get_word_fields,
            commands::update_word,
            commands::delete_word,
            commands::batch_delete_words,
            commands::add_word,
            commands::word_columns,
            // 场景分类与同场景对照词
            commands::list_scenes,
            commands::list_scene_words,
            commands::list_module_entries,
            commands::list_scene_entries,
            commands::list_related_words,
            commands::get_word_scenes,
            commands::set_word_scenes,
            commands::auto_match_word_scenes,
            // 回收站与数据备份（阶段38）
            commands::list_deleted_words,
            commands::restore_word,
            commands::purge_deleted_word,
            commands::export_overlay_backup,
            commands::list_backups,
            commands::stage_restore,
            commands::restart_app,
            // 主题自定义背景图（上传/读取/取消）
            theme_bg::save_theme_custom_bg,
            theme_bg::get_theme_custom_bg,
            theme_bg::delete_theme_custom_bg,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
