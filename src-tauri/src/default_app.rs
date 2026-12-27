//! Makes the app the one that opens songs on a double-click, on macOS and Linux.
//! Windows lets only the user do that, on a page of its settings: see `desktop`.
#[cfg(not(windows))]
use player_application::AppResult;
use serde::Serialize;

/// This many of the kinds of file open in the app now, and so many were meant.
#[derive(Serialize)]
#[cfg_attr(windows, allow(dead_code))]
pub(super) struct MadeDefault {
    pub done: usize,
    pub meant: usize,
}

#[cfg(target_os = "macos")]
pub(super) use mac::become_default;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use block2::RcBlock;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSError, NSString};
    use objc2_uniform_type_identifiers::UTType;
    use player_application::AppError;
    use std::{path::Path, sync::mpsc};

    /// The usual kinds of song and the ones in the library. Not everything the
    /// app can open, because macOS asks the user about each kind by itself.
    fn everyday_kinds(library: &[String]) -> Vec<Retained<UTType>> {
        let mut kinds: Vec<Retained<UTType>> = Vec::new();
        let usual = ["mp3", "m4a", "flac", "wav"].into_iter();
        for ending in usual.chain(library.iter().map(String::as_str)) {
            let kind = UTType::typeWithFilenameExtension(&NSString::from_str(ending));
            // One without a name of its own stands for an ending nobody declared.
            if let Some(kind) = kind.filter(|kind| !kind.isDynamic() && !kinds.contains(kind)) {
                kinds.push(kind);
            }
        }
        kinds
    }

    /// Whether an app in this place will still be there later: not on the disk
    /// image it came on, nor where macOS puts a download that was never moved.
    fn stays(app: &Path) -> bool {
        app.extension().is_some_and(|ending| ending == "app")
            && !app.starts_with("/Volumes")
            && !app
                .components()
                .any(|part| part.as_os_str() == "AppTranslocation")
    }

    /// Returns when the user has answered all questions of macOS.
    pub fn become_default(library: &[String]) -> AppResult<MadeDefault> {
        autoreleasepool(|_| {
            let app = NSBundle::mainBundle().bundleURL();
            let place = app
                .to_file_path()
                .filter(|place| stays(place))
                .ok_or_else(|| AppError::new("default_app_place", "The app is not installed"))?;
            let workspace = NSWorkspace::sharedWorkspace();
            let ours = |kind: &UTType| {
                workspace
                    .URLForApplicationToOpenContentType(kind)
                    .and_then(|url| url.to_file_path())
                    .is_some_and(|other| other == place)
            };
            let kinds = everyday_kinds(library);
            for kind in kinds.iter().filter(|kind| !ours(kind)) {
                let (tx, answered) = mpsc::channel();
                let done = RcBlock::new(move |_: *mut NSError| {
                    let _ = tx.send(());
                });
                workspace.setDefaultApplicationAtURL_toOpenContentType_completionHandler(
                    &app,
                    kind,
                    Some(&done),
                );
                // The question stays open for as long as the user likes.
                let _ = answered.recv();
            }
            match kinds.iter().filter(|kind| ours(kind)).count() {
                0 => Err(AppError::new("default_app", "macOS kept the other app")),
                done => Ok(MadeDefault {
                    done,
                    meant: kinds.len(),
                }),
            }
        })
    }

    #[test]
    fn asks_about_the_usual_kinds_and_those_in_the_library_once() {
        let usual = everyday_kinds(&[]);
        assert_eq!(usual.len(), 4);
        let more = ["mp3", "aiff", "aif", "no-such-ending"].map(String::from);
        assert_eq!(everyday_kinds(&more).len(), 5);
    }

    #[test]
    fn an_app_that_will_be_gone_later_is_not_made_the_default() {
        assert!(stays(Path::new("/Applications/Song Player.app")));
        assert!(!stays(Path::new("/Volumes/Song Player/Song Player.app")));
        assert!(!stays(Path::new(
            "/private/var/folders/x/AppTranslocation/1/d/Song Player.app"
        )));
        assert!(!stays(Path::new("/projects/song-player/target/debug")));
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::become_default;

/// Also built for the tests on a Mac.
#[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
mod linux {
    #[cfg(target_os = "linux")]
    use super::*;

    /// The entry the package puts into the system's list of apps. It names the
    /// kinds of file the app opens.
    const ENTRY: &str = "Song Player.desktop";

    fn kinds_in(entry: &str) -> Vec<&str> {
        let kinds = entry
            .lines()
            .find_map(|line| line.strip_prefix("MimeType="));
        kinds
            .unwrap_or_default()
            .split(';')
            .filter(|kind| !kind.is_empty())
            .collect()
    }

    /// The app that the user's own list names for MP3 files.
    fn chosen_in(list: &str) -> Option<&str> {
        list.lines()
            .skip_while(|line| line.trim() != "[Default Applications]")
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .find_map(|line| line.strip_prefix("audio/mpeg="))
            .map(|apps| apps.split(';').next().unwrap_or_default().trim())
    }

    #[cfg(target_os = "linux")]
    pub fn become_default(_library: &[String]) -> AppResult<MadeDefault> {
        use player_application::AppError;
        use std::{
            env, fs,
            path::{Path, PathBuf},
            process::{Command, Stdio},
        };

        let entry = fs::read_to_string(Path::new("/usr/share/applications").join(ENTRY))
            .map_err(|error| AppError::new("default_app_place", error))?;
        let kinds = kinds_in(&entry);
        let set = Command::new("xdg-mime")
            .args(["default", ENTRY])
            .args(&kinds)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let settings = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".config")));
        let list = settings
            .and_then(|folder| fs::read_to_string(folder.join("mimeapps.list")).ok())
            .unwrap_or_default();
        if set.is_ok_and(|status| status.success()) && chosen_in(&list) == Some(ENTRY) {
            Ok(MadeDefault {
                done: kinds.len(),
                meant: kinds.len(),
            })
        } else {
            Err(AppError::new("default_app", "xdg-mime changed nothing"))
        }
    }

    #[test]
    fn the_entry_has_the_name_the_package_gives_it() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            format!("{}.desktop", config["productName"].as_str().unwrap()),
            ENTRY
        );
    }

    #[test]
    fn reads_the_kinds_and_the_choice_from_the_lists_of_the_system() {
        let entry = "[Desktop Entry]\nName=Song Player\nMimeType=audio/mpeg;audio/flac\n";
        assert_eq!(kinds_in(entry), ["audio/mpeg", "audio/flac"]);
        assert!(kinds_in("[Desktop Entry]\n").is_empty());

        let list = "[Added Associations]\naudio/mpeg=other.desktop;\n\n[Default Applications]\naudio/flac=other.desktop\naudio/mpeg=Song Player.desktop\n";
        assert_eq!(chosen_in(list), Some(ENTRY));
        assert_eq!(
            chosen_in("[Added Associations]\naudio/mpeg=Song Player.desktop;\n"),
            None
        );
    }
}
