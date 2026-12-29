//! A small dynamically loaded libmpv client. The native SDK is not required at
//! build time. ABI definitions follow mpv/include/mpv/client.h (client API 2).
use crate::InfraError;
use libloading::Library;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ffi::{c_char, c_int, c_void, CStr, CString},
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Mutex, PoisonError},
    thread::JoinHandle,
};

const MPV_FORMAT_NODE: c_int = 6;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;
const MPV_FORMAT_NODE_MAP: c_int = 8;
const MPV_FORMAT_STRING: c_int = 1;
const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;
const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_HOOK: c_int = 25;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// `index` is missing if a very short song is already over again.
    TrackChanged { index: Option<usize> },
    /// Every file produces an END_FILE, even before another playlist entry.
    /// With an error, `index` is the entry's place in the playlist.
    Ended {
        reason: String,
        error: Option<String>,
        index: Option<usize>,
    },
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

#[repr(C)]
struct MpvEventHook {
    name: *const c_char,
    id: u64,
}

/// The loudness of the songs, so that each one begins with its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongLoudness {
    /// The name of the filter that is added, with the @ in front.
    pub label: String,
    /// By the path a song is loaded with: the filter with its loudness.
    pub filters: HashMap<String, String>,
    /// What `replaygain` is set to for all other songs.
    pub others: String,
}

#[repr(C)]
union MpvNodeValue {
    string: *mut c_char,
    flag: c_int,
    int64: i64,
    double: f64,
    list: *mut MpvNodeList,
    byte_array: *mut c_void,
}

#[repr(C)]
struct MpvNode {
    value: MpvNodeValue,
    format: c_int,
}

#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

type Create = unsafe extern "C" fn() -> *mut c_void;
type Initialize = unsafe extern "C" fn(*mut c_void) -> c_int;
type Destroy = unsafe extern "C" fn(*mut c_void);
type SetString = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type GetString = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char;
type GetProperty = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type Command = unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int;
type WaitEvent = unsafe extern "C" fn(*mut c_void, f64) -> *const MpvEvent;
type ErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type Free = unsafe extern "C" fn(*mut c_void);
type FreeNode = unsafe extern "C" fn(*mut MpvNode);
type CreateClient = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type HookAdd = unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
type HookContinue = unsafe extern "C" fn(*mut c_void, u64) -> c_int;
type ApiVersion = unsafe extern "C" fn() -> std::ffi::c_ulong;

struct Api {
    create: Create,
    initialize: Initialize,
    destroy: Destroy,
    set_option_string: SetString,
    set_property_string: SetString,
    get_property_string: GetString,
    get_property: GetProperty,
    command: Command,
    wait_event: WaitEvent,
    error_string: ErrorString,
    free: Free,
    free_node_contents: FreeNode,
    client_api_version: ApiVersion,
    create_client: CreateClient,
    destroy_client: Destroy,
    hook_add: HookAdd,
    hook_continue: HookContinue,
    // Function pointers remain valid until the handle has been destroyed.
    #[cfg(windows)]
    _library: Library,
}

impl Api {
    unsafe fn load(path: &Path) -> Result<Self, InfraError> {
        // SAFETY: Loading native code is limited to the bundled library, an
        // explicit caller-selected path, or a system library search name.
        let library = unsafe { Library::new(path) }
            .map_err(|error| InfraError::new("engine_load", error.to_string()))?;
        // On macOS and Linux it is never closed. libmpv has threads that nobody
        // waits for, such as those of its scripts: they run its code for a moment
        // longer than mpv_terminate_destroy, and crash if that code is gone.
        #[cfg(unix)]
        let library = std::mem::ManuallyDrop::new(library);
        macro_rules! symbol {
            ($name:literal, $signature:ty) => {
                *unsafe { library.get::<$signature>(concat!($name, "\0").as_bytes()) }
                    .map_err(|error| InfraError::new("engine_api", error.to_string()))?
            };
        }
        Ok(Self {
            create: symbol!("mpv_create", Create),
            initialize: symbol!("mpv_initialize", Initialize),
            destroy: symbol!("mpv_terminate_destroy", Destroy),
            set_option_string: symbol!("mpv_set_option_string", SetString),
            set_property_string: symbol!("mpv_set_property_string", SetString),
            get_property_string: symbol!("mpv_get_property_string", GetString),
            get_property: symbol!("mpv_get_property", GetProperty),
            command: symbol!("mpv_command", Command),
            wait_event: symbol!("mpv_wait_event", WaitEvent),
            error_string: symbol!("mpv_error_string", ErrorString),
            free: symbol!("mpv_free", Free),
            free_node_contents: symbol!("mpv_free_node_contents", FreeNode),
            client_api_version: symbol!("mpv_client_api_version", ApiVersion),
            create_client: symbol!("mpv_create_client", CreateClient),
            destroy_client: symbol!("mpv_destroy", Destroy),
            hook_add: symbol!("mpv_hook_add", HookAdd),
            hook_continue: symbol!("mpv_hook_continue", HookContinue),
            #[cfg(windows)]
            _library: library,
        })
    }

    fn error(&self, code: c_int) -> InfraError {
        // SAFETY: mpv_error_string returns static, zero-terminated storage.
        let message = unsafe { CStr::from_ptr((self.error_string)(code)) }.to_string_lossy();
        InfraError::new("engine_command", format!("{message} ({code})"))
    }
}

pub struct MpvEngine {
    handle: *mut c_void,
    api: Api,
    /// Where the last broken entry was. The next one is mostly right behind it.
    last_failed: usize,
    loudness: Arc<Mutex<SongLoudness>>,
    loudness_thread: Option<JoinHandle<()>>,
}

// SAFETY: libmpv client API permits calls from arbitrary threads. The client
// handle has one owner and methods that consume events require &mut self.
// Application access is serialized by its playback coordinator/Mutex.
unsafe impl Send for MpvEngine {}

impl MpvEngine {
    /// Search paths may identify individual libraries or containing folders.
    /// The desktop shell passes its resource directory and development path.
    pub fn new(search_paths: &[PathBuf]) -> Result<Self, InfraError> {
        let candidates = library_candidates(
            search_paths,
            std::env::var_os("SONG_PLAYER_MPV_PATH").map(PathBuf::from),
            std::env::current_exe().ok(),
        );
        let mut diagnostics = Vec::new();
        for candidate in candidates {
            // SAFETY: The library is held for the full client handle lifetime.
            match unsafe { Api::load(&candidate) } {
                Ok(api) => return Self::initialize(api),
                Err(error) => {
                    diagnostics.push(format!("{}: {}", candidate.display(), error.detail))
                }
            }
        }
        Err(InfraError::new("engine_missing", diagnostics.join("\n")))
    }

    fn initialize(api: Api) -> Result<Self, InfraError> {
        // SAFETY: Function signatures match the libmpv client API header.
        let version = unsafe { (api.client_api_version)() };
        if version >> 16 != 2 {
            return Err(InfraError::new(
                "engine_api",
                format!(
                    "Expected libmpv client API 2, found {}.{}",
                    version >> 16,
                    version & 0xffff
                ),
            ));
        }
        // The window on Linux sets the number format of the user's language, and
        // with a decimal comma libmpv refuses to start.
        #[cfg(unix)]
        // SAFETY: The name is a constant, zero-terminated string.
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
        }
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(InfraError::new(
                "engine_initialize",
                "mpv_create returned null",
            ));
        }
        let mut engine = Self {
            handle,
            api,
            last_failed: 0,
            loudness: Arc::default(),
            loudness_thread: None,
        };
        for (option, value) in [
            ("config", "no"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("vid", "no"),
            ("vo", "null"),
            // Lyrics or subtitles in a song or beside it are never shown. A
            // libmpv built without libass even crashes when it reads them.
            ("sid", "no"),
            ("sub-auto", "no"),
            ("idle", "yes"),
            ("keep-open", "no"),
            ("ytdl", "no"),
            ("gapless-audio", "weak"),
        ] {
            let name = cstring(option)?;
            let value = cstring(value)?;
            let status = unsafe {
                (engine.api.set_option_string)(engine.handle, name.as_ptr(), value.as_ptr())
            };
            // Both belong to Lua scripts inside mpv. A libmpv built without Lua
            // does not know them, and then there is nothing to switch off.
            let script_not_built =
                status == MPV_ERROR_OPTION_NOT_FOUND && matches!(option, "osc" | "ytdl");
            if status < 0 && !script_not_built {
                return Err(engine.api.error(status));
            }
        }
        let status = unsafe { (engine.api.initialize)(engine.handle) };
        if status < 0 {
            return Err(engine.api.error(status));
        }
        engine.loudness_thread = engine.spawn_loudness_thread();
        Ok(engine)
    }

    /// mpv goes on to the next song by itself and prepares its sound at once. It
    /// asks this thread before, so that no song begins with the loudness of the
    /// one before. Without the thread the app sets the loudness a moment later.
    fn spawn_loudness_thread(&self) -> Option<JoinHandle<()>> {
        // SAFETY: The handle is initialized; the name is zero-terminated.
        let client = unsafe { (self.api.create_client)(self.handle, c"song-loudness".as_ptr()) };
        if client.is_null() {
            return None;
        }
        let listener = LoudnessListener {
            client,
            loudness: self.loudness.clone(),
            set_property_string: self.api.set_property_string,
            get_property_string: self.api.get_property_string,
            command: self.api.command,
            wait_event: self.api.wait_event,
            free: self.api.free,
            destroy_client: self.api.destroy_client,
            hook_continue: self.api.hook_continue,
        };
        // SAFETY: Same as above; the client belongs to the listener from now on,
        // which gives it back when it is dropped.
        if unsafe { (self.api.hook_add)(client, 0, c"on_load".as_ptr(), 0) } < 0 {
            return None;
        }
        std::thread::Builder::new()
            .name("song-loudness".into())
            .spawn(move || listener.run())
            .ok()
    }

    /// Applies to every song that is loaded from now on, not to the present one.
    pub fn set_song_loudness(&mut self, loudness: SongLoudness) {
        *self.loudness.lock().unwrap_or_else(PoisonError::into_inner) = loudness;
    }

    pub fn command(&mut self, args: &[&str]) -> Result<(), InfraError> {
        if args.is_empty() {
            return Err(InfraError::new("engine_command", "Empty command"));
        }
        let args: Vec<CString> = args
            .iter()
            .map(|arg| cstring(arg))
            .collect::<Result<_, _>>()?;
        let mut pointers: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        // SAFETY: Every argument lives until the synchronous call returns; the
        // argument array has the null terminator required by mpv_command.
        let status = unsafe { (self.api.command)(self.handle, pointers.as_ptr()) };
        if status < 0 {
            Err(self.api.error(status))
        } else {
            Ok(())
        }
    }

    pub fn set_property(&mut self, name: &str, value: &str) -> Result<(), InfraError> {
        let name = cstring(name)?;
        let value = cstring(value)?;
        // SAFETY: Both C strings live across the call and handle is valid.
        let status =
            unsafe { (self.api.set_property_string)(self.handle, name.as_ptr(), value.as_ptr()) };
        if status < 0 {
            Err(self.api.error(status))
        } else {
            Ok(())
        }
    }

    pub fn get_property(&mut self, name: &str) -> Option<String> {
        self.property_string(name)
    }

    fn property_string(&self, name: &str) -> Option<String> {
        let name = cstring(name).ok()?;
        // SAFETY: libmpv allocates the returned C string; mpv_free is used on
        // that same pointer after copying, and unavailable properties are null.
        let value = unsafe { (self.api.get_property_string)(self.handle, name.as_ptr()) };
        if value.is_null() {
            return None;
        }
        let owned = unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.api.free)(value.cast()) };
        Some(owned)
    }

    pub fn version(&self) -> String {
        self.property_string("mpv-version")
            .unwrap_or_else(|| "libmpv".into())
    }

    /// Nonblocking; irrelevant events are consumed so the queue cannot fill.
    pub fn poll_event(&mut self) -> Option<EngineEvent> {
        for _ in 0..128 {
            // SAFETY: An event is valid until the next mpv_wait_event call. Any
            // strings/data used below are copied before this loop advances.
            let event = unsafe { (self.api.wait_event)(self.handle, 0.0).as_ref() }?;
            match event.event_id {
                MPV_EVENT_NONE => return None,
                MPV_EVENT_FILE_LOADED => {
                    // A sound shorter than the time between two looks is over by
                    // now, and mpv is nowhere in the playlist any more.
                    let index = self
                        .property_string("playlist-pos")
                        .and_then(|value| value.parse::<usize>().ok());
                    return Some(EngineEvent::TrackChanged { index });
                }
                MPV_EVENT_END_FILE if !event.data.is_null() => {
                    let end = unsafe { &*event.data.cast::<MpvEventEndFile>() };
                    let reason = match end.reason {
                        0 => "eof",
                        2 => "stop",
                        3 => "quit",
                        4 => "error",
                        5 => "redirect",
                        _ => "unknown",
                    };
                    let error = if end.error < 0 {
                        Some(self.api.error(end.error).detail)
                    } else {
                        None
                    };
                    let entry = end.playlist_entry_id;
                    let index = (reason == "error")
                        .then(|| self.playlist_index(entry))
                        .flatten();
                    return Some(EngineEvent::Ended {
                        reason: reason.into(),
                        error,
                        index,
                    });
                }
                _ => {}
            }
        }
        None
    }

    fn playlist_index(&mut self, entry: i64) -> Option<usize> {
        let count = self.property_string("playlist-count")?.parse().ok()?;
        let start = self.last_failed.min(count);
        let entry = entry.to_string();
        let index = (start..count).chain(0..start).find(|index| {
            self.property_string(&format!("playlist/{index}/id"))
                .is_some_and(|id| id == entry)
        })?;
        self.last_failed = index;
        Some(index)
    }

    pub fn list_devices(&mut self) -> Vec<AudioDevice> {
        let name = c"audio-device-list";
        let mut node = MpvNode {
            value: MpvNodeValue { int64: 0 },
            format: 0,
        };
        // SAFETY: node is an out parameter initialized by libmpv and released
        // with mpv_free_node_contents after extracting owned device strings.
        let status = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_NODE,
                (&mut node as *mut MpvNode).cast(),
            )
        };
        if status < 0 {
            return Vec::new();
        }
        let mut devices = Vec::new();
        if node.format == MPV_FORMAT_NODE_ARRAY {
            if let Some(list) = unsafe { node.value.list.as_ref() } {
                if list.num > 0 && !list.values.is_null() {
                    for item in
                        unsafe { std::slice::from_raw_parts(list.values, list.num as usize) }
                    {
                        let id = unsafe { node_map_string(item, "name") };
                        let description = unsafe { node_map_string(item, "description") };
                        if let Some(id) = id {
                            devices.push(AudioDevice {
                                name: description.unwrap_or_else(|| id.clone()),
                                id,
                            });
                        }
                    }
                }
            }
        }
        unsafe { (self.api.free_node_contents)(&mut node) };
        devices
    }
}

/// Every place libmpv is looked for, in this order: the given search paths, an
/// explicit file or folder, beside the program, and what the system finds.
fn library_candidates(
    search_paths: &[PathBuf],
    explicit: Option<PathBuf>,
    executable: Option<PathBuf>,
) -> Vec<PathBuf> {
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["libmpv-2.dll", "mpv-2.dll", "mpv.dll"]
    } else if cfg!(target_os = "macos") {
        &["libmpv.2.dylib", "libmpv.dylib"]
    } else {
        &["libmpv.so.2", "libmpv.so"]
    };
    let mut candidates = Vec::new();
    for search_path in search_paths {
        if search_path.is_dir() {
            for name in names {
                candidates.push(search_path.join(name));
                candidates.push(search_path.join("mpv").join(name));
                candidates.push(search_path.join("resources").join("mpv").join(name));
            }
        } else {
            candidates.push(search_path.clone());
        }
    }
    if let Some(explicit) = explicit {
        if explicit.is_dir() {
            for name in names {
                candidates.push(explicit.join(name));
            }
        } else {
            candidates.push(explicit);
        }
    }
    if let Some(parent) = executable.as_deref().and_then(Path::parent) {
        // The program of a Mac app is in Contents/MacOS, its libraries are signed
        // together with it in Contents/Frameworks.
        #[cfg(target_os = "macos")]
        if let Some(contents) = parent.parent() {
            for name in names {
                candidates.push(contents.join("Frameworks").join(name));
            }
        }
        for name in names {
            candidates.push(parent.join(name));
            candidates.push(parent.join("resources/mpv").join(name));
        }
    }
    // Convenience for development; production resources are passed above.
    // Debug builds only, so a release does not carry the source folder's path.
    #[cfg(debug_assertions)]
    {
        let folder = if cfg!(target_os = "macos") {
            "../../src-tauri/macos/runtime"
        } else {
            "../../src-tauri/resources/mpv"
        };
        let development = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
        for name in names {
            candidates.push(development.join(name));
        }
    }
    candidates.extend(names.iter().map(PathBuf::from));
    candidates
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        // SAFETY: This is the sole owner of the handle; api/library are alive.
        unsafe { (self.api.destroy)(self.handle) };
        self.handle = ptr::null_mut();
        // The thread has given its client back by now. On Windows the library is
        // unloaded next, so its code must not run any more.
        if let Some(thread) = self.loudness_thread.take() {
            let _ = thread.join();
        }
    }
}

/// Its own client of the same player, because only one thread may wait for the
/// messages of a client.
struct LoudnessListener {
    client: *mut c_void,
    loudness: Arc<Mutex<SongLoudness>>,
    set_property_string: SetString,
    get_property_string: GetString,
    command: Command,
    wait_event: WaitEvent,
    free: Free,
    destroy_client: Destroy,
    hook_continue: HookContinue,
}

// SAFETY: The client is used by the thread that owns the listener and by no other.
unsafe impl Send for LoudnessListener {}

impl LoudnessListener {
    fn run(self) {
        loop {
            // SAFETY: The event is valid until the next call, and its data is copied
            // before. A negative time waits until there is something.
            let event = unsafe { &*(self.wait_event)(self.client, -1.0) };
            match event.event_id {
                MPV_EVENT_SHUTDOWN => return,
                MPV_EVENT_HOOK if !event.data.is_null() => {
                    let id = unsafe { &*event.data.cast::<MpvEventHook>() }.id;
                    // If it fails, the app sets the loudness when it sees the song.
                    let _ = self.prepare_song();
                    // SAFETY: Answered once. mpv does not load the song before.
                    unsafe { (self.hook_continue)(self.client, id) };
                }
                _ => {}
            }
        }
    }

    fn prepare_song(&self) -> Option<()> {
        let path = self.get("path")?;
        let (label, filter, replaygain) = {
            let loudness = self.loudness.lock().unwrap_or_else(PoisonError::into_inner);
            if loudness.label.is_empty() {
                return None;
            }
            let filter = loudness.filters.get(&path).cloned();
            let replaygain = if filter.is_some() {
                "no"
            } else {
                &loudness.others
            };
            (loudness.label.clone(), filter, cstring(replaygain).ok()?)
        };
        // SAFETY: Both strings live across the call.
        unsafe {
            (self.set_property_string)(self.client, c"replaygain".as_ptr(), replaygain.as_ptr())
        };
        match filter {
            Some(filter) => self.filters("add", &filter),
            None if self.get("af")?.contains(&label) => self.filters("remove", &label),
            None => Some(()),
        }
    }

    fn filters(&self, action: &str, value: &str) -> Option<()> {
        let (action, value) = (cstring(action).ok()?, cstring(value).ok()?);
        let args = [c"af".as_ptr(), action.as_ptr(), value.as_ptr(), ptr::null()];
        // SAFETY: The arguments live across the call and end with a null pointer.
        (unsafe { (self.command)(self.client, args.as_ptr()) } >= 0).then_some(())
    }

    fn get(&self, name: &str) -> Option<String> {
        let name = cstring(name).ok()?;
        // SAFETY: The string is copied and then given back to libmpv.
        unsafe {
            let value = (self.get_property_string)(self.client, name.as_ptr());
            if value.is_null() {
                return None;
            }
            let owned = CStr::from_ptr(value).to_string_lossy().into_owned();
            (self.free)(value.cast());
            Some(owned)
        }
    }
}

impl Drop for LoudnessListener {
    fn drop(&mut self) {
        // SAFETY: The listener owns its client and nothing uses it afterwards.
        unsafe { (self.destroy_client)(self.client) };
    }
}

fn cstring(value: &str) -> Result<CString, InfraError> {
    CString::new(value).map_err(|_| InfraError::new("invalid_argument", "Embedded NUL character"))
}

unsafe fn node_map_string(node: &MpvNode, key: &str) -> Option<String> {
    if node.format != MPV_FORMAT_NODE_MAP {
        return None;
    }
    let list = unsafe { node.value.list.as_ref() }?;
    if list.num <= 0 || list.values.is_null() || list.keys.is_null() {
        return None;
    }
    for index in 0..list.num as usize {
        let name = unsafe { *list.keys.add(index) };
        if name.is_null() {
            continue;
        }
        if unsafe { CStr::from_ptr(name) }.to_bytes() == key.as_bytes() {
            let value = unsafe { &*list.values.add(index) };
            if value.format == MPV_FORMAT_STRING {
                let value = unsafe { value.value.string };
                if !value.is_null() {
                    return Some(
                        unsafe { CStr::from_ptr(value) }
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds;
    use std::time::{Duration, Instant};

    #[test]
    fn libmpv_is_looked_for_in_the_app_before_the_system() {
        let folder = tempfile::tempdir().unwrap();
        let resources = folder.path().join("resources");
        let explicit = folder.path().join("explicit");
        let program = folder.path().join("program");
        for directory in [&resources, &explicit, &program] {
            std::fs::create_dir(directory).unwrap();
        }
        let name = if cfg!(target_os = "windows") {
            "libmpv-2.dll"
        } else if cfg!(target_os = "macos") {
            "libmpv.2.dylib"
        } else {
            "libmpv.so.2"
        };
        let candidates = library_candidates(
            std::slice::from_ref(&resources),
            Some(explicit.clone()),
            Some(program.join("song-player")),
        );
        let expected = [
            resources.join(name),
            explicit.join(name),
            #[cfg(target_os = "macos")]
            folder.path().join("Frameworks").join(name),
            program.join(name),
            program.join("resources/mpv").join(name),
            PathBuf::from(name),
        ];
        let places: Vec<usize> = expected
            .iter()
            .map(|path| {
                candidates
                    .iter()
                    .position(|candidate| candidate == path)
                    .unwrap_or_else(|| panic!("{} is missing", path.display()))
            })
            .collect();
        assert!(places.is_sorted(), "{candidates:#?}");
    }

    /// One second of silence with the sample rate of a CD.
    fn write_silence(path: &Path) {
        let pcm_length = 44_100_u32 * 2;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + pcm_length).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(44_100_u32.to_le_bytes());
        wav.extend(88_200_u32.to_le_bytes());
        wav.extend(2_u16.to_le_bytes());
        wav.extend(16_u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(pcm_length.to_le_bytes());
        wav.resize(44 + pcm_length as usize, 0);
        std::fs::write(path, wav).unwrap();
    }

    /// For tests that must not share a program with others: starts this one again
    /// with nothing but the given test and returns false, or returns true if this
    /// is that second program.
    #[cfg(unix)]
    fn has_a_program_to_itself(test: &str) -> bool {
        const SECOND: &str = "SONG_PLAYER_SECOND_TEST_PROGRAM";
        if std::env::var_os(SECOND).is_some() {
            return true;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--include-ignored", "--nocapture"])
            .arg(format!("mpv::tests::{test}"))
            .env(SECOND, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        // A name that fits no test is a success as well, with nothing tested.
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{}\n{said}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        false
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires the native libmpv runtime and the German number format"]
    fn libmpv_starts_in_a_language_with_a_decimal_comma() {
        // The number format is that of the whole program, so libmpv would not
        // start in another test either.
        if !has_a_program_to_itself("libmpv_starts_in_a_language_with_a_decimal_comma") {
            return;
        }
        // SAFETY: Both names are constant, zero-terminated strings.
        let german = unsafe { libc::setlocale(libc::LC_NUMERIC, c"de_DE.UTF-8".as_ptr()) };
        assert!(!german.is_null(), "This system has no German number format");
        MpvEngine::new(&[]).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires the native libmpv runtime"]
    fn libmpv_stays_loaded_after_the_engine_has_ended() {
        // The engine of another test would keep it loaded too.
        if !has_a_program_to_itself("libmpv_stays_loaded_after_the_engine_has_ended") {
            return;
        }
        let engine = MpvEngine::new(&[]).unwrap();
        let code = engine.api.create as *const c_void;
        drop(engine);
        let mut place = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
        // SAFETY: Only looks up which loaded library an address belongs to.
        let found = unsafe { libc::dladdr(code, place.as_mut_ptr()) };
        assert_ne!(found, 0, "A thread of libmpv would crash now");
    }

    #[test]
    #[ignore = "requires the native libmpv runtime; uses null output, not speakers"]
    fn lyrics_beside_a_song_are_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Song.wav");
        write_silence(&path);
        std::fs::write(
            directory.path().join("Song.lrc"),
            "[00:00.10]A line\n[00:00.50]Another line\n",
        )
        .unwrap();
        let mut engine = MpvEngine::new(&[]).unwrap();
        engine.set_property("ao", "null").unwrap();
        engine
            .command(&["loadfile", &path.to_string_lossy(), "replace"])
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut tracks = None;
        let mut end = None;
        while end.is_none() && Instant::now() < deadline {
            match engine.poll_event() {
                Some(EngineEvent::TrackChanged { .. }) => {
                    tracks = engine.get_property("track-list/count");
                }
                Some(EngineEvent::Ended { reason, .. }) => end = Some(reason),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        assert_eq!(tracks.as_deref(), Some("1"), "Only the sound is a track");
        assert_eq!(end.as_deref(), Some("eof"));
    }

    #[test]
    #[ignore = "requires the native libmpv runtime; writes files, not to speakers"]
    fn native_engine_plays_every_kind_of_song_the_app_offers() {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("heard.wav");
        for song in test_sounds::all() {
            let mut engine = MpvEngine::new(&[]).unwrap();
            for (name, value) in [
                ("ao", "pcm"),
                ("ao-pcm-file", output.to_str().unwrap()),
                ("audio-samplerate", "44100"),
                ("audio-channels", "mono"),
                ("audio-format", "s16"),
            ] {
                engine.set_property(name, value).unwrap();
            }
            let path = song.to_str().unwrap();
            engine.command(&["loadfile", path, "replace"]).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                assert!(Instant::now() < deadline, "{path} did not end");
                match engine.poll_event() {
                    Some(EngineEvent::Ended { error, .. }) => {
                        assert_eq!(error, None, "{path}");
                        break;
                    }
                    Some(_) => {}
                    None => std::thread::sleep(Duration::from_millis(5)),
                }
            }
            drop(engine);
            let heard = std::fs::read(&output).unwrap();
            let start = heard.windows(4).position(|name| name == b"data").unwrap() + 8;
            if test_sounds::is_silent(&song) {
                assert!(heard.len() > start + 80_000, "{path} is too short");
            } else {
                test_sounds::assert_note(&heard[start..], &song);
            }
        }
    }

    #[test]
    #[ignore = "requires the native libmpv runtime; uses null output, not speakers"]
    fn native_engine_loads_unicode_audio_seeks_and_reports_playlist_transitions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Über 🎵.wav");
        let pcm_length = 8_000_u32 * 2 * 2;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + pcm_length).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(8_000_u32.to_le_bytes());
        wav.extend(16_000_u32.to_le_bytes());
        wav.extend(2_u16.to_le_bytes());
        wav.extend(16_u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(pcm_length.to_le_bytes());
        wav.resize(44 + pcm_length as usize, 0);
        std::fs::write(&path, wav).unwrap();
        let path = path.to_string_lossy().into_owned();
        let mut engine = MpvEngine::new(&[]).unwrap();
        eprintln!("Native engine: {}", engine.version());
        let devices = engine.list_devices();
        assert!(devices.iter().any(|device| device.id == "auto"));
        engine.set_property("ao", "null").unwrap();
        engine.set_property("pause", "yes").unwrap();
        engine.command(&["loadfile", &path, "replace"]).unwrap();
        engine.command(&["loadfile", &path, "append"]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut loaded = false;
        while Instant::now() < deadline {
            if let Some(EngineEvent::TrackChanged { index: Some(0) }) = engine.poll_event() {
                loaded = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(loaded, "First playlist entry did not load");
        assert!(
            engine
                .get_property("duration")
                .unwrap()
                .parse::<f64>()
                .unwrap()
                > 1.9
        );
        engine.command(&["seek", "0.75", "absolute+exact"]).unwrap();
        engine.set_property("pause", "no").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut second = false;
        while Instant::now() < deadline {
            if let Some(event) = engine.poll_event() {
                match event {
                    EngineEvent::TrackChanged { index: Some(1) } => {
                        second = true;
                        break;
                    }
                    EngineEvent::Ended {
                        error: Some(error), ..
                    } => panic!("Native playback failed: {error}"),
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(second, "Second playlist entry did not start automatically");
        engine.command(&["stop"]).unwrap();
        assert!(engine.get_property("does-not-exist").is_none());
        assert!(engine.command(&["loadfile", "invalid\0name"]).is_err());
        let missing = directory
            .path()
            .join("missing.wav")
            .to_string_lossy()
            .into_owned();
        // A song that plays, then two that are gone.
        engine.command(&["loadfile", &path, "replace"]).unwrap();
        engine.command(&["loadfile", &missing, "append"]).unwrap();
        engine.command(&["loadfile", &missing, "append"]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut failed = vec![];
        while failed.len() < 2 && Instant::now() < deadline {
            if let Some(EngineEvent::Ended {
                reason,
                error: Some(_),
                index,
            }) = engine.poll_event()
            {
                assert_eq!(reason, "error");
                failed.push(index);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(failed, [Some(1), Some(2)], "Which files are missing");
        engine.command(&["loadfile", &path, "replace"]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut recovered = false;
        while Instant::now() < deadline {
            if let Some(EngineEvent::TrackChanged { index: Some(0) }) = engine.poll_event() {
                recovered = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(recovered, "Engine should recover after an invalid file");
        engine.command(&["stop"]).unwrap();
    }
}
