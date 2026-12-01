//! Party and phone players in emulators that read real controllers (RPCS3,
//! Switch emulators) on Linux. Windows hands them to RPCS3 through an XInput
//! shim and to SDL emulators as ViGEmBus pads; Linux creates one virtual pad
//! per player with uinput, laid out as the kernel's xpad driver lays out a
//! wired Xbox 360 controller (vendor 045e, product 028e), so SDL and every
//! emulator map it with no configuration.
//!
//! Creating devices needs write access to /dev/uinput. Steam's udev rules
//! (the steam-devices package) and most gaming distributions grant it to the
//! signed-in user; without it a Party game still starts, without guests' pads.
use super::input::PadState;
use std::{
    fs::File,
    io::Write,
    os::fd::AsRawFd,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Mutex,
    },
};

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const SYN_REPORT: u16 = 0;
const BUS_USB: u16 = 0x03;
/// xpad's buttons: A, B, X, Y (BTN_SOUTH, EAST, NORTH, WEST as the driver
/// names them), shoulders, Back, Start, Guide and the stick clicks.
const BTN_A: u16 = 0x130;
const BTN_B: u16 = 0x131;
const BTN_X: u16 = 0x133;
const BTN_Y: u16 = 0x134;
const BTN_TL: u16 = 0x136;
const BTN_TR: u16 = 0x137;
const BTN_SELECT: u16 = 0x13a;
const BTN_START: u16 = 0x13b;
const BTN_MODE: u16 = 0x13c;
const BTN_THUMBL: u16 = 0x13d;
const BTN_THUMBR: u16 = 0x13e;
const KEYS: [u16; 11] = [
    BTN_A, BTN_B, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL,
    BTN_THUMBR,
];
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_Z: u16 = 0x02;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

// ioctl numbers from <linux/uinput.h>.
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
const UI_DEV_SETUP: libc::c_ulong = 0x405c_5503;
const UI_ABS_SETUP: libc::c_ulong = 0x401c_5504;
const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
const UI_SET_ABSBIT: libc::c_ulong = 0x4004_5567;

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}
#[repr(C)]
struct Setup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}
#[repr(C)]
struct AbsSetup {
    code: u16,
    _pad: u16,
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// SDL's GUID for these pads (a wired Xbox 360 controller as xpad reports it).
pub const SDL_GUID: [u8; 16] =
    [0x03, 0, 0, 0, 0x5e, 0x04, 0, 0, 0x8e, 0x02, 0, 0, 0x10, 0x01, 0, 0];
/// SDL's name for them, which RPCS3 uses with a count in its device names.
pub const SDL_NAME: &str = "Xbox 360 Controller";

struct Pad {
    file: File,
    state: PadState,
}

impl Pad {
    fn create(player: u8) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags_nonblocking()
            .open("/dev/uinput")?;
        let fd = file.as_raw_fd();
        let ioctl = |request: libc::c_ulong, value: libc::c_ulong| -> std::io::Result<()> {
            if unsafe { libc::ioctl(fd, request as _, value) } < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        ioctl(UI_SET_EVBIT, EV_KEY.into())?;
        ioctl(UI_SET_EVBIT, EV_ABS.into())?;
        for key in KEYS {
            ioctl(UI_SET_KEYBIT, key.into())?;
        }
        for (code, minimum, maximum, fuzz, flat) in [
            (ABS_X, -32768, 32767, 16, 128),
            (ABS_Y, -32768, 32767, 16, 128),
            (ABS_RX, -32768, 32767, 16, 128),
            (ABS_RY, -32768, 32767, 16, 128),
            (ABS_Z, 0, 255, 0, 0),
            (ABS_RZ, 0, 255, 0, 0),
            (ABS_HAT0X, -1, 1, 0, 0),
            (ABS_HAT0Y, -1, 1, 0, 0),
        ] {
            ioctl(UI_SET_ABSBIT, code.into())?;
            let setup = AbsSetup {
                code,
                _pad: 0,
                value: 0,
                minimum,
                maximum,
                fuzz,
                flat,
                resolution: 0,
            };
            if unsafe { libc::ioctl(fd, UI_ABS_SETUP as _, &setup) } < 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        let mut name = [0u8; 80];
        let label = format!("OpenRetro Party Pad {player}");
        name[..label.len()].copy_from_slice(label.as_bytes());
        let setup = Setup {
            id: InputId { bustype: BUS_USB, vendor: 0x045e, product: 0x028e, version: 0x0110 },
            name,
            ff_effects_max: 0,
        };
        if unsafe { libc::ioctl(fd, UI_DEV_SETUP as _, &setup) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        ioctl(UI_DEV_CREATE, 0)?;
        Ok(Self { file, state: PadState::default() })
    }

    fn write(&mut self, state: PadState) {
        let mut events = Vec::new();
        for (kind, code, value) in changes(self.state, state) {
            events.extend_from_slice(&event(kind, code, value));
        }
        if events.is_empty() {
            return;
        }
        events.extend_from_slice(&event(EV_SYN, SYN_REPORT, 0));
        if self.file.write_all(&events).is_ok() {
            self.state = state;
        }
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY as _);
        }
    }
}

trait Nonblocking {
    fn custom_flags_nonblocking(&mut self) -> &mut Self;
}
impl Nonblocking for std::fs::OpenOptions {
    fn custom_flags_nonblocking(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NONBLOCK)
    }
}

/// A `struct input_event`: a zero timestamp (the kernel stamps it), type,
/// code and value.
fn event(kind: u16, code: u16, value: i32) -> [u8; 24] {
    let mut bytes = [0u8; 24];
    bytes[16..18].copy_from_slice(&kind.to_ne_bytes());
    bytes[18..20].copy_from_slice(&code.to_ne_bytes());
    bytes[20..24].copy_from_slice(&value.to_ne_bytes());
    bytes
}

/// RetroPad bits (B, Y, Select, Start, Up, Down, Left, Right, A, X, L, R, L2,
/// R2, L3, R3) by position: RetroPad B is the bottom button, Xbox A.
const BUTTONS: [Option<u16>; 16] = [
    Some(BTN_A),
    Some(BTN_X),
    Some(BTN_SELECT),
    Some(BTN_START),
    None,
    None,
    None,
    None,
    Some(BTN_B),
    Some(BTN_Y),
    Some(BTN_TL),
    Some(BTN_TR),
    None,
    None,
    Some(BTN_THUMBL),
    Some(BTN_THUMBR),
];

/// The input events that turn `from` into `to`. libretro's sticks point down
/// for positive Y, as evdev's do.
fn changes(from: PadState, to: PadState) -> Vec<(u16, u16, i32)> {
    let held = |state: PadState, bit: u16| state.buttons & (1 << bit) != 0;
    let mut events = Vec::new();
    for (bit, key) in BUTTONS.iter().enumerate() {
        let bit = bit as u16;
        if let Some(key) = key {
            if held(from, bit) != held(to, bit) {
                events.push((EV_KEY, *key, i32::from(held(to, bit))));
            }
        }
    }
    let hat = |state: PadState, negative: u16, positive: u16| {
        i32::from(held(state, positive)) - i32::from(held(state, negative))
    };
    let trigger = |state: PadState, bit: u16| if held(state, bit) { 255 } else { 0 };
    let absolute = |state: PadState| {
        [
            (ABS_X, i32::from(state.axes[0])),
            (ABS_Y, i32::from(state.axes[1])),
            (ABS_RX, i32::from(state.axes[2])),
            (ABS_RY, i32::from(state.axes[3])),
            (ABS_Z, trigger(state, 12)),
            (ABS_RZ, trigger(state, 13)),
            (ABS_HAT0X, hat(state, 6, 7)),
            (ABS_HAT0Y, hat(state, 4, 5)),
        ]
    };
    for ((code, old), (_, new)) in absolute(from).into_iter().zip(absolute(to)) {
        if old != new {
            events.push((EV_ABS, code, new));
        }
    }
    events
}

static ACTIVE: Mutex<Option<[Option<Pad>; 4]>> = Mutex::new(None);
static LOGGED: AtomicU8 = AtomicU8::new(0);
/// The PC's own controller (or keyboard) plays player 1, so phones cannot.
static PC_FIRST: AtomicBool = AtomicBool::new(false);

pub fn set_pc_first(value: bool) {
    PC_FIRST.store(value, Ordering::Relaxed);
}

/// Players a phone cannot take in the running game.
pub fn locked() -> Vec<u8> {
    let active = ACTIVE.lock().is_ok_and(|active| active.is_some());
    if active && PC_FIRST.load(Ordering::Relaxed) {
        vec![1]
    } else {
        Vec::new()
    }
}

/// Guests' pads for one game; they are unplugged when this drops.
pub struct PartyPads {
    pub name: String,
}

impl PartyPads {
    /// Creates the pads for players 2 to 4, and for player 1 too unless the
    /// PC's own controller plays it.
    pub fn create() -> Result<Self, String> {
        let first = if PC_FIRST.load(Ordering::Relaxed) { 2 } else { 1 };
        let mut pads: [Option<Pad>; 4] = [None, None, None, None];
        for player in first..=4u8 {
            match Pad::create(player) {
                Ok(pad) => pads[usize::from(player - 1)] = Some(pad),
                Err(error) => {
                    return Err(if error.kind() == std::io::ErrorKind::PermissionDenied
                        || error.kind() == std::io::ErrorKind::NotFound
                    {
                        "O Linux não deixou o OpenRetro criar os controles do Party (/dev/uinput). Instale as regras de controle da Steam (pacote steam-devices) ou adicione uma regra udev que dê acesso ao uinput e entre de novo na sessão.".to_string()
                    } else {
                        format!("Não foi possível preparar os controles do Party: {error}")
                    })
                }
            }
        }
        LOGGED.store(0, Ordering::Relaxed);
        *ACTIVE.lock().map_err(|e| e.to_string())? = Some(pads);
        Ok(Self { name: "uinput".into() })
    }
}

impl Drop for PartyPads {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
        }
    }
}

/// A remote pad for player 1 to 4; `None` lets go of everything (the device
/// stays until the game ends, so the emulator keeps its player order).
pub fn set(player: u8, state: Option<PadState>) {
    if !(1..=4).contains(&player) {
        return;
    }
    let Ok(mut active) = ACTIVE.lock() else { return };
    let Some(pad) = active.as_mut().and_then(|pads| pads[usize::from(player - 1)].as_mut()) else {
        return;
    };
    let bit = 1u8 << (player - 1);
    if state.is_some() && LOGGED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        log::info!("Party pad: player {player} is connected");
    }
    pad.write(state.unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retropad_buttons_become_xpad_events() {
        let pressed = PadState { buttons: 1 | 1 << 8 | 1 << 13 | 1 << 4, axes: [0, 1000, 0, 0] };
        let events = changes(PadState::default(), pressed);
        assert!(events.contains(&(EV_KEY, BTN_A, 1)));
        assert!(events.contains(&(EV_KEY, BTN_B, 1)));
        assert!(events.contains(&(EV_ABS, ABS_RZ, 255)));
        assert!(events.contains(&(EV_ABS, ABS_HAT0Y, -1)));
        assert!(events.contains(&(EV_ABS, ABS_Y, 1000)));
        assert!(changes(pressed, pressed).is_empty());
        let released = changes(pressed, PadState::default());
        assert!(released.contains(&(EV_KEY, BTN_A, 0)));
        assert!(released.contains(&(EV_ABS, ABS_HAT0Y, 0)));
    }

    #[test]
    fn events_are_laid_out_as_the_kernel_reads_them() {
        let bytes = event(EV_KEY, BTN_A, 1);
        assert_eq!(&bytes[16..18], &EV_KEY.to_ne_bytes());
        assert_eq!(&bytes[18..20], &BTN_A.to_ne_bytes());
        assert_eq!(&bytes[20..24], &1i32.to_ne_bytes());
        assert_eq!(std::mem::size_of::<Setup>(), 92);
        assert_eq!(std::mem::size_of::<AbsSetup>(), 28);
    }
}
