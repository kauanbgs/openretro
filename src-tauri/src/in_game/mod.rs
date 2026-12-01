use crate::database::{error, Result};
use serde::Serialize;
use std::{io::Write, process::ChildStdin, sync::Mutex};
use tauri::{Emitter, Manager};
#[cfg(target_os = "windows")]
mod controller;
#[cfg(target_os = "linux")]
#[path = "controller_linux.rs"]
mod controller;
#[cfg(target_os = "windows")]
mod host;
#[cfg(target_os = "linux")]
#[path = "host_x11.rs"]
mod host;
pub mod party_chat;
mod screen_view;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod sdl;
use screen_view::ScreenView;
#[cfg(target_os = "windows")]
pub(crate) use host::Chrome;

/// Whether an emulator has a menu or dialog of its own open.
#[cfg(target_os = "windows")]
pub(crate) fn has_popup(pid: u32) -> bool {
    host::has_popup(pid)
}

#[derive(Default)]
pub struct InGameService(Mutex<Option<Session>>, std::sync::atomic::AtomicBool);
struct Session {
    info: SessionInfo,
    stdin: Option<ChildStdin>,
    pid: u32,
    sdl_library: Option<std::path::PathBuf>,
    embedded_window: Option<isize>,
    /// Launcher views hidden so they cannot paint over the embedded game.
    covered_views: Vec<isize>,
    main_was_fullscreen: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    id: String,
    title: String,
    open: bool,
    slot: i32,
    screen_view: ScreenView,
    view_available: bool,
    /// RetroAchievements hardcore: states can be saved but never loaded.
    hardcore: bool,
    /// Shown inside OpenRetro, where Party and phones can capture it.
    #[serde(skip)]
    hosted: bool,
}
impl SessionInfo {
    pub fn remote_available(&self) -> bool {
        self.hosted
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn title(&self) -> &str {
        &self.title
    }
}

pub struct SessionGuard {
    app: tauri::AppHandle,
    id: String,
}
impl SessionGuard {
    pub fn window_closed(&self) -> bool {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let service = self.app.state::<InGameService>();
            return service
                .0
                .lock()
                .ok()
                .and_then(|guard| {
                    guard
                        .as_ref()
                        .filter(|session| session.info.id == self.id)
                        .and_then(|session| session.embedded_window)
                })
                .is_some_and(|window| !host::is_open(window));
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        false
    }
    pub fn set_hardcore(&self, hardcore: bool) {
        let service = self.app.state::<InGameService>();
        let Ok(mut guard) = service.0.lock() else { return };
        if let Some(session) = guard.as_mut().filter(|session| session.info.id == self.id) {
            session.info.hardcore = hardcore;
        }
    }
    pub fn attach(&self, stdin: ChildStdin, pid: u32, executable: &std::path::Path) -> Result<()> {
        let service = self.app.state::<InGameService>();
        let mut guard = service.0.lock().map_err(error)?;
        let session = guard
            .as_mut()
            .filter(|session| session.info.id == self.id)
            .ok_or("A sessão do jogo foi encerrada.")?;
        session.stdin = Some(stdin);
        session.pid = pid;
        session.sdl_library = executable.parent().map(|path| path.join(sdl::RUNTIME_LIBRARY));
        if service.1.load(std::sync::atomic::Ordering::Acquire) {
            write_command(session, "OPENRETRO_PARTY 1")?;
        }
        drop(guard);
        self.host(pid)
    }
    /// Brings the runtime's game window back inside OpenRetro if it left, for
    /// example when the runtime recreated it. Cheap while it stays inside.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_variables))]
    pub fn keep_embedded(&self, pid: u32) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let service = self.app.state::<InGameService>();
            let current = service.0.lock().ok().and_then(|guard| {
                guard
                    .as_ref()
                    .filter(|session| session.info.id == self.id)
                    .map(|session| session.embedded_window)
            });
            let Some(current) = current else { return };
            if current.is_some_and(|window| host::inside(&self.app, window)) {
                return;
            }
            match host::reembed(&self.app, pid) {
                Ok(Some(embedded)) => {
                    if let Ok(mut guard) = service.0.lock() {
                        if let Some(session) =
                            guard.as_mut().filter(|session| session.info.id == self.id)
                        {
                            session.embedded_window = Some(embedded.window);
                            session.covered_views.extend(embedded.covered);
                        }
                    }
                }
                Ok(None) => {}
                Err(message) => log::warn!("Could not embed the runtime window again: {message}"),
            }
        }
    }
    /// The emulator window's menu bar and status bar, once its game draws.
    #[cfg(target_os = "windows")]
    pub fn chrome_insets(&self) -> Option<[i32; 4]> {
        host::chrome_insets(self.embedded()?)
    }
    /// Shows only the wanted bar of the emulator's window.
    #[cfg(target_os = "windows")]
    pub fn show_chrome(&self, insets: [i32; 4], bar: host::Chrome) {
        if let Some(window) = self.embedded() {
            host::show_chrome(window, insets, bar);
        }
    }
    /// The pointer's height in OpenRetro's window, and that window's height.
    #[cfg(target_os = "windows")]
    pub fn pointer_height(&self) -> Option<(i32, i32)> {
        host::pointer_height(self.embedded()?)
    }
    #[cfg(target_os = "windows")]
    fn embedded(&self) -> Option<isize> {
        let service = self.app.state::<InGameService>();
        let guard = service.0.lock().ok()?;
        guard
            .as_ref()
            .filter(|session| session.info.id == self.id)
            .and_then(|session| session.embedded_window)
    }
    /// Shows the process's game window inside OpenRetro's main window. RPCS3
    /// takes no commands, so its session only gets this: no command channel
    /// and no OpenRetro menu; its own PS button menu exits the game.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_variables))]
    pub fn host(&self, pid: u32) -> Result<()> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let service = self.app.state::<InGameService>();
            let embedded = host::embed(&self.app, pid)?;
            let mut guard = service.0.lock().map_err(error)?;
            let Some(session) = guard.as_mut().filter(|session| session.info.id == self.id) else {
                host::reveal(&embedded.covered);
                return Err("A sessão do jogo foi encerrada.".into());
            };
            session.embedded_window = Some(embedded.window);
            session.covered_views = embedded.covered;
            session.pid = pid;
            session.info.view_available = session.stdin.is_some();
            session.info.hosted = true;
        }
        Ok(())
    }
}
impl Drop for SessionGuard {
    fn drop(&mut self) {
        let service = self.app.state::<InGameService>();
        let mut was_fullscreen = None;
        if let Ok(mut guard) = service.0.lock() {
            if guard
                .as_ref()
                .is_some_and(|session| session.info.id == self.id)
            {
                if let Some(session) = guard.take() {
                    was_fullscreen = Some(session.main_was_fullscreen);
                    #[cfg(any(windows, target_os = "linux"))]
                    host::reveal(&session.covered_views);
                }
            }
        }
        if let Some(window) = self.app.get_webview_window("game-menu") {
            let _ = window.hide();
        }
        if let (Some(fullscreen), Some(window)) =
            (was_fullscreen, self.app.get_webview_window("main"))
        {
            let _ = window.set_fullscreen(fullscreen);
            let _ = window.set_focus();
        }
        let _ = self.app.emit("in-game-state", Option::<SessionInfo>::None);
    }
}
pub fn reserve(app: &tauri::AppHandle, id: &str, title: &str, slot: i32) -> Result<SessionGuard> {
    let service = app.state::<InGameService>();
    let mut guard = service.0.lock().map_err(error)?;
    if guard.is_some() {
        return Err("Um jogo já está em execução. Encerre-o antes de iniciar outro.".into());
    }
    let main_was_fullscreen = app
        .get_webview_window("main")
        .and_then(|window| window.is_fullscreen().ok())
        .unwrap_or(false);
    *guard = Some(Session {
        info: SessionInfo {
            id: id.into(),
            title: title.into(),
            open: false,
            slot,
            screen_view: ScreenView::default(),
            view_available: false,
            hardcore: false,
            hosted: false,
        },
        stdin: None,
        pid: 0,
        sdl_library: None,
        embedded_window: None,
        covered_views: Vec::new(),
        main_was_fullscreen,
    });
    Ok(SessionGuard {
        app: app.clone(),
        id: id.into(),
    })
}

/// Whether a Party is hosting, so a PS3 game seats its guests at launch.
pub(crate) fn party_input(app: &tauri::AppHandle) -> bool {
    app.state::<InGameService>()
        .1
        .load(std::sync::atomic::Ordering::Acquire)
}

/// The game's own process when it shares no sound of its own (RPCS3), so
/// its audio is captured from that process alone.
pub fn unshared_audio_pid(app: &tauri::AppHandle) -> Option<u32> {
    let service = app.state::<InGameService>();
    let guard = service.0.lock().ok()?;
    let session = guard.as_ref()?;
    (session.stdin.is_none() && session.info.hosted && session.pid != 0).then_some(session.pid)
}

pub(crate) fn set_party_input(app: &tauri::AppHandle, enabled: bool) -> Result<()> {
    let service = app.state::<InGameService>();
    let mut guard = service.0.lock().map_err(error)?;
    service
        .1
        .store(enabled, std::sync::atomic::Ordering::Release);
    if let Some(session) = guard.as_mut().filter(|session| session.stdin.is_some()) {
        write_command(
            session,
            if enabled {
                "OPENRETRO_PARTY 1"
            } else {
                "OPENRETRO_PARTY 0"
            },
        )?;
    }
    Ok(())
}

fn write_command(session: &mut Session, command: &str) -> Result<()> {
    let stdin = session
        .stdin
        .as_mut()
        .ok_or("O emulador ainda está sendo iniciado.")?;
    writeln!(stdin, "{command}")
        .map_err(|_| "O emulador não está mais conectado ao OpenRetro.".to_string())?;
    stdin.flush().map_err(error)
}
fn command_for(action: &str, slot: i32) -> Result<&'static str> {
    match action {
        "save" => Ok("SAVE_STATE"),
        "load" => Ok("LOAD_STATE"),
        "screenshot" => Ok("SCREENSHOT"),
        "reset" => Ok("RESET"),
        "quit" => Ok("QUIT"),
        "undo_load" => Ok("UNDO_LOAD_STATE"),
        "slot_next" if slot < 99 => Ok("STATE_SLOT_PLUS"),
        "slot_previous" if slot > 0 => Ok("STATE_SLOT_MINUS"),
        _ => Err("Ação de jogo inválida.".into()),
    }
}
#[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_variables))]
pub fn toggle(app: &tauri::AppHandle) -> Result<()> {
    let service = app.state::<InGameService>();
    let (info, pid, embedded_window) = {
        let mut guard = service.0.lock().map_err(error)?;
        let session = guard.as_mut().ok_or("Nenhum jogo em execução.")?;
        write_command(session, "PAUSE_TOGGLE")?;
        session.info.open = !session.info.open;
        (session.info.clone(), session.pid, session.embedded_window)
    };
    let window = app
        .get_webview_window("game-menu")
        .ok_or("A janela do menu não está disponível.")?;
    if info.open {
        // Without a window manager honoring fullscreen, cover the main window.
        #[cfg(target_os = "linux")]
        if let Some(main) = app.get_webview_window("main") {
            if let (Ok(position), Ok(size)) = (main.outer_position(), main.outer_size()) {
                let _ = window.set_position(position);
                let _ = window.set_size(size);
            }
        }
        window.set_always_on_top(true).map_err(error)?;
        window.show().map_err(error)?;
        window.set_focus().map_err(error)?;
    } else {
        window.hide().map_err(error)?;
        #[cfg(any(windows, target_os = "linux"))]
        if !embedded_window.is_some_and(host::focus) {
            controller::focus_process(pid);
        }
    }
    app.emit("in-game-state", Some(info)).map_err(error)
}

#[tauri::command]
pub fn in_game_status(app: tauri::AppHandle) -> Result<Option<SessionInfo>> {
    current_session(&app)
}

pub(crate) fn current_session(app: &tauri::AppHandle) -> Result<Option<SessionInfo>> {
    Ok(app
        .state::<InGameService>()
        .0
        .lock()
        .map_err(error)?
        .as_ref()
        .map(|session| session.info.clone()))
}
#[tauri::command]
pub fn in_game_action(app: tauri::AppHandle, action: String) -> Result<SessionInfo> {
    if action == "resume" {
        let open = in_game_status(app.clone())?.is_some_and(|session| session.open);
        if open {
            toggle(&app)?;
        }
        return in_game_status(app)?.ok_or("O jogo já foi encerrado.".into());
    }
    let service = app.state::<InGameService>();
    let info = {
        let mut guard = service.0.lock().map_err(error)?;
        let session = guard.as_mut().ok_or("Nenhum jogo em execução.")?;
        if !session.info.open {
            return Err("Abra o menu do jogo antes de usar esta ação.".into());
        }
        if action.starts_with("view_") {
            let mut view = session.info.screen_view;
            if !view.change(&action) {
                return Err("Ação de tela inválida.".into());
            }
            if !session.info.view_available {
                return Err("O recorte está disponível quando o jogo roda dentro da janela do OpenRetro.".into());
            }
            #[cfg(any(windows, target_os = "linux"))]
            host::apply_view(
                session
                    .embedded_window
                    .ok_or("A janela do jogo não está disponível.")?,
                view,
            )?;
            session.info.screen_view = view;
        } else {
            if session.info.hardcore && matches!(action.as_str(), "load" | "undo_load") {
                return Err("No modo hardcore do RetroAchievements não dá para carregar estados.".into());
            }
            let command = command_for(&action, session.info.slot)?;
            write_command(session, command)?;
            if action == "slot_next" {
                session.info.slot += 1;
            }
            if action == "slot_previous" {
                session.info.slot -= 1;
            }
        }
        session.info.clone()
    };
    app.emit("in-game-state", Some(info.clone()))
        .map_err(error)?;
    Ok(info)
}

/// Keep the local crop aligned after a resolution or window-size change.
pub fn resize_view(app: &tauri::AppHandle) {
    #[cfg(any(windows, target_os = "linux"))]
    if let Ok(guard) = app.state::<InGameService>().0.lock() {
        if let Some(session) = guard.as_ref() {
            if let Some(window) = session.embedded_window {
                if let Err(message) = host::apply_view(window, session.info.screen_view) {
                    log::warn!("Could not resize the game view: {message}");
                }
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = app;
}

/// What OpenRetro's window, or the game inside it, shows right now, for phone
/// play's screen capture. None while another window has the keyboard: the
/// copy would show whatever covers OpenRetro.
#[cfg(target_os = "linux")]
pub(crate) fn capture_screen(app: &tauri::AppHandle, buffer: &mut Vec<u8>) -> Option<(u32, u32)> {
    let main = host::main_window_id(app)?;
    if !host::keyboard_owner().is_some_and(|owner| host::within(owner, main)) {
        return None;
    }
    let shown = embedded_window(app).unwrap_or(main as isize);
    host::capture(shown, buffer)
}

/// The running runtime's process id, once it has started.
pub fn runtime_pid(app: &tauri::AppHandle) -> Option<u32> {
    let pid = app.state::<InGameService>().0.lock().ok()?.as_ref()?.pid;
    (pid != 0).then_some(pid)
}

/// The runtime's game window inside OpenRetro's main window, while one is shown.
pub fn embedded_window(app: &tauri::AppHandle) -> Option<isize> {
    app.state::<InGameService>()
        .0
        .lock()
        .ok()?
        .as_ref()?
        .embedded_window
}

/// Save, load, reset or quit without the PC's in-game menu, for a player on
/// another device. The PC overlay stays as it is.
pub fn remote_action(app: &tauri::AppHandle, action: &str) -> Result<()> {
    if !matches!(action, "save" | "load" | "reset" | "quit") {
        return Err("Ação de jogo inválida.".into());
    }
    let service = app.state::<InGameService>();
    let mut guard = service.0.lock().map_err(error)?;
    let session = guard.as_mut().ok_or("Nenhum jogo em execução.")?;
    // RPCS3 takes no commands: quitting closes its window, and OpenRetro
    // stops the process once it has had time to save.
    if session.stdin.is_none() && session.info.hosted {
        #[cfg(any(windows, target_os = "linux"))]
        if action == "quit" && session.embedded_window.is_some_and(host::close) {
            return Ok(());
        }
        return Err("Este console não tem estados salvos pelo OpenRetro.".into());
    }
    let command = command_for(action, session.info.slot)?;
    write_command(session, command)
}

/// Saves the running game into the automatic state, the one that resumes it
/// next time. The runtime has no command for a chosen slot, so it steps down
/// to the automatic slot (-1), saves and steps back: the player's slot and
/// manual states stay as they were. Skipped while the game menu is open.
/// Returns whether a save was requested.
pub fn autosave(app: &tauri::AppHandle, id: &str) -> Result<bool> {
    let service = app.state::<InGameService>();
    let mut guard = service.0.lock().map_err(error)?;
    let Some(session) = guard
        .as_mut()
        .filter(|session| session.info.id == id && !session.info.open)
    else {
        return Ok(false);
    };
    if session.stdin.is_none() {
        return Ok(false);
    }
    let steps = session.info.slot.max(0) + 1;
    for _ in 0..steps {
        write_command(session, "STATE_SLOT_MINUS")?;
    }
    write_command(session, "SAVE_STATE")?;
    for _ in 0..steps {
        write_command(session, "STATE_SLOT_PLUS")?;
    }
    Ok(true)
}

/// Whether save, load and reset reach the running game. RPCS3 has none.
pub fn states_available(app: &tauri::AppHandle) -> bool {
    app.state::<InGameService>()
        .0
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|session| session.stdin.is_some()))
        .unwrap_or(true)
}

#[tauri::command]
pub fn open_steam_controller_settings(app: tauri::AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window("game-menu") {
        window.set_always_on_top(false).map_err(error)?;
    }
    #[cfg(not(target_os = "windows"))]
    return Err(
        "Abra Steam → Configurações → Controle e desligue ‘Botão Guia coloca a Steam em foco’."
            .into(),
    );
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg("steam://settings/controller")
            .spawn()
            .map_err(error)?;
        Ok(())
    }
}

/// A hidden, transparent, full-screen window that floats over the game.
fn overlay_builder<'a>(
    app: &'a tauri::AppHandle,
    label: &str,
    title: &str,
    script: &str,
) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        label,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title(title)
    .initialization_script(script)
    .visible(false)
    .focused(false)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .fullscreen(true)
    .resizable(false);
    // Both WebViews share their browser profile. WebView2 refuses to create
    // this window with ERROR_INVALID_STATE if its browser arguments differ
    // from the already running main window's environment.
    #[cfg(windows)]
    let builder = match app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .and_then(|window| window.additional_browser_args.as_deref())
    {
        Some(arguments) => builder.additional_browser_args(arguments),
        None => builder,
    };
    builder
}

pub fn setup(app: &tauri::AppHandle) -> tauri::Result<()> {
    let window = overlay_builder(
        app,
        "game-menu",
        "OpenRetro · Menu do jogo",
        "window.__OPENRETRO_GAME_MENU__ = true;",
    )
    .build()?;
    let target = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if in_game_status(target.clone())
                .ok()
                .flatten()
                .is_some_and(|session| session.open)
            {
                let _ = toggle(&target);
            }
        }
    });
    party_chat::setup(app)?;
    #[cfg(any(windows, target_os = "linux"))]
    controller::start(app.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_arbitrary_commands_and_slot_overflow() {
        assert!(super::command_for("SAVE_STATE\nQUIT", 0).is_err());
        assert!(super::command_for("slot_previous", 0).is_err());
        assert!(super::command_for("slot_next", 99).is_err());
        assert_eq!(
            super::command_for("slot_previous", 1).unwrap(),
            "STATE_SLOT_MINUS"
        );
        assert_eq!(
            super::command_for("slot_next", 98).unwrap(),
            "STATE_SLOT_PLUS"
        );
    }
    #[test]
    fn cannot_control_a_session_before_the_process_is_attached() {
        let mut session = super::Session {
            info: super::SessionInfo {
                id: "test".into(),
                title: "Test".into(),
                open: false,
                slot: 0,
                screen_view: super::ScreenView::default(),
                view_available: false,
                hardcore: false,
                hosted: false,
            },
            stdin: None,
            pid: 0,
            sdl_library: None,
            embedded_window: None,
            covered_views: Vec::new(),
            main_was_fullscreen: false,
        };
        assert!(super::write_command(&mut session, "SAVE_STATE").is_err());
    }
}
