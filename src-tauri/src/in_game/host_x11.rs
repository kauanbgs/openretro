//! Hosts the game window inside OpenRetro's main window on Linux, as host.rs
//! does on Windows. OpenRetro runs on X11 (XWayland on Wayland desktops, see
//! `linux::prefer_x11`), so the emulator's X11 window becomes a child of the
//! launcher's window: one fullscreen application, the game still a separate
//! process. Everything goes through a private X connection, so a window that
//! disappeared returns an error here instead of reaching GTK's error handler.
use super::screen_view::ScreenView;
use crate::database::{error, Result};
use std::{
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _,
            EventMask, InputFocus, MapState, Rectangle, StackMode, Window, CLIENT_MESSAGE_EVENT,
        },
    },
    rust_connection::RustConnection,
    CURRENT_TIME,
};

pub struct Embedded {
    pub window: isize,
    pub covered: Vec<isize>,
}

struct Display {
    connection: RustConnection,
    root: Window,
    pid: Atom,
    protocols: Atom,
    delete: Atom,
}

/// The shared X connection, opened on first use. Requests are serialized:
/// they are few and small, and the in-game loop and commands both use it.
fn display() -> Option<std::sync::MutexGuard<'static, Display>> {
    static DISPLAY: OnceLock<Option<Mutex<Display>>> = OnceLock::new();
    DISPLAY
        .get_or_init(|| {
            let (connection, screen) = x11rb::connect(None)
                .map_err(|e| log::warn!("No X11 display for the game window: {e}"))
                .ok()?;
            let root = connection.setup().roots[screen].root;
            let atom = |name: &[u8]| -> Option<Atom> {
                Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom)
            };
            let pid = atom(b"_NET_WM_PID")?;
            let protocols = atom(b"WM_PROTOCOLS")?;
            let delete = atom(b"WM_DELETE_WINDOW")?;
            Some(Mutex::new(Display { connection, root, pid, protocols, delete }))
        })
        .as_ref()?
        .lock()
        .ok()
}

impl Display {
    fn children(&self, window: Window) -> Vec<Window> {
        self.connection
            .query_tree(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|tree| tree.children)
            .unwrap_or_default()
    }
    fn parent(&self, window: Window) -> Option<Window> {
        let tree = self.connection.query_tree(window).ok()?.reply().ok()?;
        (tree.parent != x11rb::NONE).then_some(tree.parent)
    }
    fn window_pid(&self, window: Window) -> Option<u32> {
        let reply = self
            .connection
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let pid = reply.value32()?.next();
        pid
    }
    fn area(&self, window: Window) -> Option<u32> {
        let attributes = self.connection.get_window_attributes(window).ok()?.reply().ok()?;
        if attributes.map_state != MapState::VIEWABLE {
            return None;
        }
        let geometry = self.connection.get_geometry(window).ok()?.reply().ok()?;
        Some(u32::from(geometry.width) * u32::from(geometry.height))
    }
    fn size(&self, window: Window) -> Option<(u16, u16)> {
        let geometry = self.connection.get_geometry(window).ok()?.reply().ok()?;
        Some((geometry.width, geometry.height))
    }
    /// The process's largest shown window, among top-level windows and the
    /// ones a window manager wrapped in a frame. Windows already inside
    /// OpenRetro are skipped: only one that is out on its own is found.
    fn process_window(&self, pid: u32, skip: Option<Window>) -> Option<Window> {
        let mut best: Option<(u32, Window)> = None;
        let mut pending: Vec<(Window, u8)> =
            self.children(self.root).into_iter().map(|w| (w, 0)).collect();
        while let Some((window, depth)) = pending.pop() {
            if Some(window) == skip {
                continue;
            }
            if self.window_pid(window) == Some(pid) {
                if let Some(area) = self.area(window).filter(|area| *area > 1) {
                    if best.is_none_or(|(largest, _)| area > largest) {
                        best = Some((area, window));
                    }
                }
                continue;
            }
            // Reparenting window managers put clients one or two levels down.
            if depth < 2 {
                pending.extend(self.children(window).into_iter().map(|w| (w, depth + 1)));
            }
        }
        best.map(|(_, window)| window)
    }
    fn exists(&self, window: Window) -> bool {
        self.connection
            .get_window_attributes(window)
            .ok()
            .is_some_and(|cookie| cookie.reply().is_ok())
    }
    fn flush(&self) {
        let _ = self.connection.flush();
    }
}

fn process_exited(pid: u32) -> bool {
    !std::path::Path::new(&format!("/proc/{pid}")).exists()
        || std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|stat| stat.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('Z')))
}

/// OpenRetro's main window, fullscreen and shown, as an X11 window id.
fn game_parent(app: &tauri::AppHandle) -> Result<Window> {
    let main = app
        .get_webview_window("main")
        .ok_or("A janela principal do OpenRetro não está disponível.")?;
    main.set_fullscreen(true).map_err(error)?;
    main.show().map_err(error)?;
    main_window(&main)
}

fn main_window(main: &tauri::WebviewWindow) -> Result<Window> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match main.window_handle().map_err(error)?.as_raw() {
        RawWindowHandle::Xlib(handle) => Ok(handle.window as Window),
        RawWindowHandle::Xcb(handle) => Ok(handle.window.get()),
        _ => Err("A janela do OpenRetro não usa X11; o jogo abre em tela cheia à parte.".into()),
    }
}

pub fn embed(app: &tauri::AppHandle, pid: u32) -> Result<Embedded> {
    let parent = game_parent(app)?;
    // RPCS3 opens its window after loading the system software.
    let deadline = Instant::now() + Duration::from_secs(30);
    let child = loop {
        if process_exited(pid) {
            return Err(
                "O emulador encerrou antes de abrir a janela do jogo. Tente iniciar novamente."
                    .into(),
            );
        }
        let found = display()
            .ok_or("O OpenRetro não conseguiu falar com o servidor X.")?
            .process_window(pid, None);
        if let Some(window) = found {
            break window;
        }
        if Instant::now() >= deadline {
            return Err("O OpenRetro não encontrou a janela de vídeo do runtime.".into());
        }
        thread::sleep(Duration::from_millis(40));
    };
    log::info!("Embedding game window 0x{child:x} into 0x{parent:x}");
    attach(parent, child)
}

/// Makes `child` a borderless child filling OpenRetro's window.
fn attach(parent: Window, child: Window) -> Result<Embedded> {
    let x = display().ok_or("O OpenRetro não conseguiu falar com o servidor X.")?;
    let (width, height) = x
        .size(parent)
        .ok_or("O OpenRetro não conseguiu medir a área do jogo.")?;
    let c = &x.connection;
    // A reparented window is no longer managed: the window manager drops its
    // frame, taskbar entry and decorations.
    c.unmap_window(child).map_err(error)?;
    c.reparent_window(child, parent, 0, 0).map_err(error)?;
    c.configure_window(
        child,
        &ConfigureWindowAux::new()
            .x(0)
            .y(0)
            .width(u32::from(width.max(1)))
            .height(u32::from(height.max(1)))
            .border_width(0)
            .stack_mode(StackMode::ABOVE),
    )
    .map_err(error)?;
    c.map_window(child).map_err(error)?;
    x.flush();
    drop(x);
    // The window must be viewable before it can take the keyboard.
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        if display().is_some_and(|d| d.area(child).is_some()) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    focus(child as isize);
    Ok(Embedded { window: child as isize, covered: Vec::new() })
}

pub fn reveal(_windows: &[isize]) {}

pub fn focus(window: isize) -> bool {
    let Some(display) = display() else { return false };
    let window = window as Window;
    if window == 0 || !display.exists(window) {
        return false;
    }
    let c = &display.connection;
    let ok = c
        .configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))
        .is_ok()
        && c.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .is_ok_and(|cookie| cookie.check().is_ok());
    display.flush();
    ok
}

/// Asks the game window to close, as its close button would.
pub fn close(window: isize) -> bool {
    let Some(display) = display() else { return false };
    let window = window as Window;
    if window == 0 || !display.exists(window) {
        return false;
    }
    let event = ClientMessageEvent {
        response_type: CLIENT_MESSAGE_EVENT,
        format: 32,
        sequence: 0,
        window,
        type_: display.protocols,
        data: [display.delete, 0, 0, 0, 0].into(),
    };
    let sent = display
        .connection
        .send_event(false, window, EventMask::NO_EVENT, event)
        .is_ok();
    display.flush();
    sent
}

pub fn is_open(window: isize) -> bool {
    window != 0 && display().is_some_and(|d| d.exists(window as Window))
}

/// Whether the game window still sits inside OpenRetro's main window.
pub fn inside(app: &tauri::AppHandle, window: isize) -> bool {
    let Some(parent) = app.get_webview_window("main").and_then(|m| main_window(&m).ok()) else {
        return false;
    };
    display().is_some_and(|d| d.parent(window as Window) == Some(parent))
}

/// Puts the game window back inside OpenRetro when it is out on its own;
/// None means there is nothing to bring back.
pub fn reembed(app: &tauri::AppHandle, pid: u32) -> Result<Option<Embedded>> {
    let parent = match app.get_webview_window("main") {
        Some(main) => main_window(&main)?,
        None => return Ok(None),
    };
    let found = display().and_then(|d| {
        // Windows already inside OpenRetro are not candidates.
        let inside: Vec<Window> = d.children(parent);
        let window = d.process_window(pid, None)?;
        (!inside.contains(&window)).then_some(window)
    });
    let Some(child) = found else { return Ok(None) };
    log::warn!("Game window 0x{child:x} was outside OpenRetro; embedding it again");
    attach(game_parent(app)?, child).map(Some)
}

/// The window that has the keyboard and the top-level window holding it.
pub fn keyboard_owner() -> Option<Window> {
    let display = display()?;
    let focus = display.connection.get_input_focus().ok()?.reply().ok()?.focus;
    Some(focus)
}

/// Whether `window` is `ancestor` or sits somewhere inside it.
pub fn within(window: Window, ancestor: Window) -> bool {
    let Some(display) = display() else { return false };
    let mut current = window;
    for _ in 0..16 {
        if current == ancestor {
            return true;
        }
        match display.parent(current) {
            Some(parent) if parent != display.root => current = parent,
            _ => return false,
        }
    }
    false
}

/// OpenRetro's main window id, for the in-game loop.
pub fn main_window_id(app: &tauri::AppHandle) -> Option<Window> {
    main_window(&app.get_webview_window("main")?).ok()
}

/// The keys held right now, as a bitmap indexed by X keycode.
pub fn keymap() -> Option<[u8; 32]> {
    let display = display()?;
    let reply = display.connection.query_keymap().ok()?.reply().ok()?;
    Some(reply.keys)
}

/// The X keycode that types `keysym` (for example 0xffbe for F1).
pub fn keycode(keysym: u32) -> Option<u8> {
    let display = display()?;
    let setup = display.connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let mapping = display
        .connection
        .get_keyboard_mapping(first, last - first + 1)
        .ok()?
        .reply()
        .ok()?;
    let per = usize::from(mapping.keysyms_per_keycode.max(1));
    mapping
        .keysyms
        .chunks(per)
        .position(|syms| syms.contains(&keysym))
        .map(|index| first + index as u8)
}

/// Whether the key with this keycode is held in `keys`.
pub fn held(keys: &[u8; 32], code: Option<u8>) -> bool {
    code.is_some_and(|code| keys[usize::from(code / 8)] & (1 << (code % 8)) != 0)
}

/// Places and clips the game window for the chosen screen view.
pub fn apply_view(window: isize, view: ScreenView) -> Result<()> {
    let display = display().ok_or("O OpenRetro não conseguiu falar com o servidor X.")?;
    let child = window as Window;
    if !display.exists(child) {
        return Err("A janela do jogo foi encerrada.".into());
    }
    let parent = display.parent(child).ok_or("Não foi possível medir a tela do jogo.")?;
    let (width, height) = display.size(parent).ok_or("Não foi possível medir a tela do jogo.")?;
    let p = view.placement(i32::from(width), i32::from(height));
    let (left, top, right, bottom) = p.clip;
    let c = &display.connection;
    c.configure_window(
        child,
        &ConfigureWindowAux::new()
            .x(p.x)
            .y(p.y)
            .width(p.width.max(1) as u32)
            .height(p.height.max(1) as u32),
    )
    .map_err(error)?;
    // Shape the window so only the chosen part shows, as SetWindowRgn does.
    let clip = Rectangle {
        x: left as i16,
        y: top as i16,
        width: (right - left).max(1) as u16,
        height: (bottom - top).max(1) as u16,
    };
    if c.shape_rectangles(
        shape::SO::SET,
        shape::SK::BOUNDING,
        x11rb::protocol::xproto::ClipOrdering::UNSORTED,
        child,
        0,
        0,
        &[clip],
    )
    .is_err()
    {
        log::warn!("The X server has no SHAPE extension; the screen view is not clipped");
    }
    display.flush();
    Ok(())
}

/// A copy of what `window` shows (children included), as B, G, R, X bytes
/// with `width * 4` per row. The window must be on screen or redirected by a
/// compositor; a covered part reads as whatever covers it.
pub fn capture(window: isize, buffer: &mut Vec<u8>) -> Option<(u32, u32)> {
    use x11rb::protocol::xproto::ImageFormat;
    let display = display()?;
    let window = window as Window;
    let (width, height) = display.size(window)?;
    let reply = display
        .connection
        .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0)
        .ok()?
        .reply()
        .ok()?;
    // 24- and 32-bit visuals both store 32 bits per pixel.
    let expected = usize::from(width) * usize::from(height) * 4;
    if reply.data.len() < expected || !matches!(reply.depth, 24 | 32) {
        return None;
    }
    buffer.clear();
    buffer.extend_from_slice(&reply.data[..expected]);
    Some((u32::from(width), u32::from(height)))
}
