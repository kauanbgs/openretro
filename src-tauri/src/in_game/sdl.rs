//! Reuse the managed runtime's SDL2; no second controller library is downloaded.
//! SDL's background HID support exposes the DS4 Guide button that WinMM can omit.
use std::{ffi::c_void, path::Path};

/// The runtime's SDL2 library, relative to the runtime executable's folder.
#[cfg(windows)]
pub const RUNTIME_LIBRARY: &str = "SDL2.dll";
#[cfg(not(windows))]
pub const RUNTIME_LIBRARY: &str = "lib/libSDL2-2.0.so.0";

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}
struct Library(*mut c_void);
// SDL is only called from the in-game loop's thread; the handle itself is plain data.
unsafe impl Send for Library {}
impl Library {
    /// Loads only this absolute library and its own dependencies.
    fn open(path: &Path) -> Option<Self> {
        #[cfg(windows)]
        let module = {
            use std::os::windows::ffi::OsStrExt;
            let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), 0x1100) }
        };
        #[cfg(not(windows))]
        let module = {
            use std::os::unix::ffi::OsStrExt;
            let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
            unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
        };
        (!module.is_null()).then_some(Self(module))
    }
    /// The address of a NUL-terminated symbol name, or null.
    fn symbol(&self, name: &[u8]) -> *mut c_void {
        lookup(self.0, name)
    }
}
fn lookup(module: *mut c_void, name: &[u8]) -> *mut c_void {
    #[cfg(windows)]
    unsafe {
        GetProcAddress(module, name.as_ptr())
    }
    #[cfg(not(windows))]
    unsafe {
        libc::dlsym(module, name.as_ptr().cast())
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            FreeLibrary(self.0);
        }
        #[cfg(not(windows))]
        unsafe {
            libc::dlclose(self.0);
        }
    }
}
pub struct Sdl {
    _library: Library,
    quit: unsafe extern "C" fn(u32),
    update: unsafe extern "C" fn(),
    count: unsafe extern "C" fn() -> i32,
    is_controller: unsafe extern "C" fn(i32) -> i32,
    open: unsafe extern "C" fn(i32) -> *mut c_void,
    close: unsafe extern "C" fn(*mut c_void),
    attached: unsafe extern "C" fn(*mut c_void) -> i32,
    button: unsafe extern "C" fn(*mut c_void, i32) -> u8,
    axis: unsafe extern "C" fn(*mut c_void, i32) -> i16,
    controllers: Vec<*mut c_void>,
}
impl Sdl {
    pub fn load(path: &Path) -> Option<Self> {
        if !path.is_absolute() || !path.is_file() {
            return None;
        }
        let library = Library::open(path)?;
        let module = library.0;
        unsafe {
            macro_rules! symbol {
                ($name:literal, $ty:ty) => {{
                    let address = lookup(module, concat!($name, "\0").as_bytes());
                    if address.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*mut c_void, $ty>(address)
                }};
            }
            let hint = symbol!(
                "SDL_SetHint",
                unsafe extern "C" fn(*const u8, *const u8) -> i32
            );
            hint(
                b"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS\0".as_ptr(),
                b"1\0".as_ptr(),
            );
            hint(b"SDL_JOYSTICK_HIDAPI_PS4\0".as_ptr(), b"1\0".as_ptr());
            let init = symbol!("SDL_InitSubSystem", unsafe extern "C" fn(u32) -> i32);
            let mut driver = Self {
                _library: library,
                quit: symbol!("SDL_QuitSubSystem", unsafe extern "C" fn(u32)),
                update: symbol!("SDL_GameControllerUpdate", unsafe extern "C" fn()),
                count: symbol!("SDL_NumJoysticks", unsafe extern "C" fn() -> i32),
                is_controller: symbol!("SDL_IsGameController", unsafe extern "C" fn(i32) -> i32),
                open: symbol!(
                    "SDL_GameControllerOpen",
                    unsafe extern "C" fn(i32) -> *mut c_void
                ),
                close: symbol!("SDL_GameControllerClose", unsafe extern "C" fn(*mut c_void)),
                attached: symbol!(
                    "SDL_GameControllerGetAttached",
                    unsafe extern "C" fn(*mut c_void) -> i32
                ),
                button: symbol!(
                    "SDL_GameControllerGetButton",
                    unsafe extern "C" fn(*mut c_void, i32) -> u8
                ),
                axis: symbol!(
                    "SDL_GameControllerGetAxis",
                    unsafe extern "C" fn(*mut c_void, i32) -> i16
                ),
                controllers: Vec::new(),
            };
            if init(0x2000) != 0 {
                return None;
            }
            // We pump manually and never accumulate an unconsumed SDL event queue.
            symbol!(
                "SDL_GameControllerEventState",
                unsafe extern "C" fn(i32) -> i32
            )(0);
            symbol!("SDL_JoystickEventState", unsafe extern "C" fn(i32) -> i32)(0);
            driver.rescan();
            Some(driver)
        }
    }
    pub fn rescan(&mut self) {
        unsafe {
            for controller in self.controllers.drain(..) {
                (self.close)(controller);
            }
            (self.update)();
            for index in 0..(self.count)().clamp(0, 16) {
                if (self.is_controller)(index) == 0 {
                    continue;
                }
                let controller = (self.open)(index);
                if !controller.is_null() {
                    self.controllers.push(controller);
                }
            }
        }
        log::debug!(
            "OpenRetro SDL background controllers: {}",
            self.controllers.len()
        );
    }
    /// The type (`SDL_GameControllerType`) and name of each connected
    /// controller, in SDL's order.
    pub fn controller_types(&self) -> Vec<(i32, String)> {
        unsafe {
            let kind = self._library.symbol(c"SDL_GameControllerTypeForIndex".to_bytes_with_nul());
            let name = self._library.symbol(c"SDL_GameControllerNameForIndex".to_bytes_with_nul());
            if kind.is_null() || name.is_null() {
                return Vec::new();
            }
            let kind = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(kind);
            let name = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> *const std::ffi::c_char>(name);
            (self.update)();
            (0..(self.count)().clamp(0, 16))
                .filter(|&index| (self.is_controller)(index) != 0)
                .map(|index| {
                    let label = name(index);
                    let label = if label.is_null() {
                        String::new()
                    } else {
                        std::ffi::CStr::from_ptr(label).to_string_lossy().into_owned()
                    };
                    (kind(index), label)
                })
                .collect()
        }
    }
    /// The SDL GUID (16 bytes) of each connected controller, in SDL's order.
    pub fn controller_guids(&self) -> Vec<[u8; 16]> {
        #[repr(C)]
        struct Guid([u8; 16]);
        unsafe {
            let guid = self._library.symbol(c"SDL_JoystickGetDeviceGUID".to_bytes_with_nul());
            if guid.is_null() {
                return Vec::new();
            }
            let guid = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> Guid>(guid);
            (self.update)();
            (0..(self.count)().clamp(0, 16))
                .filter(|&index| (self.is_controller)(index) != 0)
                .map(|index| guid(index).0)
                .collect()
        }
    }
    pub fn sample(&self) -> (bool, u32) {
        let mut guide = false;
        let mut menu = 0;
        unsafe {
            (self.update)();
            for &controller in &self.controllers {
                if (self.attached)(controller) == 0 {
                    continue;
                }
                let pressed = |id| (self.button)(controller, id) != 0;
                guide |= pressed(5) || (pressed(4) && pressed(6));
                for (id, bit) in [(0, 1), (1, 2), (11, 4), (12, 8), (13, 16), (14, 32)] {
                    if pressed(id) {
                        menu |= bit;
                    }
                }
                let x = (self.axis)(controller, 0);
                let y = (self.axis)(controller, 1);
                if x < -16000 {
                    menu |= 16;
                }
                if x > 16000 {
                    menu |= 32;
                }
                if y < -16000 {
                    menu |= 4;
                }
                if y > 16000 {
                    menu |= 8;
                }
            }
        }
        (guide, menu)
    }
}
impl Drop for Sdl {
    fn drop(&mut self) {
        unsafe {
            for controller in self.controllers.drain(..) {
                (self.close)(controller);
            }
            (self.quit)(0x2000);
        }
    }
}
