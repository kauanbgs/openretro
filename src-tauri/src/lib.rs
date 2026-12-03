mod account;
mod achievements;
mod autostart;
mod backgrounds;
mod commands;
mod database;
mod discord;
mod downloads;
mod file_browser;
mod filesystem;
mod in_game;
mod launcher;
mod library_server;
mod metadata;
mod models;
mod mods;
mod profiles;
mod recommendations;
mod remote_play;
mod tailscale;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Games play inside OpenRetro's window by making the emulator's X11 window
    // a child of it, which Wayland does not allow. On Wayland desktops OpenRetro
    // and its emulators run through XWayland instead. GDK_BACKEND set by the
    // player still wins.
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Resized(_)) {
                in_game::resize_view(window.app_handle());
            }
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = database::initialize(&dir.join("openretro.sqlite"))
                .map_err(std::io::Error::other)?;
            profiles::retire_players(&dir);
            commands::sync_runtime_platforms(&db).map_err(std::io::Error::other)?;
            #[cfg(any(windows, target_os = "linux"))]
            commands::register_rpcs3(&db, &dir).map_err(std::io::Error::other)?;
            commands::apply_saved_party_resolution(&db);
            commands::heal_switch_emulators(&db);
            app.manage(db);
            app.manage(metadata::LaunchboxCatalog::default());
            metadata::start(app.handle());
            app.manage(downloads::DownloadService::default());
            app.manage(downloads::sources::SourceIndex::default());
            app.manage(in_game::InGameService::default());
            app.manage(remote_play::RemotePlay::default());
            app.manage(library_server::LibraryServer::default());
            app.manage(tailscale::Tailscale::default());
            library_server::resume(app.handle());
            app.manage(discord::Presence::default());
            app.manage(account::AccountGate::default());
            app.manage(account::social::Social::default());
            app.manage(mods::ModService::default());
            mods::recover(app.handle());
            in_game::setup(app.handle())?;
            {
                // Copying the runtime takes a moment; the window opens meanwhile.
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    if let Err(message) = commands::ensure_runtime(&handle) {
                        log::error!("OpenRetro Runtime could not be prepared: {message}");
                    }
                });
            }
            downloads::finish_interrupted(app.handle());
            #[cfg(target_os = "linux")]
            remote_play::shared_memory::forget_stale();
            log::info!(
                "OpenRetro initialized; network downloads: {}",
                downloads::NETWORK_DOWNLOADS_ENABLED
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            achievements::achievements_account,
            achievements::achievements_sign_in,
            achievements::achievements_sign_out,
            achievements::game_achievements,
            account::account_session,
            account::account_start,
            account::account_verify,
            account::account_profile,
            account::account_logout,
            account::account_delete,
            account::account_export,
            account::account_privacy,
            account::account_open_privacy,
            account::account_open_profile,
            account::account_image,
            account::account_forget,
            account::social::social_start,
            account::social::social_stop,
            account::social::social_idle,
            account::social::social_friends,
            account::people::social_people,
            account::people::social_person,
            account::messages::social_conversations,
            account::messages::social_messages,
            account::messages::social_send,
            account::messages::social_read,
            account::social::social_action,
            account::social::social_party,
            account::social::social_party_reserve,
            account::social::social_party_clear,
            account::social::social_join,
            account::social::social_join_room,
            account::social::social_game_busy,
            autostart::autostart_enabled,
            autostart::set_autostart,
            backgrounds::list_console_backgrounds,
            backgrounds::add_console_background,
            backgrounds::remove_console_background,
            backgrounds::list_appearance_media,
            backgrounds::add_appearance_media,
            backgrounds::remove_appearance_media,
            file_browser::browse_files,
            file_browser::read_source_json,
            metadata::catalog_status,
            metadata::catalog_refresh,
            metadata::catalog_genres,
            metadata::catalog_browse,
            metadata::catalog_suggest,
            metadata::catalog_game,
            metadata::catalog_match,
            metadata::catalog_players,
            metadata::catalog_thumbnail,
            recommendations::recommendations,
            recommendations::interest_view,
            recommendations::recommendations_seen,
            recommendations::recommendation_opened,
            downloads::sources::list_download_sources,
            downloads::sources::save_download_source,
            downloads::sources::set_download_source,
            downloads::sources::remove_download_source,
            downloads::sources::search_download_sources,
            downloads::sources::available_download_titles,
            downloads::start_source_download,
            downloads::list_download_jobs,
            downloads::control_download,
            downloads::remove_download,
            downloads::download_files,
            downloads::run_download_installer,
            downloads::add_download_to_library,
            commands::list_library,
            commands::list_emulators,
            commands::emulator_install_options,
            commands::install_emulator,
            commands::inspect_game,
            commands::inspect_game_folder,
            commands::file_exists,
            commands::add_game,
            commands::remove_game,
            commands::game_removal,
            commands::set_favorite,
            commands::configure_game,
            commands::relocate_game,
            commands::verify_game,
            commands::save_emulator,
            commands::remove_emulator,
            commands::test_emulator,
            commands::detect_emulators,
            commands::list_launch_files,
            commands::add_launch_file,
            commands::remove_launch_file,
            commands::get_settings,
            commands::save_settings,
            commands::app_paths,
            launcher::launch_game,
            launcher::netplay::netplay_local_address,
            remote_play::remote_play_status,
            remote_play::invite_qr,
            remote_play::party_configuration,
            remote_play::remote_play_start,
            remote_play::remote_play_stop,
            remote_play::remote_play_network_settings,
            library_server::library_server_status,
            library_server::library_server_start,
            library_server::library_server_stop,
            library_server::library_server_reset_token,
            library_server::library_server_set_lan,
            tailscale::tailscale_status,
            tailscale::tailscale_setup,
            discord::discord_presence_sync,
            launcher::runtime_menu::open_game_screenshots,
            launcher::runtime_menu::list_game_screenshots,
            launcher::save_states::list_save_states,
            launcher::bios::runtime_bios_status,
            launcher::bios::install_runtime_bios,
            launcher::save_states::delete_save_state,
            in_game::in_game_status,
            in_game::in_game_action,
            in_game::open_steam_controller_settings,
            in_game::party_chat::party_chat_state,
            in_game::party_chat::party_chat_show,
            in_game::party_chat::party_chat_hide,
            in_game::party_chat::party_chat_release,
            mods::mods_overview,
            mods::mods_search_plaza,
            mods::mods_set_plaza_key,
            mods::mods_inspect_patch,
            mods::mods_install,
            mods::mods_jobs,
            mods::mods_cancel,
            mods::mods_dismiss,
            mods::mods_select_variant,
            mods::mods_remove_variant,
            mods::mods_sources,
            mods::mods_add_source,
            mods::mods_set_source,
            mods::mods_remove_source
        ])
        .run(tauri::generate_context!())
        .expect("OpenRetro failed to start");
}
