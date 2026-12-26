mod host;
#[cfg(windows)]
mod media_controls;
pub fn run() {
    host::run();
}
