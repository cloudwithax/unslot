//! How much room a filesystem has, as `statvfs` reports it.

use std::path::Path;

/// The filesystem's size, what is used of it, and what is left to write, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Space {
    pub total: u64,
    pub used: u64,
    pub free: u64,
}

pub fn space(dir: &Path) -> Option<Space> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut fs: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut fs) } != 0 {
        return None;
    }
    let block = fs.f_frsize as u64;
    // Used is what the files take, as df counts it; free leaves out any blocks kept for root.
    Some(Space {
        total: fs.f_blocks as u64 * block,
        used: (fs.f_blocks as u64).saturating_sub(fs.f_bfree as u64) * block,
        free: fs.f_bavail as u64 * block,
    })
}

pub fn free_bytes(dir: &Path) -> Option<u64> {
    space(dir).map(|s| s.free)
}
