use crate::database::{error, Result};
use std::path::{Path, PathBuf};
use tauri::Manager;

#[tauri::command]
pub fn open_game_screenshots(app: tauri::AppHandle, id: String) -> Result<()> {
    let database = app.state::<crate::database::Database>();
    let game = {
        let connection = database.0.lock().map_err(error)?;
        crate::database::library(&connection)?
            .into_iter()
            .find(|entry| entry.item.id == id)
            .ok_or("This game is no longer in your library.")?
    };
    let directory = screenshots_directory(
        &app.path().app_data_dir().map_err(error)?,
        &game.item.sha256,
    )?;
    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    if let Some(window) = app.get_webview_window("game-menu") {
        window.set_always_on_top(false).map_err(error)?;
    }
    command.arg(directory).spawn().map_err(error)?;
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    name: String,
    taken_at: String,
    path: String,
}

/// The newest captures of a game, served lazily through the scoped asset protocol.
#[tauri::command]
pub async fn list_game_screenshots(app: tauri::AppHandle, id: String) -> Result<Vec<Capture>> {
    tauri::async_runtime::spawn_blocking(move || {
        let hash = {
            let database = app.state::<crate::database::Database>();
            let connection = database.0.lock().map_err(error)?;
            crate::database::library(&connection)?
                .into_iter()
                .find(|entry| entry.item.id == id)
                .ok_or("This game is no longer in your library.")?
                .item
                .sha256
        };
        let directory = screenshots_directory(&app.path().app_data_dir().map_err(error)?, &hash)?;
        let mut files = std::fs::read_dir(directory)
            .map_err(error)?
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let metadata = entry.metadata().ok()?;
                let png = path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"));
                (png && metadata.is_file() && metadata.len() <= 8 * 1024 * 1024)
                    .then(|| Some((path, metadata.modified().ok()?)))?
            })
            .collect::<Vec<_>>();
        files.sort_by(|a, b| b.1.cmp(&a.1));
        Ok(files
            .into_iter()
            .take(24)
            .filter_map(|(path, modified)| {
                Some(Capture {
                    name: path.file_name()?.to_string_lossy().into_owned(),
                    taken_at: chrono::DateTime::<chrono::Utc>::from(modified).to_rfc3339(),
                    path: path.to_string_lossy().into_owned(),
                })
            })
            .collect())
    })
    .await
    .map_err(error)?
}

fn screenshots_directory(data: &Path, hash: &str) -> Result<PathBuf> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The game fingerprint is invalid. Import the game again.".into());
    }
    let directory = data.join("screenshots").join(hash);
    std::fs::create_dir_all(&directory).map_err(error)?;
    Ok(directory)
}

/// Generated append-configs are private to OpenRetro; the user's RetroArch config
/// and existing cartridge saves remain untouched.
pub fn prepare(data: &Path, executable: &Path, hash: &str, keys: &KeyLayout) -> Result<PathBuf> {
    let screenshots = screenshots_directory(data, hash)?;
    let system = super::bios::system_dir(data);
    std::fs::create_dir_all(&system).map_err(error)?;
    let runtime = executable.parent().ok_or("Invalid RetroArch directory.")?;
    let directory = data.join("runtime-config");
    std::fs::create_dir_all(&directory).map_err(error)?;
    let profiles = directory.join("autoconfig").join("sdl2");
    std::fs::create_dir_all(&profiles).map_err(error)?;
    // SDL's standardized controller layout: Guide/PS = 5, Share = 4,
    // Options = 6. Do not apply a DirectInput index to an SDL controller.
    for (name, product) in [
        ("PS4 Controller", 1476),
        ("PS4 Controller", 2508),
        ("Wireless Controller", 1476),
        ("Wireless Controller", 2508),
    ] {
        let profile = format!("input_driver = \"sdl2\"\ninput_device = \"{name}\"\ninput_vendor_id = \"1356\"\ninput_product_id = \"{product}\"\n{}", controller_bindings());
        std::fs::write(
            profiles.join(format!("openretro-{name}-{product}.cfg")),
            profile,
        )
        .map_err(error)?;
    }
    let config = directory.join(format!("{hash}.cfg"));
    std::fs::write(
        &config,
        render(
            runtime,
            &screenshots,
            &system,
            profiles.parent().ok_or("Invalid controller directory.")?,
            keys,
        ),
    )
    .map_err(error)?;
    Ok(config)
}

pub fn prepare_game(
    data: &Path,
    executable: &Path,
    hash: &str,
    auto_save: bool,
    auto_load: bool,
    stretch: bool,
    variant: Option<(&str, &crate::mods::VariantSaves)>,
    keys: &KeyLayout,
) -> Result<PathBuf> {
    let base = prepare(data, executable, hash, keys)?;
    let mut config = std::fs::read_to_string(base).map_err(error)?;
    config.push_str(screen_config(stretch));
    config.push_str(&format!("savestate_auto_save = \"{auto_save}\"\nsavestate_auto_load = \"{auto_load}\"\ninput_max_users = \"4\"\n"));
    for port in 1..=4 {
        config.push_str(&format!(
            "input_player{port}_joypad_index = \"{}\"\n",
            port - 1
        ));
    }
    // Saves and states stay where the runtime keeps them. A modified version
    // never writes over the original's states, nor over its saves unless the
    // author confirmed they are compatible.
    let mut directories: Vec<(&str, PathBuf)> = Vec::new();
    if let Some((_, saves)) = variant {
        if let Some(path) = &saves.saves {
            directories.push(("savefile_directory", path.clone()));
        }
        directories.push(("savestate_directory", saves.states.clone()));
    }
    for (key, path) in directories {
        std::fs::create_dir_all(&path).map_err(error)?;
        config.push_str(&format!("{key} = \"{}\"\n", quoted_path(&path)));
    }
    let player = crate::profiles::PLAYER;
    let name = match variant {
        Some((id, _)) => format!("{player}-{hash}-{id}.cfg"),
        None => format!("{player}-{hash}.cfg"),
    };
    let path = data.join("runtime-config").join(name);
    std::fs::write(&path, config).map_err(error)?;
    Ok(path)
}

/// RetroArch 1.22.2: 22 = core-provided aspect, 24 = full viewport.
/// Disable integer scaling in both modes so it cannot leave unused borders.
/// Full viewport also disables aspect enforcement to follow window resizes.
fn screen_config(stretch: bool) -> &'static str {
    if stretch {
        "aspect_ratio_index = \"24\"\nvideo_force_aspect = \"false\"\nvideo_scale_integer = \"false\"\n"
    } else {
        "aspect_ratio_index = \"22\"\nvideo_force_aspect = \"true\"\nvideo_scale_integer = \"false\"\n"
    }
}

/// N64 renderer for the runtime's video driver. GLideN64 needs OpenGL; where
/// OpenGL failed and the runtime uses Direct3D 11, Angrylion draws on the CPU
/// and hands over plain frames, which any driver shows. It is heavier on the
/// processor, so it uses every thread, and needs a low-level RSP.
pub fn n64_options(direct3d: bool) -> [(&'static str, &'static str); 3] {
    if direct3d {
        [
            ("mupen64plus-rdp-plugin", "angrylion"),
            ("mupen64plus-rsp-plugin", "parallel"),
            ("mupen64plus-angrylion-multithread", "all threads"),
        ]
    } else {
        [
            ("mupen64plus-rdp-plugin", "gliden64"),
            ("mupen64plus-rsp-plugin", "hle"),
            ("mupen64plus-angrylion-multithread", "all threads"),
        ]
    }
}

/// The PS2 core's internal resolution values, keyed by OpenRetro's setting.
/// Unknown or missing settings use 2x, which stays sharp on any GPU.
pub fn ps2_upscale(setting: Option<&str>) -> &'static str {
    match setting {
        Some("1x") => "1x (Native)",
        Some("4x") => "4x",
        Some("8x") => "8x",
        _ => "2x",
    }
}

pub fn ps2_options(setting: Option<&str>, cores: usize) -> [(&'static str, &'static str); 2] {
    [
        ("pcsx2_upscale_multiplier", ps2_upscale(setting)),
        (
            "pcsx2_mtvu",
            if cores >= 3 { "enabled" } else { "disabled" },
        ),
    ]
}

/// Sets OpenRetro-owned keys in a core's options file before launch and
/// leaves every other option the player may have changed untouched. The file
/// is rewritten on each launch, so a runtime update that resets it is harmless.
pub fn set_core_options(runtime: &Path, core: &str, options: &[(&str, &str)]) -> Result<()> {
    let directory = runtime.join(core);
    std::fs::create_dir_all(&directory).map_err(error)?;
    let path = directory.join(format!("{core}.opt"));
    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();
    for (key, value) in options {
        let line = format!("{key} = \"{value}\"");
        match lines
            .iter_mut()
            .find(|existing| existing.split('=').next().is_some_and(|k| k.trim() == *key))
        {
            Some(existing) => *existing = line,
            None => lines.push(line),
        }
    }
    std::fs::write(&path, lines.join("\n") + "\n").map_err(error)
}

fn quoted_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace(['\n', '\r', '"'], "")
}

fn controller_bindings() -> &'static str {
    "input_b_btn = \"0\"\ninput_a_btn = \"1\"\ninput_y_btn = \"2\"\ninput_x_btn = \"3\"\ninput_select_btn = \"4\"\ninput_start_btn = \"6\"\ninput_l3_btn = \"7\"\ninput_r3_btn = \"8\"\ninput_l_btn = \"9\"\ninput_r_btn = \"10\"\ninput_up_btn = \"11\"\ninput_down_btn = \"12\"\ninput_left_btn = \"13\"\ninput_right_btn = \"14\"\ninput_l_x_plus_axis = \"+0\"\ninput_l_x_minus_axis = \"-0\"\ninput_l_y_plus_axis = \"+1\"\ninput_l_y_minus_axis = \"-1\"\ninput_r_x_plus_axis = \"+2\"\ninput_r_x_minus_axis = \"-2\"\ninput_r_y_plus_axis = \"+3\"\ninput_r_y_minus_axis = \"-3\"\ninput_l2_axis = \"+4\"\ninput_r2_axis = \"+5\"\ninput_menu_toggle_btn = \"5\"\ninput_menu_toggle_btn_label = \"PS\"\n"
}

/// Player 1's default keyboard: every SNES and PlayStation button plus both
/// analog sticks. The player can change any of them in Configurações ›
/// Teclado (src/features/settings/keyboardBindings.ts mirrors this table);
/// the page and in-game menu show the keys in use.
const KEYBOARD_BINDINGS: &[(&str, &str)] = &[
    ("input_player1_up", "up"),
    ("input_player1_down", "down"),
    ("input_player1_left", "left"),
    ("input_player1_right", "right"),
    ("input_player1_b", "z"),
    ("input_player1_a", "x"),
    ("input_player1_y", "a"),
    ("input_player1_x", "s"),
    ("input_player1_l", "q"),
    ("input_player1_r", "w"),
    ("input_player1_l2", "e"),
    ("input_player1_r2", "r"),
    ("input_player1_l3", "c"),
    ("input_player1_r3", "v"),
    ("input_player1_start", "enter"),
    ("input_player1_select", "rshift"),
    ("input_player1_l_y_minus", "i"),
    ("input_player1_l_y_plus", "k"),
    ("input_player1_l_x_minus", "j"),
    ("input_player1_l_x_plus", "l"),
    ("input_player1_r_y_minus", "t"),
    ("input_player1_r_y_plus", "g"),
    ("input_player1_r_x_minus", "f"),
    ("input_player1_r_x_plus", "h"),
];

/// RetroArch hotkeys that share a key with the bindings above, or quit,
/// reset or speed up the game on a stray key press. OpenRetro's in-game menu
/// (F1) offers the useful ones instead.
const DISABLED_HOTKEYS: &[&str] = &[
    "input_exit_emulator",
    "input_reset",
    "input_toggle_fast_forward",
    "input_hold_fast_forward",
    "input_hold_slowmotion",
    "input_frame_advance",
    "input_rewind",
    "input_toggle_fullscreen",
    "input_netplay_game_watch",
    "input_cheat_toggle",
    "input_cheat_index_plus",
    "input_cheat_index_minus",
    "input_shader_toggle",
    "input_shader_next",
    "input_shader_prev",
];

/// Player 1's keys for one launch, by input_player1_* option.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyLayout(Vec<(&'static str, String)>);

impl Default for KeyLayout {
    fn default() -> Self {
        Self(
            KEYBOARD_BINDINGS
                .iter()
                .map(|(option, key)| (*option, key.to_string()))
                .collect(),
        )
    }
}

/// RetroArch key names a player may choose, besides single letters and the
/// number rows.
const NAMED_KEYS: &[&str] = &[
    "up", "down", "left", "right", "enter", "kp_enter", "tab", "space", "backspace", "insert",
    "del", "home", "end", "pageup", "pagedown", "shift", "rshift", "ctrl", "rctrl", "alt", "ralt",
    "capslock", "comma", "period", "slash", "semicolon", "quote", "leftbracket", "rightbracket",
    "backslash", "oem102", "minus", "equals", "multiply", "divide", "kp_period",
];

/// Whether `key` is a key the game may have: known to RetroArch, and none of
/// the hotkeys that stay on (F keys, Esc, Scroll Lock, `, numpad + and -).
fn choosable(key: &str) -> bool {
    let digit = |prefix: &str| {
        key.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    };
    (key.len() == 1 && key.as_bytes()[0].is_ascii_lowercase())
        || digit("num")
        || digit("keypad")
        || NAMED_KEYS.contains(&key)
}

impl KeyLayout {
    /// The defaults with the keys chosen in Configurações › Teclado, read
    /// from the saved settings' `keyboardBindings` (option suffix → key). An
    /// unknown or reserved key, or a key bound twice, keeps the defaults: a
    /// broken layout must never leave the player without a way to play.
    pub fn from_settings(settings: Option<&serde_json::Value>) -> Self {
        let mut layout = Self::default();
        let Some(chosen) = settings
            .and_then(|value| value.get("keyboardBindings"))
            .and_then(|value| value.as_object())
        else {
            return layout;
        };
        for (option, key) in layout.0.iter_mut() {
            let suffix = option.trim_start_matches("input_player1_");
            let Some(value) = chosen.get(suffix) else {
                continue;
            };
            match value.as_str() {
                Some(choice) if choosable(choice) => *key = choice.to_string(),
                _ => {
                    log::warn!("Ignoring the saved keyboard layout: {suffix} has an invalid key");
                    return Self::default();
                }
            }
        }
        let unique: std::collections::HashSet<_> = layout.0.iter().map(|(_, key)| key).collect();
        if unique.len() != layout.0.len() {
            log::warn!("Ignoring the saved keyboard layout: a key is bound twice");
            return Self::default();
        }
        layout
    }
}

/// On Windows and Linux the runtime plays inside OpenRetro's window, with
/// OpenRetro's menu (F1). Elsewhere it fills the screen on its own, and Esc, or
/// L1+R1+Start+Select on a controller, ends the game. The automatic state is
/// still saved on the way out.
const STANDALONE: bool = !cfg!(any(windows, target_os = "linux"));
/// Linux runtimes read the keyboard from their X11 window, the one OpenRetro
/// embeds; udev would need access to /dev/input that desktop users lack.
const INPUT_DRIVER: Option<&str> = if cfg!(target_os = "linux") { Some("x") } else { None };
/// RetroArch's `input_quit_gamepad_combo` value for L1+R1+Start+Select.
const QUIT_COMBO_L1_R1_START_SELECT: u8 = 3;

fn keyboard_bindings(keys: &KeyLayout) -> String {
    let mut config = String::new();
    for (option, key) in &keys.0 {
        config.push_str(&format!("{option} = \"{key}\"\n"));
    }
    for key in DISABLED_HOTKEYS {
        // Esc is reserved, so no player binding can take it.
        let value = if STANDALONE && *key == "input_exit_emulator" { "escape" } else { "nul" };
        config.push_str(&format!("{key} = \"{value}\"\n"));
    }
    config
}

fn render(
    runtime: &Path,
    screenshots: &Path,
    system: &Path,
    profiles: &Path,
    keys: &KeyLayout,
) -> String {
    let mut config = String::from(
        r#"# OpenRetro in-game controls. Regenerated on launch.
config_save_on_exit = "false"
video_windowed_fullscreen = "false"
video_window_show_decorations = "false"
input_joypad_driver = "sdl2"
input_autodetect_enable = "true"
input_menu_toggle = "nul"
input_menu_toggle_btn = "999"
input_enable_hotkey = "nul"
input_enable_hotkey_btn = "nul"
input_menu_toggle_gamepad_combo = "0"
all_users_control_menu = "true"
menu_pause_libretro = "true"
pause_nonactive = "false"
stdin_cmd_enable = "true"
network_cmd_enable = "false"
state_slot = "0"
input_pause_toggle = "nul"
menu_savestate_resume = "false"
menu_mouse_enable = "true"
menu_show_advanced_settings = "false"
menu_show_online_updater = "false"
menu_show_load_core = "false"
menu_show_load_content = "false"
menu_show_load_disc = "false"
menu_show_configurations = "false"
menu_show_quit_retroarch = "true"
quick_menu_show_resume_content = "true"
quick_menu_show_restart_content = "true"
quick_menu_show_close_content = "true"
quick_menu_show_savestate_submenu = "false"
quick_menu_show_save_load_state = "true"
quick_menu_show_undo_save_load_state = "true"
quick_menu_show_take_screenshot = "true"
quick_menu_show_options = "false"
quick_menu_show_controls = "true"
quick_menu_show_cheats = "false"
quick_menu_show_shaders = "false"
quick_menu_show_add_to_favorites = "false"
quick_menu_show_add_to_playlist = "false"
quick_menu_show_start_recording = "false"
quick_menu_show_start_streaming = "false"
quick_menu_show_replay = "false"
quick_menu_show_save_core_overrides = "false"
quick_menu_show_save_content_dir_overrides = "false"
quick_menu_show_save_game_overrides = "false"
quick_menu_show_information = "false"
quick_menu_show_download_thumbnails = "false"
quit_on_close_content = "1"
quit_press_twice = "false"
user_language = "7"
autosave_interval = "10"
savestate_thumbnail_enable = "true"
input_save_state = "f2"
input_load_state = "f4"
input_screenshot = "f8"
input_state_slot_increase = "f7"
input_state_slot_decrease = "f6"
"#,
    );
    config.push_str(&format!(
        "video_fullscreen = \"{STANDALONE}\"\ninput_quit_gamepad_combo = \"{}\"\n",
        if STANDALONE { QUIT_COMBO_L1_R1_START_SELECT } else { 0 }
    ));
    if let Some(driver) = INPUT_DRIVER {
        config.push_str(&format!("input_driver = \"{driver}\"\n"));
    }
    config.push_str(&keyboard_bindings(keys));
    // Phone play relays each phone's buttons to these loopback ports, one per player.
    config.push_str(&format!(
        "network_remote_enable = \"true\"\nnetwork_remote_base_port = \"{}\"\n",
        crate::remote_play::REMOTE_PAD_BASE_PORT
    ));
    for player in 1..=4 {
        config.push_str(&format!(
            "network_remote_enable_user_p{player} = \"true\"\n"
        ));
    }
    // Preserve the runtime's normal autoconfig library (Xbox, 8BitDo, etc.)
    // when supplied. The bundled SDL profiles are a fallback for small runtimes.
    let supplied = runtime.join("autoconfig");
    let autoconfig = if supplied
        .join("sdl2")
        .read_dir()
        .is_ok_and(|mut entries| entries.next().is_some())
    {
        supplied
    } else {
        profiles.to_path_buf()
    };
    config.push_str(&format!(
        "joypad_autoconfig_dir = \"{}\"\nscreenshot_directory = \"{}\"\nsystem_directory = \"{}\"\n",
        quoted_path(&autoconfig),
        quoted_path(screenshots),
        quoted_path(system)
    ));
    let assets = runtime.join("assets");
    if assets.join("ozone").join("regular.ttf").is_file() {
        config.push_str(&format!(
            "menu_driver = \"ozone\"\nozone_menu_color_theme = \"1\"\nassets_directory = \"{}\"\n",
            quoted_path(&assets)
        ));
    } else {
        // The built-in menu works even if no optional font/assets pack exists.
        config.push_str("menu_driver = \"rgui\"\n");
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_mode_fills_viewport_and_can_return_to_core_proportions() {
        let root = std::env::temp_dir().join(format!("openretro-screen-{}", uuid::Uuid::new_v4()));
        let executable = root.join("runtime/retroarch.exe");
        let hash = "c".repeat(64);
        let path =
            prepare_game(&root, &executable, &hash, false, false, true, None, &KeyLayout::default()).unwrap();
        let stretched = std::fs::read_to_string(&path).unwrap();
        assert!(stretched.contains("aspect_ratio_index = \"24\""));
        assert!(stretched.contains("video_force_aspect = \"false\""));
        assert!(stretched.contains("video_scale_integer = \"false\""));

        let original =
            prepare_game(&root, &executable, &hash, false, false, false, None, &KeyLayout::default()).unwrap();
        assert_eq!(path, original);
        let original = std::fs::read_to_string(original).unwrap();
        assert!(original.contains("aspect_ratio_index = \"22\""));
        assert!(original.contains("video_force_aspect = \"true\""));
        assert!(!original.contains("aspect_ratio_index = \"24\""));
        assert!(!original.contains("savefile_directory"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn keyboard_keys_are_unique_and_clear_of_active_hotkeys() {
        let keys: Vec<&str> = KEYBOARD_BINDINGS.iter().map(|(_, key)| *key).collect();
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len(), "a key is bound twice");
        // RetroArch's hotkeys that stay enabled, and OpenRetro's own F keys.
        for hotkey in [
            "f1",
            "f2",
            "f3",
            "f4",
            "f5",
            "f6",
            "f7",
            "f8",
            "f9",
            "f11",
            "scroll_lock",
            "backquote",
            "add",
            "subtract",
        ] {
            assert!(!keys.contains(&hotkey), "{hotkey} is a hotkey");
        }
    }

    #[test]
    fn ps2_mtvu_follows_the_cpu_threshold_and_is_written_with_resolution() {
        let root = std::env::temp_dir().join(format!("openretro-mtvu-{}", uuid::Uuid::new_v4()));
        set_core_options(&root, "LRPS2", &ps2_options(Some("4x"), 3)).unwrap();
        let file = root.join("LRPS2/LRPS2.opt");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("pcsx2_mtvu = \"enabled\""));
        assert!(text.contains("pcsx2_upscale_multiplier = \"4x\""));
        set_core_options(&root, "LRPS2", &ps2_options(None, 2)).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("pcsx2_mtvu = \"disabled\""));
        assert!(!text.contains("enabled"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn core_options_update_owned_keys_and_keep_the_rest() {
        let root = std::env::temp_dir().join(format!("openretro-opt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("LRPS2")).unwrap();
        std::fs::write(
            root.join("LRPS2/LRPS2.opt"),
            "pcsx2_bios = \"scph.bin\"\npcsx2_upscale_multiplier = \"1x (Native)\"\n",
        )
        .unwrap();
        set_core_options(
            &root,
            "LRPS2",
            &[("pcsx2_upscale_multiplier", ps2_upscale(Some("4x")))],
        )
        .unwrap();
        let text = std::fs::read_to_string(root.join("LRPS2/LRPS2.opt")).unwrap();
        assert_eq!(
            text,
            "pcsx2_bios = \"scph.bin\"\npcsx2_upscale_multiplier = \"4x\"\n"
        );
        std::fs::remove_dir_all(root.join("LRPS2")).unwrap();
        set_core_options(
            &root,
            "LRPS2",
            &[("pcsx2_upscale_multiplier", ps2_upscale(None))],
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("LRPS2/LRPS2.opt")).unwrap(),
            "pcsx2_upscale_multiplier = \"2x\"\n"
        );
        assert_eq!(ps2_upscale(Some("1x")), "1x (Native)");
        assert_eq!(ps2_upscale(Some("bogus")), "2x");
        // Without OpenGL, N64 draws in software with a low-level RSP.
        assert!(n64_options(true).contains(&("mupen64plus-rdp-plugin", "angrylion")));
        assert!(n64_options(true).contains(&("mupen64plus-rsp-plugin", "parallel")));
        assert!(n64_options(false).contains(&("mupen64plus-rdp-plugin", "gliden64")));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn game_keeps_runtime_saves_and_resume_can_be_disabled() {
        let root = std::env::temp_dir().join(format!("openretro-player-{}", uuid::Uuid::new_v4()));
        let hash = "a".repeat(64);
        let path =
            prepare_game(&root, &root.join("retroarch.exe"), &hash, true, true, false, None, &KeyLayout::default()).unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("savestate_auto_save = \"true\""));
        assert!(text.contains("savestate_auto_load = \"true\""));
        assert!(text.contains("input_player4_joypad_index = \"3\""));
        let default = prepare_game(
            &root,
            &root.join("retroarch.exe"),
            &hash,
            false,
            false,
            false,
            None,
            &KeyLayout::default(),
        )
        .unwrap();
        let text = std::fs::read_to_string(default).unwrap();
        assert!(text.contains("savestate_auto_load = \"false\""));
        assert!(!text.contains("savefile_directory"));
        assert!(!text.contains("savestate_directory"));
        assert!(text.contains(&format!(
            "system_directory = \"{}\"",
            quoted_path(&root.join("system"))
        )));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn prepares_private_config_without_changing_existing_saves() {
        let root = std::env::temp_dir().join(format!("openretro-menu-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("runtime")).unwrap();
        let original = root.join("runtime/retroarch.cfg");
        std::fs::write(&original, "savefile_directory = \"custom\"\n").unwrap();
        let hash = "a".repeat(64);
        let config = prepare(
            &root.join("data"),
            &root.join("runtime/retroarch.exe"),
            &hash,
            &KeyLayout::default(),
        )
        .unwrap();
        let text = std::fs::read_to_string(config).unwrap();
        assert!(text.contains("video_fullscreen = \"false\""));
        assert!(text.contains("input_menu_toggle_gamepad_combo = \"0\""));
        assert!(text.contains("stdin_cmd_enable = \"true\""));
        assert!(text.contains("network_cmd_enable = \"false\""));
        assert!(text.contains("menu_pause_libretro = \"true\""));
        // OpenRetro confirms quit and reset itself; one command must be enough.
        assert!(text.contains("quit_press_twice = \"false\""));
        assert!(text.contains("input_player1_l2 = \"e\""));
        assert!(text.contains("input_player1_l_x_plus = \"l\""));
        assert!(text.contains("input_exit_emulator = \"nul\""));
        assert!(text.contains("input_quit_gamepad_combo = \"0\""));
        if cfg!(target_os = "linux") {
            assert!(text.contains("input_driver = \"x\""));
        }
        assert!(text.contains("network_remote_enable_user_p4 = \"true\""));
        assert!(text.contains("menu_driver = \"rgui\""));
        assert!(!text.contains("savefile_directory"));
        assert!(!text.contains("savestate_directory"));
        assert_eq!(
            std::fs::read_to_string(original).unwrap(),
            "savefile_directory = \"custom\"\n"
        );
        assert!(root.join("data/screenshots").join(hash).is_dir());
        let second_hash = "b".repeat(64);
        let second = prepare(
            &root.join("data"),
            &root.join("runtime/retroarch.exe"),
            &second_hash,
            &KeyLayout::default(),
        )
        .unwrap();
        assert!(std::fs::read_to_string(second)
            .unwrap()
            .contains(&second_hash));
        assert!(!text.contains(&second_hash));
        assert!(prepare(
            &root.join("data"),
            &root.join("runtime/retroarch.exe"),
            "../outside",
            &KeyLayout::default()
        )
        .is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn chosen_keys_replace_the_defaults_and_reach_the_config() {
        let settings = serde_json::json!({
            "keyboardBindings": { "a": "u", "up": "num8", "start": "space" }
        });
        let keys = KeyLayout::from_settings(Some(&settings));
        let text = keyboard_bindings(&keys);
        assert!(text.contains("input_player1_a = \"u\"\n"));
        assert!(text.contains("input_player1_up = \"num8\"\n"));
        assert!(text.contains("input_player1_start = \"space\"\n"));
        // Untouched buttons keep their defaults, and hotkeys stay disabled.
        assert!(text.contains("input_player1_b = \"z\"\n"));
        assert!(text.contains("input_toggle_fast_forward = \"nul\"\n"));
        assert_eq!(text.matches("input_player1_a =").count(), 1);
    }

    #[test]
    fn a_broken_layout_falls_back_to_the_defaults() {
        let defaults = KeyLayout::default();
        assert_eq!(KeyLayout::from_settings(None), defaults);
        assert_eq!(
            KeyLayout::from_settings(Some(&serde_json::json!({ "keyboardBindings": {} }))),
            defaults
        );
        for broken in [
            serde_json::json!({ "a": "f2" }),
            serde_json::json!({ "a": "escape" }),
            serde_json::json!({ "a": "scroll_lock" }),
            serde_json::json!({ "a": "backquote" }),
            serde_json::json!({ "a": "add" }),
            serde_json::json!({ "a": "nul" }),
            serde_json::json!({ "a": "x\"\ninput_exit_emulator = \"q" }),
            serde_json::json!({ "a": 7 }),
            // B already has Z by default.
            serde_json::json!({ "a": "z" }),
        ] {
            let settings = serde_json::json!({ "keyboardBindings": broken });
            assert_eq!(KeyLayout::from_settings(Some(&settings)), defaults, "{broken}");
        }
        // Swapping two keys is a valid layout.
        let swapped = serde_json::json!({ "keyboardBindings": { "a": "z", "b": "x" } });
        assert_ne!(KeyLayout::from_settings(Some(&swapped)), defaults);
    }
}
