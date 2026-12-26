//! The controls the system itself offers for the running song: the System Media
//! Transport Controls of Windows, Now Playing on a Mac and MPRIS on Linux.
//! Playback remains in the coordinator; native callbacks enqueue commands
//! instead of touching libmpv or blocking COM.
use player_application::{AppSnapshot, PlayerCommand};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use tauri::Emitter;
#[cfg(windows)]
use tauri::Manager;

// The worker owns its WinRT apartment. This avoids relying on the WebView/UI
// thread's COM initialization or moving apartment-bound objects to a thread.
#[cfg(windows)]
#[link(name = "runtimeobject")]
extern "system" {
    fn RoInitialize(init_type: u32) -> i32;
    fn RoUninitialize();
}

#[cfg(windows)]
struct RuntimeApartment;
#[cfg(windows)]
impl RuntimeApartment {
    fn new() -> Result<Self, i32> {
        // SAFETY: This is called once on a new worker thread; 1 is
        // RO_INIT_MULTITHREADED. Every successful initialization is balanced.
        let status = unsafe { RoInitialize(1) };
        if status < 0 {
            Err(status)
        } else {
            Ok(Self)
        }
    }
}
#[cfg(windows)]
impl Drop for RuntimeApartment {
    fn drop(&mut self) {
        // SAFETY: Same thread and one successful RoInitialize above.
        unsafe { RoUninitialize() };
    }
}

/// macOS gets everything on its main thread. Only there it clears away what a
/// call leaves behind; in the worker it would pile up until the app ends.
#[cfg(target_os = "macos")]
type Controls = Arc<std::sync::Mutex<MediaControls>>;
#[cfg(not(target_os = "macos"))]
type Controls = MediaControls;

#[cfg(target_os = "macos")]
fn tell(
    app: &tauri::AppHandle,
    controls: &mut Controls,
    news: impl FnOnce(&mut MediaControls) -> Result<(), souvlaki::Error> + Send + 'static,
) -> Result<(), String> {
    let controls = controls.clone();
    app.run_on_main_thread(move || {
        if let Ok(mut controls) = controls.lock() {
            // Cannot fail on a Mac.
            let _ = news(&mut controls);
        }
    })
    .map_err(|error| error.to_string())
}

#[cfg(not(target_os = "macos"))]
fn tell(
    _app: &tauri::AppHandle,
    controls: &mut Controls,
    news: impl FnOnce(&mut MediaControls) -> Result<(), souvlaki::Error>,
) -> Result<(), String> {
    news(controls).map_err(|error| error.to_string())
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Metadata {
    title: String,
    artist: String,
    album: String,
    duration: Option<Duration>,
}

pub fn spawn(app: tauri::AppHandle, running: Arc<AtomicBool>) {
    // Obtain the HWND while setting up the application. Only its numeric
    // value crosses the thread boundary; no Send assertion for raw pointers.
    #[cfg(windows)]
    let hwnd = match app
        .get_webview_window("main")
        .and_then(|window| window.hwnd().ok())
    {
        Some(hwnd) if !hwnd.0.is_null() => Some(hwnd.0 as usize),
        _ => {
            eprintln!("System media controls: main window handle unavailable");
            return;
        }
    };
    // The other systems do not ask for a window.
    #[cfg(not(windows))]
    let hwnd = None;
    if let Err(error) = std::thread::Builder::new()
        .name("system-media-controls".into())
        .spawn(move || run(app, running, hwnd))
    {
        eprintln!("System media controls: cannot start worker: {error}");
    }
}

fn run(app: tauri::AppHandle, running: Arc<AtomicBool>, hwnd: Option<usize>) {
    #[cfg(windows)]
    let _apartment = match RuntimeApartment::new() {
        Ok(apartment) => apartment,
        Err(status) => {
            eprintln!("System media controls: WinRT initialization failed (0x{status:08X})");
            return;
        }
    };
    let controls = match MediaControls::new(PlatformConfig {
        dbus_name: "songplayer",
        display_name: "Song Player",
        hwnd: hwnd.map(|hwnd| hwnd as *mut c_void),
    }) {
        Ok(controls) => controls,
        Err(error) => {
            eprintln!("System media controls: unavailable: {error}");
            return;
        }
    };
    #[cfg(target_os = "macos")]
    let mut controls: Controls = Arc::new(controls.into());
    #[cfg(not(target_os = "macos"))]
    let mut controls: Controls = controls;
    // GNOME shows a card for every player it finds, even for one without a song.
    #[cfg(target_os = "linux")]
    while !crate::host::snapshot_for_media(&app).is_ok_and(|now| now.playback.track_id.is_some()) {
        if !running.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    // Bounded and nonblocking: holding a media key cannot stall a Windows
    // callback or build up an unbounded command backlog.
    let (send, receive) = mpsc::sync_channel(32);
    let callback_running = running.clone();
    if let Err(error) = tell(&app, &mut controls, move |controls| {
        controls.attach(move |event| {
            if callback_running.load(Ordering::Relaxed) {
                let _ = send.try_send(event);
            }
        })
    }) {
        eprintln!("System media controls: cannot attach controls: {error}");
        return;
    }
    let mut last_metadata = None;
    let mut last_playback: Option<(MediaPlayback, Instant)> = None;
    #[cfg(target_os = "linux")]
    let mut last_volume = None;
    let mut metadata_error_logged = false;
    let mut playback_error_logged = false;
    while running.load(Ordering::Relaxed) {
        let event = match receive.recv_timeout(Duration::from_millis(500)) {
            Ok(event) => Some(event),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if !running.load(Ordering::Relaxed) {
            break;
        }
        let Ok(mut snapshot) = crate::host::snapshot_for_media(&app) else {
            continue;
        };
        if let Some(event) = event {
            match event {
                MediaControlEvent::Raise => crate::host::show_window(&app),
                MediaControlEvent::Quit => app.exit(0),
                event => {
                    if let Some(command) = command_for_event(event, &snapshot) {
                        match crate::host::execute(&app, command) {
                            Ok(updated) => snapshot = updated,
                            Err(error) => {
                                let _ = app.emit("player://error", error);
                            }
                        }
                    }
                }
            }
        }
        let metadata = metadata_for(&snapshot);
        if last_metadata.as_ref() != Some(&metadata) {
            // Explicit empty strings clear old title/artist/album when the
            // queue is cleared; None would retain Windows' previous values.
            let shown = metadata.clone();
            let result = tell(&app, &mut controls, move |controls| {
                controls.set_metadata(MediaMetadata {
                    title: Some(&shown.title),
                    artist: Some(&shown.artist),
                    album: Some(&shown.album),
                    duration: shown.duration,
                    cover_url: None,
                })
            });
            match result {
                Ok(()) => {
                    last_metadata = Some(metadata);
                    metadata_error_logged = false;
                    // On a Mac this has replaced the position as well.
                    #[cfg(target_os = "macos")]
                    {
                        last_playback = None;
                    }
                }
                Err(error) if !metadata_error_logged => {
                    eprintln!("System media controls: metadata update failed: {error}");
                    metadata_error_logged = true;
                }
                Err(_) => {}
            }
        }
        let playback = playback_for(&snapshot);
        if is_news(last_playback.as_ref(), &playback) {
            let shown = playback.clone();
            match tell(&app, &mut controls, move |controls| {
                // A Mac keeps the last position when a song is stopped.
                if cfg!(target_os = "macos") && shown == MediaPlayback::Stopped {
                    controls.set_playback(MediaPlayback::Paused {
                        progress: Some(MediaPosition(Duration::ZERO)),
                    })?;
                }
                controls.set_playback(shown)
            }) {
                Ok(()) => {
                    last_playback = Some((playback, Instant::now()));
                    playback_error_logged = false;
                }
                Err(error) if !playback_error_logged => {
                    eprintln!("System media controls: playback update failed: {error}");
                    playback_error_logged = true;
                }
                Err(_) => {}
            }
        }
        // Only here the system shows the volume of the app.
        #[cfg(target_os = "linux")]
        {
            let volume = snapshot.playback.volume / 100.0;
            if last_volume != Some(volume) && controls.set_volume(volume).is_ok() {
                last_volume = Some(volume);
            }
        }
    }
    let _ = tell(&app, &mut controls, |controls| {
        controls.set_playback(MediaPlayback::Stopped)
    });
    // controls detach before the apartment is uninitialized (reverse drop
    // order), including normal application exit and every early return.
}

/// Whether the system has to hear of this. A Mac counts the seconds itself and
/// asks not to be told each of them, only when the song jumps. The others show
/// the position they were told last.
fn is_news(last: Option<&(MediaPlayback, Instant)>, now: &MediaPlayback) -> bool {
    let Some((last, told)) = last else {
        return true;
    };
    if let (
        true,
        MediaPlayback::Playing {
            progress: Some(MediaPosition(then)),
        },
        MediaPlayback::Playing {
            progress: Some(MediaPosition(now)),
        },
    ) = (cfg!(target_os = "macos"), last, now)
    {
        return (*then + told.elapsed()).abs_diff(*now) > Duration::from_secs(1);
    }
    last != now
}

fn seconds(value: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(value).ok()
}

fn metadata_for(snapshot: &AppSnapshot) -> Metadata {
    let track = snapshot.playback.track_id.as_ref().and_then(|id| {
        snapshot
            .tracks
            .iter()
            .find(|track| &track.id == id)
            .or_else(|| {
                snapshot
                    .sessions
                    .iter()
                    .flat_map(|session| &session.entries)
                    .map(|entry| &entry.track)
                    .find(|track| &track.id == id)
            })
    });
    match track {
        Some(track) => Metadata {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration: seconds(snapshot.playback.duration).filter(|duration| !duration.is_zero()),
        },
        None => Metadata::default(),
    }
}

fn playback_for(snapshot: &AppSnapshot) -> MediaPlayback {
    let progress = seconds(snapshot.playback.position.max(0.0)).map(MediaPosition);
    match snapshot.playback.status.as_str() {
        "playing" => MediaPlayback::Playing { progress },
        "paused" => MediaPlayback::Paused { progress },
        _ => MediaPlayback::Stopped,
    }
}

fn command_for_event(event: MediaControlEvent, snapshot: &AppSnapshot) -> Option<PlayerCommand> {
    let relative_seek = |direction: SeekDirection, amount: f64| {
        let offset = match direction {
            SeekDirection::Forward => amount,
            SeekDirection::Backward => -amount,
        };
        let mut position = (snapshot.playback.position + offset).max(0.0);
        if snapshot.playback.duration.is_finite() && snapshot.playback.duration > 0.0 {
            position = position.min(snapshot.playback.duration);
        }
        PlayerCommand::Seek { position }
    };
    Some(match event {
        MediaControlEvent::Play => PlayerCommand::Play,
        MediaControlEvent::Pause => PlayerCommand::Pause,
        MediaControlEvent::Toggle => PlayerCommand::PlayPause,
        MediaControlEvent::Stop => PlayerCommand::Stop,
        MediaControlEvent::Next => PlayerCommand::Next,
        MediaControlEvent::Previous => PlayerCommand::Previous,
        MediaControlEvent::Seek(direction) => relative_seek(direction, 10.0),
        MediaControlEvent::SeekBy(direction, amount) => {
            relative_seek(direction, amount.as_secs_f64())
        }
        MediaControlEvent::SetPosition(position) => PlayerCommand::Seek {
            position: position.0.as_secs_f64(),
        },
        MediaControlEvent::SetVolume(volume) if volume.is_finite() => PlayerCommand::SetVolume {
            volume: volume.clamp(0.0, 1.0) * 100.0,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(seconds: u64) -> MediaPlayback {
        MediaPlayback::Playing {
            progress: Some(MediaPosition(Duration::from_secs(seconds))),
        }
    }

    #[test]
    fn the_system_hears_of_every_change_it_cannot_know() {
        let told = (
            playing(10),
            Instant::now().checked_sub(Duration::from_secs(5)).unwrap(),
        );
        assert!(is_news(None, &playing(0)));
        // Five seconds later the song should be five seconds further.
        let counts_itself = cfg!(target_os = "macos");
        assert_eq!(is_news(Some(&told), &playing(15)), !counts_itself);
        assert_eq!(is_news(Some(&told), &playing(10)), counts_itself);
        assert!(is_news(Some(&told), &playing(60)));
        assert!(is_news(Some(&told), &playing(2)));
        assert!(is_news(
            Some(&told),
            &MediaPlayback::Paused {
                progress: Some(MediaPosition(Duration::from_secs(15)))
            }
        ));
        assert!(is_news(Some(&told), &MediaPlayback::Stopped));
    }
}
