//! What Rust's copy of a file leaves behind on Linux: its group, its access list
//! and what file managers note about it, such as stars, tags and comments.

use std::{
    ffi::{c_void, CStr, CString},
    fs,
    io::{Error, Result},
    os::unix::{
        ffi::OsStrExt,
        fs::{chown, MetadataExt},
    },
    path::Path,
};

/// Gives the copy of a song what belongs to the song. Both are on the same disk.
pub fn carry_over(song: &Path, copy: &Path) -> Result<()> {
    // Only a member of the group can pass it on. Anyone else's copy keeps theirs.
    let _ = chown(copy, None, Some(fs::metadata(song)?.gid()));
    let song = CString::new(song.as_os_str().as_bytes())?;
    let copy = CString::new(copy.as_os_str().as_bytes())?;
    // SAFETY: a text and a buffer with its length, which live through the call.
    let names = read(|buffer, size| unsafe { libc::listxattr(song.as_ptr(), buffer.cast(), size) });
    let names = match names {
        // Some disks keep no notes, so there is nothing to carry over.
        Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => return Ok(()),
        names => names?,
    };
    for name in names.split_inclusive(|byte| *byte == 0) {
        // The system gives every file the others itself.
        if !name.starts_with(b"user.") && name != b"system.posix_acl_access\0" {
            continue;
        }
        let name = CStr::from_bytes_with_nul(name).map_err(Error::other)?;
        // SAFETY: as above, with a second text.
        let value = read(|buffer, size| unsafe {
            libc::getxattr(song.as_ptr(), name.as_ptr(), buffer, size)
        })?;
        let (start, length) = (value.as_ptr().cast(), value.len());
        // SAFETY: two texts and a value with its length, which live through the call.
        if unsafe { libc::setxattr(copy.as_ptr(), name.as_ptr(), start, length, 0) } != 0 {
            return Err(Error::last_os_error());
        }
    }
    Ok(())
}

fn read(call: impl Fn(*mut c_void, usize) -> isize) -> Result<Vec<u8>> {
    // Linux allows no more for a value, nor for all names of a file together.
    let mut buffer = vec![0; 65_536];
    let length = call(buffer.as_mut_ptr().cast(), buffer.len());
    let length = usize::try_from(length).map_err(|_| Error::last_os_error())?;
    buffer.truncate(length);
    Ok(buffer)
}
