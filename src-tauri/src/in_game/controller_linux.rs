//! The in-game loop on Linux: F1 or a controller's Guide button opens
//! OpenRetro's game menu, which the controller then drives; T and M reach the
//! Party chat; Ctrl+Alt+Q closes an emulator that takes no commands. The same
//! rules as controller.rs on Windows, read from X11 (keyboard) and the
//! runtime's SDL2 (controllers), so they work while the game has the focus.
use super::{host, toggle, InGameService};
use std::{
    thread,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};

/// X keysyms of the keys the loop watches.
const F1: u32 = 0xffbe;
const KEY_T: u32 = 0x74;
const KEY_M: u32 = 0x6d;
const KEY_Q: u32 = 0x71;
const CONTROL: [u32; 2] = [0xffe3, 0xffe4];
const ALT: [u32; 2] = [0xffe9, 0xffea];

/// Windows brings the game's own process forward; on Linux the game window
/// lives inside OpenRetro's, and `host::focus` already gives it the keyboard.
pub fn focus_process(_pid: u32) {}

struct Keys {
    f1: Option<u8>,
    t: Option<u8>,
    m: Option<u8>,
    q: Option<u8>,
    control: [Option<u8>; 2],
    alt: [Option<u8>; 2],
}
impl Keys {
    fn load() -> Self {
        Self {
            f1: host::keycode(F1),
            t: host::keycode(KEY_T),
            m: host::keycode(KEY_M),
            q: host::keycode(KEY_Q),
            control: CONTROL.map(host::keycode),
            alt: ALT.map(host::keycode),
        }
    }
}

pub fn start(app: tauri::AppHandle) {
    thread::spawn(move || {
        let keys = Keys::load();
        let mut sdl: Option<super::sdl::Sdl> = None;
        let mut sdl_pid = 0;
        let mut previous = false;
        let mut scanned = Instant::now() - Duration::from_secs(10);
        let mut last_toggle = Instant::now() - Duration::from_secs(10);
        let mut previous_menu = 0u32;
        let mut previous_chat = false;
        let mut previous_mute = false;
        let mut previous_quit = false;
        let mut main_window = None;
        let mut repeats = [Instant::now(); 6];
        loop {
            let session = app
                .state::<InGameService>()
                .0
                .lock()
                .ok()
                .and_then(|guard| {
                    guard
                        .as_ref()
                        .filter(|s| s.stdin.is_some() || s.info.hosted)
                        .map(|s| (s.pid, s.info.open, s.sdl_library.clone(), s.stdin.is_some()))
                });
            let Some((pid, open, sdl_library, commands)) = session else {
                sdl = None;
                sdl_pid = 0;
                previous = false;
                previous_chat = false;
                previous_mute = false;
                previous_quit = false;
                thread::sleep(Duration::from_millis(150));
                continue;
            };
            if main_window.is_none() {
                main_window = host::main_window_id(&app);
            }
            // The game, embedded in OpenRetro's window, or that window has the keyboard.
            let game_foreground = match (host::keyboard_owner(), main_window) {
                (Some(owner), Some(main)) => host::within(owner, main),
                _ => false,
            };
            let held = host::keymap().unwrap_or([0; 32]);
            let down = |code| host::held(&held, code);
            let chat = !open && game_foreground && super::party_chat::active() && down(keys.t);
            if chat && !previous_chat {
                let target = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Err(error) = super::party_chat::compose(&target) {
                        log::warn!("Party chat: {error}");
                    }
                });
            }
            previous_chat = chat;
            let mute = !open && game_foreground && super::party_chat::active() && down(keys.m);
            if mute && !previous_mute {
                let _ = app.emit("party-mic-toggle", ());
            }
            previous_mute = mute;
            let quit = !commands
                && game_foreground
                && keys.control.iter().any(|code| down(*code))
                && keys.alt.iter().any(|code| down(*code))
                && down(keys.q);
            if quit && !previous_quit {
                if let Err(error) = super::remote_action(&app, "quit") {
                    log::warn!("Quit shortcut: {error}");
                }
            }
            previous_quit = quit;
            if !commands {
                thread::sleep(Duration::from_millis(25));
                continue;
            }
            if sdl_pid != pid {
                sdl = sdl_library.as_deref().and_then(super::sdl::Sdl::load);
                sdl_pid = pid;
                log::info!(
                    "OpenRetro background controller input: {}",
                    if sdl.is_some() { "SDL2" } else { "keyboard only (runtime SDL2 unavailable)" }
                );
            }
            if scanned.elapsed() > Duration::from_secs(3) {
                if let Some(driver) = &mut sdl {
                    driver.rescan();
                }
                scanned = Instant::now();
            }
            let (mut pressed, menu) =
                sdl.as_ref().map(super::sdl::Sdl::sample).unwrap_or((false, 0));
            if game_foreground || open {
                pressed |= down(keys.f1);
            }
            if pressed && !previous && last_toggle.elapsed() > Duration::from_millis(450) {
                let target = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Err(error) = toggle(&target) {
                        log::warn!("In-game menu: {error}");
                    }
                });
                last_toggle = Instant::now();
            }
            previous = pressed;
            for (index, key) in ["a", "b", "up", "down", "left", "right"].iter().enumerate() {
                let bit = 1u32 << index;
                if open
                    && menu & bit != 0
                    && (previous_menu & bit == 0
                        || (index >= 2 && repeats[index].elapsed() > Duration::from_millis(220)))
                {
                    let _ = app.emit("in-game-input", *key);
                    repeats[index] = Instant::now();
                }
            }
            previous_menu = menu;
            thread::sleep(Duration::from_millis(if open { 16 } else { 25 }));
        }
    });
}
