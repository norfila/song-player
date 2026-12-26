//! The shortcut that opens the quick search from any program. On Windows it is
//! registered on one dedicated message thread, on a Mac by Tauri's plugin.
//! Reconfiguration reserves the new binding before releasing the previous one.
#[cfg(not(target_os = "linux"))]
use player_application::AppError;
use player_application::AppResult;
use std::sync::{atomic::AtomicBool, Arc};
#[cfg(windows)]
use std::sync::{atomic::Ordering, mpsc};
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
}
#[cfg(windows)]
struct Request {
    enabled: bool,
    binding: String,
    result: mpsc::SyncSender<AppResult<()>>,
}

#[cfg(windows)]
impl GlobalSearch {
    pub fn spawn(app: AppHandle, running: Arc<AtomicBool>) -> Self {
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || run(app, running, receive));
        Self { send }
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
        receive
            .recv_timeout(std::time::Duration::from_secs(3))
            .map_err(|e| AppError::new("global_shortcut_error", e))?
    }
}

#[cfg(windows)]
fn parse_binding(binding: &str) -> AppResult<(u32, u32)> {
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
            key.as_bytes()[3] as u32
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
        || (modifiers == 2 && vk == b'F' as u32)
        || (modifiers == 1 && (vk == 0x73 || vk == 0x20))
    {
        return Err(AppError::new(
            "invalid_input",
            "Choose a dedicated global shortcut, for example Ctrl+Alt+Space",
        ));
    }
    Ok((modifiers | 0x4000, vk)) // MOD_NOREPEAT
}

#[cfg(windows)]
fn run(app: AppHandle, running: Arc<AtomicBool>, receive: mpsc::Receiver<Request>) {
    use std::{ffi::c_void, ptr};
    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Message {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: Point,
        private: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn PeekMessageW(
            message: *mut Message,
            hwnd: *mut c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
    }
    let mut active: Option<(i32, (u32, u32))> = None;
    let mut next_id = 0x4150;
    while running.load(Ordering::Relaxed) {
        if let Ok(request) = receive.recv_timeout(std::time::Duration::from_millis(40)) {
            let result = if !request.enabled {
                if let Some((id, _)) = active.take() {
                    unsafe {
                        UnregisterHotKey(ptr::null_mut(), id);
                    }
                }
                Ok(())
            } else {
                parse_binding(&request.binding).and_then(|keys| {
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
        let mut message = Message::default();
        // SAFETY: Correct MSG layout, writable buffer on owning thread; only
        // WM_HOTKEY messages for this thread are removed from its message queue.
        while unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0x0312, 0x0312, 1) } != 0 {
            if active.is_some_and(|(id, _)| message.wparam == id as usize) {
                open_quick_search(&app);
            }
        }
    }
    if let Some((id, _)) = active {
        unsafe {
            UnregisterHotKey(ptr::null_mut(), id);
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
        assert_eq!(parse_binding("Ctrl+Alt+Space").unwrap(), (0x4003, 0x20));
        assert_eq!(parse_binding("Ctrl+Shift+KeyK").unwrap(), (0x4006, 75));
        assert!(parse_binding("Ctrl+KeyF").is_err());
        assert!(parse_binding("Space").is_err());
        assert!(parse_binding("Ctrl+Ctrl+Space").is_err());
    }
}
