//! The shortcut that opens the quick search from any program. On Windows it is
//! registered on one dedicated message thread, on a Mac by Tauri's plugin.
//! Reconfiguration reserves the new binding before releasing the previous one.
#[cfg(not(target_os = "linux"))]
use player_application::AppError;
use player_application::AppResult;
#[cfg(windows)]
use std::sync::mpsc;
use std::sync::{atomic::AtomicBool, Arc};
use tauri::AppHandle;
#[cfg(not(target_os = "linux"))]
use tauri::Emitter;

#[cfg(not(target_os = "linux"))]
fn open_quick_search(app: &AppHandle) {
    crate::host::show_window(app);
    let _ = app.emit("player://quick-search", ());
}

/// Linux keeps the keys to the program in front, so there is nothing to set up
/// and the settings do not offer it.
#[cfg(target_os = "linux")]
pub(super) struct GlobalSearch;
#[cfg(target_os = "linux")]
impl GlobalSearch {
    pub fn spawn(_app: AppHandle, _running: Arc<AtomicBool>) -> Self {
        Self
    }
    pub fn configure(&self, _enabled: bool, _binding: String) -> AppResult<()> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub(super) struct GlobalSearch {
    app: AppHandle,
    active: std::sync::Mutex<Option<Shortcut>>,
}
#[cfg(target_os = "macos")]
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
impl GlobalSearch {
    pub fn spawn(app: AppHandle, _running: Arc<AtomicBool>) -> Self {
        let active = std::sync::Mutex::new(None);
        Self { app, active }
    }
    pub fn configure(&self, enabled: bool, binding: String) -> AppResult<()> {
        let mut active = self
            .active
            .lock()
            .map_err(|e| AppError::new("global_shortcut_error", e))?;
        let wanted = enabled.then(|| parse_binding(&binding)).transpose()?;
        if *active == wanted {
            return Ok(());
        }
        let shortcuts = self.app.global_shortcut();
        if let Some(wanted) = wanted {
            shortcuts
                .on_shortcut(wanted, |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        open_quick_search(app);
                    }
                })
                .map_err(|e| {
                    AppError::new(
                        "global_shortcut_conflict",
                        format!("The shortcut is unavailable or already used ({e})"),
                    )
                })?;
        }
        if let Some(previous) = std::mem::replace(&mut *active, wanted) {
            let _ = shortcuts.unregister(previous);
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn parse_binding(binding: &str) -> AppResult<Shortcut> {
    let unsuitable = || {
        AppError::new(
            "invalid_input",
            "Choose a dedicated global shortcut, for example Cmd+Shift+Space",
        )
    };
    let (names, key) = binding.rsplit_once('+').ok_or_else(unsuitable)?;
    let mut modifiers = Modifiers::empty();
    for name in names.split('+') {
        let modifier = match name {
            // The main modifier has this name in the settings of every system.
            "Ctrl" => Modifiers::SUPER,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            _ => return Err(unsuitable()),
        };
        if modifiers.contains(modifier) {
            return Err(unsuitable());
        }
        modifiers |= modifier;
    }
    // Alt + L types an @ on a German Mac, and other programs still need that.
    let suitable = if modifiers.contains(Modifiers::SUPER) {
        modifiers != Modifiers::SUPER || key != "KeyF"
    } else {
        let types_nothing = ["F", "Arrow", "Space", "Enter", "Home", "End", "Page"];
        modifiers.contains(Modifiers::ALT) && types_nothing.iter().any(|k| key.starts_with(k))
    };
    match key.parse::<Code>() {
        Ok(key) if suitable => Ok(Shortcut::new(Some(modifiers), key)),
        _ => Err(unsuitable()),
    }
}

#[cfg(windows)]
pub(super) struct GlobalSearch {
    send: mpsc::Sender<Request>,
    thread: u32,
}
#[cfg(windows)]
struct Request {
    enabled: bool,
    binding: String,
    result: mpsc::SyncSender<AppResult<()>>,
}

#[cfg(windows)]
impl GlobalSearch {
    pub fn spawn(app: AppHandle, _running: Arc<AtomicBool>) -> Self {
        Self::start(move || open_quick_search(&app))
    }
    fn start(open: impl Fn() + Send + 'static) -> Self {
        let (send, receive) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        std::thread::spawn(move || run(open, ready, receive));
        // Without the thread there is no number, and `configure` reports that.
        let thread = started.recv().unwrap_or_default();
        Self { send, thread }
    }
    pub fn configure(&self, enabled: bool, binding: String) -> AppResult<()> {
        let (send, receive) = mpsc::sync_channel(1);
        self.send
            .send(Request {
                enabled,
                binding,
                result: send,
            })
            .map_err(|e| AppError::new("global_shortcut_error", e))?;
        // SAFETY: Only wakes the thread. It had its message queue before it told
        // its number.
        unsafe { native::PostThreadMessageW(self.thread, native::WM_APP, 0, 0) };
        receive
            .recv_timeout(std::time::Duration::from_secs(3))
            .map_err(|e| AppError::new("global_shortcut_error", e))?
    }
}

#[cfg(windows)]
impl Drop for GlobalSearch {
    fn drop(&mut self) {
        // SAFETY: Ends the loop of the thread; Windows then frees the shortcut.
        unsafe { native::PostThreadMessageW(self.thread, native::WM_QUIT, 0, 0) };
    }
}

/// `letter_at` tells which letter the present keyboard has at the place of a key.
/// The settings store the place, and Windows wants the letter: on a German
/// keyboard Y and Z have changed places.
#[cfg(windows)]
fn parse_binding(binding: &str, letter_at: impl Fn(u32) -> u32) -> AppResult<(u32, u32)> {
    let mut parts = binding.split('+').collect::<Vec<_>>();
    let key = parts.pop().unwrap_or_default();
    let mut modifiers = 0_u32;
    for part in parts {
        let bit = match part {
            "Alt" => 1,
            "Ctrl" => 2,
            "Shift" => 4,
            _ => 0,
        };
        if bit == 0 || modifiers & bit != 0 {
            return Err(AppError::new(
                "invalid_input",
                "Unsupported global shortcut modifier",
            ));
        }
        modifiers |= bit;
    }
    if modifiers & 3 == 0 {
        return Err(AppError::new(
            "invalid_input",
            "Global shortcuts require Ctrl or Alt",
        ));
    }
    let vk = match key {
        "Space" => 0x20,
        "Enter" => 0x0D,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        _ if key.len() == 4 && key.starts_with("Key") && key.as_bytes()[3].is_ascii_uppercase() => {
            let name = key.as_bytes()[3];
            match letter_at(place_of(name)) {
                0 => name.into(),
                letter => letter,
            }
        }
        _ if key.len() == 6 && key.starts_with("Digit") && key.as_bytes()[5].is_ascii_digit() => {
            key.as_bytes()[5] as u32
        }
        _ if key.starts_with('F') => key[1..]
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=24).contains(n))
            .map(|n| 0x70 + n - 1)
            .unwrap_or(0),
        _ => 0,
    };
    if vk == 0
        || (modifiers == 2 && (vk == b'F' as u32 || key == "KeyF"))
        || (modifiers == 1 && (vk == 0x73 || vk == 0x20))
    {
        return Err(AppError::new(
            "invalid_input",
            "Choose a dedicated global shortcut, for example Ctrl+Alt+Space",
        ));
    }
    Ok((modifiers | 0x4000, vk)) // MOD_NOREPEAT
}

/// The scan code of a letter's key, named after the American keyboard as in the
/// settings. The numbers go through the rows of keys from left to right.
#[cfg(windows)]
fn place_of(letter: u8) -> u32 {
    [(0x10, "QWERTYUIOP"), (0x1E, "ASDFGHJKL"), (0x2C, "ZXCVBNM")]
        .into_iter()
        .find_map(|(first, row)| Some(first + row.find(char::from(letter))? as u32))
        .unwrap_or_default()
}

#[cfg(windows)]
mod native {
    use std::ffi::c_void;
    pub const WM_QUIT: u32 = 0x0012;
    pub const WM_HOTKEY: u32 = 0x0312;
    pub const WM_APP: u32 = 0x8000;
    pub const MAPVK_VSC_TO_VK: u32 = 1;
    #[repr(C)]
    #[derive(Default)]
    pub struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Message {
        pub hwnd: *mut c_void,
        pub message: u32,
        pub wparam: usize,
        pub lparam: isize,
        pub time: u32,
        pub point: Point,
        pub private: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn RegisterHotKey(hwnd: *mut c_void, id: i32, modifiers: u32, key: u32) -> i32;
        pub fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        pub fn GetMessageW(message: *mut Message, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        pub fn PeekMessageW(
            message: *mut Message,
            hwnd: *mut c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
        pub fn PostThreadMessageW(thread: u32, message: u32, wparam: usize, lparam: isize) -> i32;
        pub fn GetKeyboardLayout(thread: u32) -> *mut c_void;
        pub fn MapVirtualKeyExW(code: u32, kind: u32, layout: *mut c_void) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentThreadId() -> u32;
    }
}

/// Sleeps until Windows has a message for it: the shortcut was pressed, or there is
/// a request to look at.
#[cfg(windows)]
fn run(open: impl Fn(), ready: mpsc::SyncSender<u32>, receive: mpsc::Receiver<Request>) {
    use native::*;
    use std::ptr;
    let mut message = Message::default();
    // SAFETY: Correct MSG layout and a writable buffer. Looking for a message gives
    // the thread its queue, so that nothing sent to it from now on is lost.
    let thread = unsafe {
        PeekMessageW(&mut message, ptr::null_mut(), WM_APP, WM_APP, 0);
        GetCurrentThreadId()
    };
    let _ = ready.send(thread);
    let letter_at = |place| {
        // SAFETY: Both only look something up in the present keyboard layout.
        unsafe { MapVirtualKeyExW(place, MAPVK_VSC_TO_VK, GetKeyboardLayout(0)) }
    };
    let mut active: Option<(i32, (u32, u32))> = None;
    let mut next_id = 0x4150;
    // SAFETY: As above. Zero means WM_QUIT, less than zero an error.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        if message.message == WM_HOTKEY
            && active.is_some_and(|(id, _)| message.wparam == id as usize)
        {
            open();
        }
        while let Ok(request) = receive.try_recv() {
            let result = if !request.enabled {
                if let Some((id, _)) = active.take() {
                    unsafe {
                        UnregisterHotKey(ptr::null_mut(), id);
                    }
                }
                Ok(())
            } else {
                parse_binding(&request.binding, letter_at).and_then(|keys| {
                    if active.is_some_and(|(_, old)| old == keys) {
                        return Ok(());
                    }
                    next_id = if next_id == 0x4150 { 0x4151 } else { 0x4150 };
                    // SAFETY: Thread-owned registration, no HWND, validated values.
                    if unsafe { RegisterHotKey(ptr::null_mut(), next_id, keys.0, keys.1) } == 0 {
                        return Err(AppError::new(
                            "global_shortcut_conflict",
                            format!(
                                "The shortcut is unavailable or already used ({})",
                                std::io::Error::last_os_error()
                            ),
                        ));
                    }
                    if let Some((id, _)) = active.replace((next_id, keys)) {
                        unsafe {
                            UnregisterHotKey(ptr::null_mut(), id);
                        }
                    }
                    Ok(())
                })
            };
            let _ = request.result.send(result);
        }
    }
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn bindings_leave_other_programs_their_keys() {
        let both = Modifiers::SUPER | Modifiers::SHIFT;
        assert_eq!(
            parse_binding("Ctrl+Shift+Space").unwrap(),
            Shortcut::new(Some(both), Code::Space)
        );
        assert_eq!(
            parse_binding("Alt+Space").unwrap(),
            Shortcut::new(Some(Modifiers::ALT), Code::Space)
        );
        assert!(parse_binding("Ctrl+Alt+KeyL").is_ok());
        for unsuitable in [
            "Ctrl+KeyF",
            "Space",
            "Shift+F5",
            "Alt+KeyL",
            "Alt+Shift+Digit7",
            "Alt+Comma",
            "Ctrl+Ctrl+Space",
            "Meta+Space",
            "Ctrl+Nothing",
            "",
        ] {
            assert!(parse_binding(unsuitable).is_err(), "{unsuitable}");
        }
    }
    #[cfg(windows)]
    #[test]
    fn bindings_require_dedicated_modifier_and_reject_plain_find() {
        let american = |place| {
            let letters = b'A'..=b'Z';
            letters
                .into_iter()
                .find(|letter| place_of(*letter) == place)
                .map_or(0, u32::from)
        };
        let parse = |binding| parse_binding(binding, american);
        assert_eq!(parse("Ctrl+Alt+Space").unwrap(), (0x4003, 0x20));
        assert_eq!(parse("Ctrl+Shift+KeyK").unwrap(), (0x4006, 75));
        assert_eq!(parse("Ctrl+Shift+Digit7").unwrap(), (0x4006, 0x37));
        assert!(parse("Ctrl+KeyF").is_err());
        assert!(parse("Space").is_err());
        assert!(parse("Ctrl+Ctrl+Space").is_err());
    }
    #[cfg(windows)]
    #[test]
    fn a_shortcut_listens_to_the_key_that_was_pressed_on_every_keyboard() {
        // On a German keyboard Y is where the American one has Z.
        let german = |place| match place {
            0x15 => u32::from(b'Z'),
            0x2C => u32::from(b'Y'),
            0x25 => u32::from(b'K'),
            _ => 0,
        };
        let key = |binding| parse_binding(binding, german).unwrap().1;
        assert_eq!(key("Ctrl+Alt+KeyY"), u32::from(b'Z'));
        assert_eq!(key("Ctrl+Alt+KeyZ"), u32::from(b'Y'));
        assert_eq!(key("Ctrl+Alt+KeyK"), u32::from(b'K'));
        // A keyboard that does not know the place keeps the name.
        assert_eq!(key("Ctrl+Alt+KeyM"), u32::from(b'M'));
    }
    #[cfg(windows)]
    #[test]
    fn requests_wake_the_sleeping_thread() {
        let (send, pressed) = mpsc::channel();
        let search = GlobalSearch::start(move || send.send(()).unwrap());
        for _ in 0..3 {
            search.configure(false, "Ctrl+Alt+Space".into()).unwrap();
            assert!(search.configure(true, "Space".into()).is_err());
        }
        // SAFETY: Only sends a number to the thread. No shortcut is set up, so this
        // message belongs to nobody.
        unsafe { native::PostThreadMessageW(search.thread, native::WM_HOTKEY, 0x4150, 0) };
        search.configure(false, String::new()).unwrap();
        assert!(pressed.try_recv().is_err());
        drop(search);
        // The thread is gone, and the sender it held with it.
        let end = pressed.recv_timeout(std::time::Duration::from_secs(3));
        assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
    }
}
