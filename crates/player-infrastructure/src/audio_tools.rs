//! Offline audio work is deliberately separate from the playback engine. Every
//! subprocess receives an argument vector, owns its pipes, and can be cancelled.
use crate::InfraError;
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{ItemKey, Tag},
};
#[cfg(any(windows, test))]
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const FFMPEG_WINDOWS_SHA256: &str =
    "08e9b6d38a6d530fe1c1fa96cb0e447ab5827dfae17ce252973682155cb397b2";
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub struct AudioTools {
    executable: PathBuf,
}

#[derive(Debug, Clone, Copy)]
pub struct GainResult {
    pub gain: f64,
    pub peak: f64,
}

struct SiblingFile {
    path: PathBuf,
}
impl Drop for SiblingFile {
    fn drop(&mut self) {
        // On a Mac a copy has the song's access list too, and that can forbid to
        // delete it.
        #[cfg(target_os = "macos")]
        if fs::remove_file(&self.path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
        {
            let _ = Command::new("/bin/chmod")
                .arg("-N")
                .arg(&self.path)
                .output();
        }
        let _ = fs::remove_file(&self.path);
    }
}

fn sibling(path: &Path) -> Result<SiblingFile, InfraError> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for _ in 0..32 {
        let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("tmp");
        let temporary = directory.join(format!(
            ".song-player-{}-{now}-{nonce}.{extension}",
            std::process::id()
        ));
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
        {
            Ok(_) => return Ok(SiblingFile { path: temporary }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(InfraError::new(
        "export_error",
        "Could not reserve temporary output",
    ))
}

fn cancelled() -> InfraError {
    InfraError::new("cancelled", "Audio task cancelled")
}
fn check_cancel(cancel: &AtomicBool) -> Result<(), InfraError> {
    if cancel.load(Ordering::Relaxed) {
        Err(cancelled())
    } else {
        Ok(())
    }
}
fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut tail = Vec::new();
        let mut chunk = [0_u8; 4096];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    tail.extend_from_slice(&chunk[..n]);
                    if tail.len() > 65_536 {
                        tail.drain(..tail.len() - 65_536);
                    }
                }
            }
        }
        String::from_utf8_lossy(&tail).into_owned()
    })
}
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}
/// FFmpeg reads xHE-AAC itself only from version 7.1 on, and the Mac app has an
/// older one. If it refuses a song for that, macOS decodes it instead.
fn with_decoder<T>(
    mut attempt: impl FnMut(&[&str]) -> Result<T, InfraError>,
) -> Result<T, InfraError> {
    match attempt(&[]) {
        Err(error)
            if cfg!(target_os = "macos") && error.detail.contains("Audio object type 42") =>
        {
            attempt(&["-c:a", "aac_at"])
        }
        result => result,
    }
}

/// Where FFmpeg is looked for, in this order. Windows only takes the pinned copy
/// that comes with the app.
fn candidates(
    folders: &[PathBuf],
    explicit: Option<PathBuf>,
    program: Option<&Path>,
    path: Option<&OsStr>,
) -> Vec<PathBuf> {
    if cfg!(windows) {
        return folders.iter().map(|dir| dir.join("ffmpeg.exe")).collect();
    }
    // A Mac app started from the Finder does not get the terminal's PATH.
    let homebrew: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin"]
    } else {
        &[]
    };
    let beside_the_program = program.and_then(Path::parent).map(Path::to_path_buf);
    let system = path.into_iter().flat_map(std::env::split_paths);
    let own = folders.iter().map(|dir| dir.join("ffmpeg"));
    let others = beside_the_program
        .into_iter()
        .chain(system.filter(|dir| dir.is_absolute()))
        .chain(homebrew.iter().map(PathBuf::from))
        .map(|dir| dir.join("ffmpeg"));
    own.chain(explicit).chain(others).collect()
}

impl AudioTools {
    /// The app's own FFmpeg, or on systems other than Windows any that is there.
    pub fn find(folders: &[PathBuf]) -> Result<Self, InfraError> {
        candidates(
            folders,
            std::env::var_os("SONG_PLAYER_FFMPEG_PATH").map(PathBuf::from),
            std::env::current_exe().ok().as_deref(),
            std::env::var_os("PATH").as_deref(),
        )
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| {
            InfraError::new(
                "audio_tools_missing",
                if cfg!(windows) {
                    "FFmpeg runtime not found; run scripts/build-mpv-windows.py"
                } else {
                    "FFmpeg was not found"
                },
            )
        })
        .and_then(Self::new)
    }

    /// Windows binaries are a pinned, verified build. Other platforms use an
    /// explicit executable supplied by the host rather than a shell command.
    pub fn new(executable: PathBuf) -> Result<Self, InfraError> {
        if !executable.is_file() {
            return Err(InfraError::new(
                "audio_tools_missing",
                "FFmpeg runtime is not installed",
            ));
        }
        #[cfg(windows)]
        {
            let mut file = fs::File::open(&executable)?;
            let mut hash = Sha256::new();
            let mut bytes = [0_u8; 65_536];
            loop {
                let n = file.read(&mut bytes)?;
                if n == 0 {
                    break;
                }
                hash.update(&bytes[..n]);
            }
            if format!("{:x}", hash.finalize()) != FFMPEG_WINDOWS_SHA256 {
                return Err(InfraError::new(
                    "audio_tools_invalid",
                    "FFmpeg runtime failed SHA256 verification",
                ));
            }
        }
        Ok(Self { executable })
    }
    fn command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        command.args(["-hide_banner", "-nostdin", "-loglevel", "info"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command
    }
    fn run(
        &self,
        args: &[String],
        seconds: f64,
        cancel: &AtomicBool,
        progress: &mut impl FnMut(f64),
    ) -> Result<String, InfraError> {
        check_cancel(cancel)?;
        let mut child = self
            .command()
            .args(["-progress", "pipe:1", "-stats_period", "0.2"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = drain(child.stderr.take().unwrap());
        let output = child.stdout.take().unwrap();
        let (send, receive) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(value) = line
                    .strip_prefix("out_time_us=")
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    let _ = send.send(value / 1_000_000.0);
                }
            }
        });
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                stop(&mut child);
                let _ = reader.join();
                let _ = stderr.join();
                return Err(cancelled());
            }
            while let Ok(time) = receive.try_recv() {
                if seconds > 0.0 {
                    progress((time / seconds).clamp(0.0, 0.99));
                }
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        let _ = reader.join();
        let log = stderr.join().unwrap_or_default();
        if !status.success() {
            return Err(InfraError::new("audio_processing", log));
        }
        check_cancel(cancel)?;
        progress(1.0);
        Ok(log)
    }

    /// Concatenate decoded, identically formatted PCM, then run ONE ReplayGain
    /// scanner over the complete stream. This is real album/folder analysis,
    /// never an average of logarithmic per-track gain numbers.
    pub fn analyze(
        &self,
        inputs: &[(PathBuf, f64)],
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<GainResult, InfraError> {
        if inputs.is_empty() {
            return Err(InfraError::new("invalid_input", "No audio selected"));
        }
        let mut analyzer = self
            .command()
            .args([
                "-f",
                "f32le",
                "-ar",
                "44100",
                "-ac",
                "2",
                "-i",
                "pipe:0",
                "-af",
                "replaygain",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let log_reader = drain(analyzer.stderr.take().unwrap());
        let mut destination = analyzer.stdin.take().unwrap();
        let total = inputs
            .iter()
            .map(|(_, duration)| duration.max(0.0))
            .sum::<f64>();
        let mut decoded = 0_u64;
        let result = (|| -> Result<(), InfraError> {
            let mut add = |input: &Path, reader: &[&str]| -> Result<(), InfraError> {
                check_cancel(cancel)?;
                let mut decoder = self
                    .command()
                    .args(reader)
                    .arg("-i")
                    .arg(input)
                    .args([
                        "-vn", "-sn", "-dn", "-ar", "44100", "-ac", "2", "-f", "f32le", "pipe:1",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()?;
                let decoder_log = drain(decoder.stderr.take().unwrap());
                let mut source = decoder.stdout.take().unwrap();
                let mut buffer = [0_u8; 65_536];
                let copy = (|| -> Result<(), InfraError> {
                    loop {
                        check_cancel(cancel)?;
                        let n = source.read(&mut buffer)?;
                        if n == 0 {
                            break;
                        }
                        destination.write_all(&buffer[..n])?;
                        decoded += n as u64;
                        if total > 0.0 {
                            progress((decoded as f64 / (44_100.0 * 8.0) / total).clamp(0.0, 0.99));
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = copy {
                    stop(&mut decoder);
                    let _ = decoder_log.join();
                    return Err(error);
                }
                let status = decoder.wait()?;
                let log = decoder_log.join().unwrap_or_default();
                if !status.success() {
                    return Err(InfraError::new("audio_processing", log));
                }
                Ok(())
            };
            for (input, _) in inputs {
                with_decoder(|reader| add(input, reader))?;
            }
            Ok(())
        })();
        drop(destination);
        if let Err(error) = result {
            stop(&mut analyzer);
            let _ = log_reader.join();
            return Err(error);
        }
        let status = analyzer.wait()?;
        let log = log_reader.join().unwrap_or_default();
        if !status.success() {
            return Err(InfraError::new("audio_processing", log));
        }
        check_cancel(cancel)?;
        let result = parse_replaygain(&log)?;
        progress(1.0);
        Ok(result)
    }

    // Keep explicit edit and process parameters at this adapter boundary.
    #[allow(clippy::too_many_arguments)]
    pub fn export_selection(
        &self,
        input: &Path,
        output: &Path,
        start: f64,
        end: f64,
        remove: bool,
        duration: f64,
        cancel: &AtomicBool,
        progress: impl FnMut(f64),
    ) -> Result<(), InfraError> {
        self.export_inner(
            input, output, start, end, remove, duration, None, cancel, progress,
        )
    }
    pub fn preview_selection(
        &self,
        input: &Path,
        output: &Path,
        start: f64,
        end: f64,
        remove: bool,
        duration: f64,
    ) -> Result<(), InfraError> {
        self.export_inner(
            input,
            output,
            start,
            end,
            remove,
            duration,
            Some(90.0),
            &AtomicBool::new(false),
            |_| {},
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn export_inner(
        &self,
        input: &Path,
        output: &Path,
        start: f64,
        end: f64,
        remove: bool,
        duration: f64,
        limit: Option<f64>,
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<(), InfraError> {
        validate_selection(start, end, duration, remove)?;
        reject_source_output(input, output)?;
        let extension = output
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (format, codec) = match extension.as_str() {
            "flac" => ("flac", "flac"),
            "wav" => (
                "wav",
                if limit.is_some() {
                    "pcm_s16le"
                } else {
                    "pcm_s24le"
                },
            ),
            _ => {
                return Err(InfraError::new(
                    "invalid_input",
                    "Choose FLAC or WAV for edited copies",
                ))
            }
        };
        let temporary = sibling(output)?;
        let filter = selection_filter(start, end, remove, duration);
        let mut args: Vec<String> = vec![
            "-i".into(),
            input.to_string_lossy().into_owned(),
            "-filter_complex".into(),
            filter,
            "-map".into(),
            "[out]".into(),
            "-map_metadata".into(),
            "0".into(),
            "-c:a".into(),
            codec.into(),
        ];
        if let Some(seconds) = limit {
            args.extend([
                "-t".into(),
                seconds.to_string(),
                "-ac".into(),
                "2".into(),
                "-ar".into(),
                "44100".into(),
            ]);
        }
        args.extend([
            "-f".into(),
            format.into(),
            temporary.path.to_string_lossy().into_owned(),
        ]);
        let length = if remove {
            duration - (end - start)
        } else {
            end - start
        };
        with_decoder(|reader| {
            let mut all = vec!["-y".to_owned()];
            all.extend(reader.iter().map(|&arg| arg.to_owned()));
            all.extend_from_slice(&args);
            let length = limit.map_or(length, |l| length.min(l));
            self.run(&all, length, cancel, &mut progress)
        })?;
        check_cancel(cancel)?;
        // Recheck after processing: symlinks and aliases must never replace the
        // source. Publish only a complete, durable sibling on the same volume.
        reject_source_output(input, output)?;
        OpenOptions::new()
            .write(true)
            .open(&temporary.path)?
            .sync_all()?;
        fs::rename(&temporary.path, output)?;
        Ok(())
    }

    pub fn waveform(&self, input: &Path, duration: f64) -> Result<Waveform, InfraError> {
        if !duration.is_finite() || duration <= 0.0 || duration > 43_200.0 {
            return Err(InfraError::new(
                "invalid_input",
                "Waveform requires an audio duration of at most 12 hours",
            ));
        }
        with_decoder(|reader| self.read_waveform(input, duration, reader))
    }
    fn read_waveform(
        &self,
        input: &Path,
        duration: f64,
        reader: &[&str],
    ) -> Result<Waveform, InfraError> {
        let mut child = self
            .command()
            .args(reader)
            .arg("-i")
            .arg(input)
            .args([
                "-vn", "-sn", "-dn", "-ac", "1", "-ar", "8000", "-f", "f32le", "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let log = drain(child.stderr.take().unwrap());
        let mut source = BufReader::new(child.stdout.take().unwrap());
        let mut peaks = vec![0_f64; 1000];
        let mut bands = [(); 4].map(|_| vec![0_f64; 1000]);
        let mut counts = vec![0_u32; 1000];
        let mut split = BandSplit::default();
        let mut index = 0_u64;
        let mut sample = [0_u8; 4];
        loop {
            match source.read_exact(&mut sample) {
                Ok(()) => {
                    let value = f32::from_le_bytes(sample) as f64;
                    let bucket = ((index as f64 / (duration * 8000.0)) * 1000.0) as usize;
                    if bucket < 1000 && value.is_finite() {
                        peaks[bucket] = peaks[bucket].max(value.abs());
                        let (low, middle, high) = split.next(value);
                        for (band, part) in bands.iter_mut().zip([value, low, middle, high]) {
                            band[bucket] += part * part;
                        }
                        counts[bucket] += 1;
                    }
                    index += 1;
                }
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => {
                    stop(&mut child);
                    let _ = log.join();
                    return Err(e.into());
                }
            }
        }
        let status = child.wait()?;
        let diagnostic = log.join().unwrap_or_default();
        if !status.success() {
            return Err(InfraError::new("audio_processing", diagnostic));
        }
        let maximum = peaks.iter().copied().fold(0.0_f64, f64::max);
        if maximum > 0.0 {
            for peak in &mut peaks {
                *peak /= maximum;
            }
        }
        for band in &mut bands {
            for (sum, count) in band.iter_mut().zip(&counts) {
                *sum = (*sum / f64::from((*count).max(1))).sqrt();
            }
        }
        let [level, low, middle, high] = bands;
        Ok(Waveform {
            peaks,
            level,
            low,
            middle,
            high,
        })
    }

    pub fn validate_image(&self, path: &Path) -> Result<(), InfraError> {
        let args = vec![
            "-max_pixels".into(),
            "16777216".into(),
            "-i".into(),
            path.to_string_lossy().into_owned(),
            "-frames:v".into(),
            "1".into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ];
        self.run(&args, 0.0, &AtomicBool::new(false), &mut |_| {})
            .map(|_| ())
    }
}

/// A song in 1000 equal parts, for drawing it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Waveform {
    /// The loudest moment of each part, 1 is the loudest of the song.
    pub peaks: Vec<f64>,
    /// How loud each part is on average. Unlike the peaks, which are at the top all the
    /// time in most of today's music, it tells the quiet parts from the loud ones.
    pub level: Vec<f64>,
    /// The same for the bass, the middle and the treble alone.
    pub low: Vec<f64>,
    pub middle: Vec<f64>,
    pub high: Vec<f64>,
}

/// Splits sound of 8000 samples a second at about 180 and 1400 Hz. Soft edges are enough for a picture.
#[derive(Default)]
struct BandSplit {
    low: [f64; 2],
    middle: [f64; 2],
    below: f64,
}
impl BandSplit {
    fn next(&mut self, value: f64) -> (f64, f64, f64) {
        let share = |frequency: f64| 1.0 - (-std::f64::consts::TAU * frequency / 8000.0).exp();
        let (bass, treble) = (share(180.0), share(1400.0));
        self.low[0] += bass * (value - self.low[0]);
        self.low[1] += bass * (self.low[0] - self.low[1]);
        self.below += treble * (value - self.below);
        self.middle[0] += treble * (value - self.low[0] - self.middle[0]);
        self.middle[1] += treble * (self.middle[0] - self.middle[1]);
        (self.low[1], self.middle[1], value - self.below)
    }
}

pub fn parse_replaygain(log: &str) -> Result<GainResult, InfraError> {
    let number = |key: &str| {
        log.lines().rev().find_map(|line| {
            line.split_once(key)
                .and_then(|(_, tail)| tail.split_whitespace().next())
                .and_then(|s| s.parse::<f64>().ok())
        })
    };
    let gain = number("track_gain = ").filter(|v| v.is_finite() && (-100.0..=100.0).contains(v));
    let peak = number("track_peak = ").filter(|v| v.is_finite() && (0.0..=100.0).contains(v));
    match (gain, peak) {
        (Some(gain), Some(peak)) => Ok(GainResult { gain, peak }),
        _ => Err(InfraError::new(
            "analysis_error",
            "FFmpeg did not return valid ReplayGain values",
        )),
    }
}
fn validate_selection(start: f64, end: f64, duration: f64, remove: bool) -> Result<(), InfraError> {
    if !start.is_finite()
        || !end.is_finite()
        || !duration.is_finite()
        || duration <= 0.0
        || start < 0.0
        || end <= start
        || end > duration + 0.001
        || (remove && start == 0.0 && end >= duration)
    {
        return Err(InfraError::new(
            "invalid_input",
            "Select a nonempty audio range within the song",
        ));
    }
    Ok(())
}
fn selection_filter(start: f64, end: f64, remove: bool, duration: f64) -> String {
    if !remove {
        format!("[0:a]atrim=start={start:.9}:end={end:.9},asetpts=PTS-STARTPTS[out]")
    } else if start == 0.0 {
        format!("[0:a]atrim=start={end:.9},asetpts=PTS-STARTPTS[out]")
    } else if end >= duration {
        format!("[0:a]atrim=end={start:.9},asetpts=PTS-STARTPTS[out]")
    } else {
        format!("[0:a]asplit=2[a][b];[a]atrim=end={start:.9},asetpts=PTS-STARTPTS[left];[b]atrim=start={end:.9},asetpts=PTS-STARTPTS[right];[left][right]concat=n=2:v=0:a=1[out]")
    }
}
fn reject_source_output(input: &Path, output: &Path) -> Result<(), InfraError> {
    let source = fs::canonicalize(input)?;
    let destination = if output.exists() {
        fs::canonicalize(output)?
    } else {
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::canonicalize(parent)?.join(
            output
                .file_name()
                .ok_or_else(|| InfraError::new("invalid_input", "Output must name a file"))?,
        )
    };
    let same = if cfg!(windows) {
        source
            .to_string_lossy()
            .eq_ignore_ascii_case(&destination.to_string_lossy())
    } else {
        source == destination
    };
    if same {
        return Err(InfraError::new(
            "invalid_input",
            "The edited copy must use a different file from the original",
        ));
    }
    // Canonical paths catch symlinks; hard links require file identity as well.
    #[cfg(windows)]
    if output.exists() && same_windows_file(input, output)? {
        return Err(InfraError::new(
            "invalid_input",
            "Output is a hard link to the original",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn same_windows_file(a: &Path, b: &Path) -> Result<bool, InfraError> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Information {
        attributes: u32,
        created: FileTime,
        accessed: FileTime,
        written: FileTime,
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut Information) -> i32;
    }
    let a = fs::File::open(a)?;
    let b = fs::File::open(b)?;
    let mut ai = Information::default();
    let mut bi = Information::default();
    // SAFETY: Open file handles stay live and structures match BY_HANDLE_FILE_INFORMATION.
    if unsafe { GetFileInformationByHandle(a.as_raw_handle(), &mut ai) } == 0
        || unsafe { GetFileInformationByHandle(b.as_raw_handle(), &mut bi) } == 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(ai.volume == bi.volume && ai.index_high == bi.index_high && ai.index_low == bi.index_low)
}
/// Metadata writes are opt-in and transactional per file: edit a sibling copy,
/// read the values back with Lofty, then replace the original. Folder gain has
/// no interoperable tag and is intentionally stored only in the app database.
pub fn write_gain_tags(path: &Path, result: GainResult, album: bool) -> Result<(), InfraError> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "flac" | "mp3" | "ogg" | "oga" | "m4a") {
        return Err(InfraError::new(
            "unsupported_tags",
            "ReplayGain tag writing supports FLAC, MP3, Ogg Vorbis and M4A",
        ));
    }
    // The folder alone decides whether a file may be replaced, so the song is
    // asked too. On a Mac the copy of a locked song would be locked as well, and
    // nobody could delete it.
    #[cfg(unix)]
    OpenOptions::new().write(true).open(path)?;
    let temporary = sibling(path)?;
    fs::copy(path, &temporary.path)?;
    let mut file = lofty::read_from_path(&temporary.path)
        .map_err(|e| InfraError::new("tag_error", e.to_string()))?;
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(file.primary_tag_type()));
    }
    let tag = file
        .primary_tag_mut()
        .ok_or_else(|| InfraError::new("tag_error", "File has no writable metadata"))?;
    let (gain_key, peak_key) = if album {
        (ItemKey::ReplayGainAlbumGain, ItemKey::ReplayGainAlbumPeak)
    } else {
        (ItemKey::ReplayGainTrackGain, ItemKey::ReplayGainTrackPeak)
    };
    let gain = format!("{:+.2} dB", result.gain);
    let peak = format!("{:.8}", result.peak);
    tag.insert_text(gain_key, gain.clone());
    tag.insert_text(peak_key, peak.clone());
    file.save_to_path(&temporary.path, WriteOptions::default())
        .map_err(|e| InfraError::new("tag_error", e.to_string()))?;
    let verified = lofty::read_from_path(&temporary.path)
        .map_err(|e| InfraError::new("tag_error", e.to_string()))?;
    let tags = verified
        .primary_tag()
        .ok_or_else(|| InfraError::new("tag_error", "Written tags could not be read back"))?;
    if tags.get_string(gain_key) != Some(gain.as_str())
        || tags.get_string(peak_key) != Some(peak.as_str())
    {
        return Err(InfraError::new(
            "tag_error",
            "ReplayGain metadata verification failed",
        ));
    }
    let copy = OpenOptions::new().write(true).open(&temporary.path)?;
    // A copy counts as created now, but this one takes the place of the song.
    // Some disks know no such date, which is no reason to fail.
    #[cfg(target_os = "macos")]
    if let Ok(created) = fs::metadata(path).and_then(|song| song.created()) {
        use std::os::macos::fs::FileTimesExt;
        let _ = copy.set_times(fs::FileTimes::new().set_created(created));
    }
    #[cfg(target_os = "linux")]
    crate::attributes::carry_over(path, &temporary.path)?;
    copy.sync_all()?;
    fs::rename(&temporary.path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds;
    #[cfg(windows)]
    #[test]
    fn a_write_protected_song_stays_as_it_is_without_a_copy_beside_it() {
        let directory = tempfile::tempdir().unwrap();
        let song = directory.path().join("Song.mp3");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sounds/tone.mp3");
        fs::write(&song, fs::read(&original).unwrap()).unwrap();
        let protect = |on| {
            let mut permissions = fs::metadata(&song).unwrap().permissions();
            permissions.set_readonly(on);
            fs::set_permissions(&song, permissions).unwrap();
        };
        protect(true);
        let gain = GainResult {
            gain: -3.,
            peak: 0.5,
        };
        let refused = write_gain_tags(&song, gain, false).is_err();
        let files = fs::read_dir(directory.path()).unwrap().count();
        protect(false);
        assert!(refused);
        assert_eq!(files, 1, "Nothing is left behind");
        assert_eq!(fs::read(&song).unwrap(), fs::read(&original).unwrap());
        write_gain_tags(&song, gain, false).unwrap();
    }

    #[test]
    fn parses_only_finite_complete_scanner_results() {
        let value = parse_replaygain(
            "[ReplayGain] track_gain = -3.45 dB\n[ReplayGain] track_peak = 0.998765\n",
        )
        .unwrap();
        assert_eq!(value.gain, -3.45);
        assert_eq!(value.peak, 0.998765);
        assert!(parse_replaygain("track_gain = NaN dB\ntrack_peak = 1").is_err());
        assert!(parse_replaygain("track_gain = 2 dB").is_err());
    }
    #[test]
    fn ffmpeg_is_looked_for_in_the_app_before_the_system() {
        let found = candidates(
            &[PathBuf::from("/app/ffmpeg")],
            Some(PathBuf::from("/chosen/ffmpeg")),
            Some(Path::new("/app/MacOS/song-player")),
            Some(OsStr::new("/usr/bin:relative:/bin")),
        );
        let expected: &[&str] = if cfg!(windows) {
            &["/app/ffmpeg/ffmpeg.exe"]
        } else if cfg!(target_os = "macos") {
            &[
                "/app/ffmpeg/ffmpeg",
                "/chosen/ffmpeg",
                "/app/MacOS/ffmpeg",
                "/usr/bin/ffmpeg",
                "/bin/ffmpeg",
                "/opt/homebrew/bin/ffmpeg",
                "/usr/local/bin/ffmpeg",
            ]
        } else {
            &[
                "/app/ffmpeg/ffmpeg",
                "/chosen/ffmpeg",
                "/app/MacOS/ffmpeg",
                "/usr/bin/ffmpeg",
                "/bin/ffmpeg",
            ]
        };
        assert_eq!(
            found,
            expected.iter().map(PathBuf::from).collect::<Vec<_>>()
        );
    }
    #[test]
    fn source_and_hard_link_are_rejected_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("song.wav");
        fs::write(&original, b"original").unwrap();
        assert!(reject_source_output(&original, &original).is_err());
        let link = dir.path().join("alias.wav");
        fs::hard_link(&original, &link).unwrap();
        #[cfg(windows)]
        assert!(reject_source_output(&original, &link).is_err());
        // Elsewhere a finished copy takes over the name, and the song under its
        // other name stays as it is.
        #[cfg(not(windows))]
        {
            assert!(reject_source_output(&original, &link).is_ok());
            let copy = sibling(&link).unwrap();
            fs::write(&copy.path, b"edited").unwrap();
            fs::rename(&copy.path, &link).unwrap();
            assert_eq!(fs::read(&link).unwrap(), b"edited");
        }
        assert_eq!(fs::read(original).unwrap(), b"original");
    }
    #[test]
    fn edit_ranges_reject_empty_full_removal_and_nonfinite_values() {
        assert!(validate_selection(0.0, 10.0, 10.0, true).is_err());
        assert!(validate_selection(f64::NAN, 2.0, 10.0, false).is_err());
        assert!(validate_selection(2.0, 5.0, 10.0, true).is_ok());
        assert!(selection_filter(2.0, 5.0, true, 10.0).contains("concat=n=2"));
    }

    fn runtime() -> AudioTools {
        let folder = if cfg!(target_os = "macos") {
            "../../src-tauri/macos/runtime"
        } else {
            "../../src-tauri/resources/ffmpeg"
        };
        AudioTools::find(&[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(folder)]).unwrap()
    }
    /// Three seconds of 440 Hz. Not every FFmpeg has a generator for it. Says
    /// whether this FFmpeg can write the format.
    fn tone(tool: &AudioTools, path: &Path, volume: f64, rate: u32, codec: &str) -> bool {
        let samples = 3 * rate;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + samples * 2).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(2_u16.to_le_bytes());
        wav.extend(16_u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((samples * 2).to_le_bytes());
        for index in 0..samples {
            let angle = std::f64::consts::TAU * 440.0 * f64::from(index) / f64::from(rate);
            wav.extend(((angle.sin() * volume * 4096.0) as i16).to_le_bytes());
        }
        let source = path.with_extension("source");
        fs::write(&source, wav).unwrap();
        tool.command()
            .arg("-y")
            .arg("-i")
            .arg(&source)
            .args(["-c:a", codec])
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    }
    fn audio_digest(tool: &AudioTools, path: &Path) -> Vec<u8> {
        let output = tool
            .command()
            .arg("-i")
            .arg(path)
            .args(["-map", "0:a", "-f", "s16le", "pipe:1"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.iter().any(|byte| *byte != 0), "Only silence");
        Sha256::digest(output.stdout).to_vec()
    }

    /// What a file manager has noted about a file. With a value it is set first.
    #[cfg(unix)]
    fn note(file: &Path, name: &std::ffi::CStr, value: Option<&str>) -> String {
        use std::os::unix::ffi::OsStrExt;
        let file = std::ffi::CString::new(file.as_os_str().as_bytes()).unwrap();
        let (file, name) = (file.as_ptr(), name.as_ptr());
        // SAFETY: texts and buffers that live through the calls, with their lengths.
        unsafe {
            if let Some(value) = value {
                let (value, length) = (value.as_ptr().cast(), value.len());
                #[cfg(target_os = "macos")]
                let result = libc::setxattr(file, name, value, length, 0, 0);
                #[cfg(not(target_os = "macos"))]
                let result = libc::setxattr(file, name, value, length, 0);
                assert_eq!(result, 0, "{}", std::io::Error::last_os_error());
            }
            let mut read = vec![0_u8; 1000];
            let (buffer, length) = (read.as_mut_ptr().cast(), read.len());
            #[cfg(target_os = "macos")]
            let length = libc::getxattr(file, name, buffer, length, 0, 0);
            #[cfg(not(target_os = "macos"))]
            let length = libc::getxattr(file, name, buffer, length);
            read.truncate(usize::try_from(length).unwrap_or(0));
            String::from_utf8(read).unwrap()
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_song_keeps_what_belongs_to_it_when_tags_are_written() {
        use std::os::unix::fs::{chown, MetadataExt, PermissionsExt};
        let directory = tempfile::tempdir().unwrap();
        let song = directory.path().join("Song.mp3");
        fs::copy(test_sounds::folder().join("tone.mp3"), &song).unwrap();
        fs::set_permissions(&song, fs::Permissions::from_mode(0o640)).unwrap();
        // One of the user's groups that a new file does not get by itself.
        let groups = Command::new("id").arg("-G").output().unwrap().stdout;
        let groups = String::from_utf8(groups).unwrap();
        let group = groups.split_whitespace().last().unwrap().parse().unwrap();
        chown(&song, None, Some(group)).unwrap();
        // Stars, tags and a comment, as KDE's file manager keeps them.
        let notes = [
            (c"user.baloo.rating", "8"),
            (c"user.xdg.tags", "Sommer,Küche"),
            (c"user.xdg.comment", "From the\nconcert"),
        ];
        for (name, value) in notes {
            assert_eq!(note(&song, name, Some(value)), value);
        }
        #[cfg(target_os = "macos")]
        let created = {
            use std::os::macos::fs::FileTimesExt;
            let created = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
            let times = fs::FileTimes::new().set_created(created);
            let file = OpenOptions::new().write(true).open(&song).unwrap();
            file.set_times(times).unwrap();
            created
        };
        let result = GainResult {
            gain: -3.25,
            peak: 0.9,
        };
        write_gain_tags(&song, result, false).unwrap();
        let after = fs::metadata(&song).unwrap();
        assert_eq!(after.permissions().mode() & 0o777, 0o640);
        assert_eq!(after.gid(), group);
        for (name, value) in notes {
            assert_eq!(note(&song, name, None), value, "{name:?}");
        }
        #[cfg(target_os = "macos")]
        assert_eq!(after.created().unwrap(), created);

        let written = fs::read(&song).unwrap();
        fs::set_permissions(&song, fs::Permissions::from_mode(0o440)).unwrap();
        assert!(write_gain_tags(&song, result, true).is_err());
        assert_eq!(fs::read(&song).unwrap(), written, "A locked song stays");
        let files = fs::read_dir(directory.path()).unwrap().count();
        assert_eq!(files, 1, "No copy is left beside it");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_song_locked_in_the_finder_stays_as_it_is_without_a_copy_beside_it() {
        let run = |program: &str, args: &[&str], file: &Path| {
            let status = Command::new(program).args(args).arg(file).status();
            assert!(status.unwrap().success(), "{program} {args:?}");
        };
        for (program, lock, unlock) in [
            ("chflags", &["uchg"][..], "nouchg"),
            ("chflags", &["uappnd"], "nouappnd"),
            ("chmod", &["+a", "everyone deny delete"], "-N"),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let song = directory.path().join("Song.mp3");
            fs::copy(test_sounds::folder().join("tone.mp3"), &song).unwrap();
            let before = fs::read(&song).unwrap();
            run(program, lock, &song);
            let result = GainResult {
                gain: -3.25,
                peak: 0.9,
            };
            let written = write_gain_tags(&song, result, false);
            let locked = fs::remove_file(&song).is_err();
            let files: Vec<PathBuf> = fs::read_dir(directory.path())
                .unwrap()
                .map(|file| file.unwrap().path())
                .collect();
            // Unlocked before anything can fail, so that the folder can go.
            for file in &files {
                run(program, &[unlock], file);
            }
            assert!(written.is_err(), "{lock:?}");
            assert!(locked, "{lock:?}: The song is still locked");
            assert_eq!(files, [song.clone()], "{lock:?}: No copy is left");
            assert_eq!(fs::read(&song).unwrap(), before, "{lock:?}");
        }
    }

    #[test]
    #[ignore = "requires FFmpeg, on Windows the bundled one"]
    fn native_audio_tools_analyze_true_groups_and_export_precise_copies() {
        let tool = runtime();
        let directory = tempfile::tempdir().unwrap();
        let loud = directory.path().join("Über 🎵 loud.wav");
        let quiet = directory.path().join("quiet.wav");
        assert!(tone(&tool, &loud, 4.0, 48_000, "pcm_s16le"));
        assert!(tone(&tool, &quiet, 0.1, 16_000, "pcm_s16le"));
        let original = fs::read(&loud).unwrap();
        let cancel = AtomicBool::new(false);
        let a = tool
            .analyze(&[(loud.clone(), 3.0)], &cancel, |_| {})
            .unwrap();
        let b = tool
            .analyze(&[(quiet.clone(), 3.0)], &cancel, |_| {})
            .unwrap();
        let group = tool
            .analyze(
                &[(loud.clone(), 3.0), (quiet.clone(), 3.0)],
                &cancel,
                |_| {},
            )
            .unwrap();
        assert!(
            (group.gain - (a.gain + b.gain) / 2.0).abs() > 1.0,
            "group analysis must not average dB values: {a:?} {b:?} {group:?}"
        );
        let waveform = tool.waveform(&loud, 3.0).unwrap();
        for part in [
            &waveform.peaks,
            &waveform.level,
            &waveform.low,
            &waveform.middle,
            &waveform.high,
        ] {
            assert_eq!(part.len(), 1000);
            assert!(part
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        }
        assert!(waveform.peaks.iter().any(|v| *v > 0.99));
        let keep = directory.path().join("keep.flac");
        tool.export_selection(&loud, &keep, 0.5, 1.5, false, 3.0, &cancel, |_| {})
            .unwrap();
        assert!(
            (lofty::read_from_path(&keep)
                .unwrap()
                .properties()
                .duration()
                .as_secs_f64()
                - 1.0)
                .abs()
                < 0.002
        );
        let remove = directory.path().join("remove.wav");
        tool.export_selection(&loud, &remove, 0.5, 1.5, true, 3.0, &cancel, |_| {})
            .unwrap();
        assert!(
            (lofty::read_from_path(&remove)
                .unwrap()
                .properties()
                .duration()
                .as_secs_f64()
                - 2.0)
                .abs()
                < 0.002
        );
        let preview = directory.path().join("preview.wav");
        tool.preview_selection(&loud, &preview, 0.5, 1.5, false, 3.0)
            .unwrap();
        assert!(preview.exists());
        assert_eq!(fs::read(&loud).unwrap(), original);
        let destination = directory.path().join("existing.flac");
        fs::write(&destination, b"prior complete output").unwrap();
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            tool.export_selection(&loud, &destination, 0.5, 1.5, false, 3.0, &cancel, |_| {})
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(fs::read(destination).unwrap(), b"prior complete output");
        cancel.store(false, Ordering::Relaxed);
        let result = tool.analyze(&[(loud, 3.0), (quiet, 3.0)], &cancel, |p| {
            if p > 0.05 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(result.unwrap_err().code, "cancelled");
    }

    #[test]
    fn a_tone_is_strongest_in_its_own_part_of_the_waveform() {
        for (frequency, strongest) in [(60.0, 0), (600.0, 1), (3000.0, 2)] {
            let mut split = BandSplit::default();
            let mut sums = [0.0; 3];
            for index in 0..8000 {
                let (low, middle, high) = split
                    .next((std::f64::consts::TAU * frequency * f64::from(index) / 8000.0).sin());
                for (sum, part) in sums.iter_mut().zip([low, middle, high]) {
                    *sum += part * part;
                }
            }
            for (band, sum) in sums.iter().enumerate() {
                assert!(
                    band == strongest || *sum < sums[strongest],
                    "{frequency}: {sums:?}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires FFmpeg, on Windows the bundled one"]
    fn native_audio_tools_read_every_kind_of_song_the_app_offers() {
        let tool = runtime();
        let directory = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        for song in test_sounds::all() {
            let silent = test_sounds::is_silent(&song);
            let gain = tool.analyze(&[(song.clone(), 0.5)], &cancel, |_| {});
            let gain = gain.unwrap_or_else(|error| panic!("{}: {error:?}", song.display()));
            assert_eq!(gain.peak < 0.1, silent, "{}: {gain:?}", song.display());
            let waveform = tool.waveform(&song, 0.5).unwrap();
            assert_eq!(waveform.peaks.iter().all(|peak| *peak == 0.0), silent);
            assert_eq!(waveform.level.iter().all(|level| *level == 0.0), silent);
            let part = directory.path().join("part.wav");
            tool.export_selection(&song, &part, 0.1, 0.3, false, 0.5, &cancel, |_| {})
                .unwrap();
            let length = lofty::read_from_path(&part).unwrap();
            let length = length.properties().duration().as_secs_f64();
            assert!((length - 0.2).abs() < 0.002, "{length}");
            if !silent {
                let sound = tool
                    .command()
                    .arg("-i")
                    .arg(&song)
                    .args(["-ac", "1", "-ar", "44100", "-f", "s16le", "pipe:1"])
                    .output()
                    .unwrap();
                test_sounds::assert_note(&sound.stdout, &song);
            }
        }
    }

    #[test]
    #[ignore = "requires FFmpeg, on Windows the bundled one"]
    fn native_audio_tools_accept_every_kind_of_picture_a_playlist_can_have() {
        let tool = runtime();
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pictures");
        for name in ["small.png", "small.jpg", "lossless.webp", "lossy.webp"] {
            let checked = tool.validate_image(&folder.join(name));
            assert!(checked.is_ok(), "{name}: {checked:?}");
        }
        let directory = tempfile::tempdir().unwrap();
        for ending in ["png", "jpg", "webp"] {
            let fake = directory.path().join(format!("no picture.{ending}"));
            fs::write(&fake, "only words").unwrap();
            assert!(tool.validate_image(&fake).is_err(), "{ending}");
        }
    }

    #[test]
    #[ignore = "requires FFmpeg, on Windows the bundled one"]
    fn native_replaygain_tag_roundtrips_preserve_decoded_audio_for_supported_formats() {
        let tool = runtime();
        let directory = tempfile::tempdir().unwrap();
        for (extension, codec) in [
            ("flac", ""),
            ("mp3", ""),
            ("mp3", "libmp3lame"),
            ("ogg", ""),
            ("m4a", ""),
        ] {
            let path = directory.path().join(format!("Tags – Grüße.{extension}"));
            if codec.is_empty() {
                let sound = test_sounds::folder().join(format!("tone.{extension}"));
                fs::copy(sound, &path).unwrap();
            } else if !tone(&tool, &path, 1.0, 44_100, codec) {
                eprintln!("This FFmpeg cannot write MP3, so only the made-up one is tried");
                continue;
            }
            let before = audio_digest(&tool, &path);
            write_gain_tags(
                &path,
                GainResult {
                    gain: -3.25,
                    peak: 0.92345678,
                },
                false,
            )
            .unwrap();
            write_gain_tags(
                &path,
                GainResult {
                    gain: -1.75,
                    peak: 0.98765432,
                },
                true,
            )
            .unwrap();
            let file = lofty::read_from_path(&path).unwrap();
            let tag = file.primary_tag().unwrap();
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainTrackGain),
                Some("-3.25 dB")
            );
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainAlbumGain),
                Some("-1.75 dB")
            );
            assert_eq!(
                audio_digest(&tool, &path),
                before,
                "metadata rewrite changed decoded audio for {extension}"
            );
        }
    }
}
