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
    Some(space_from_statvfs(&fs))
}

// statvfs field widths vary by target (u32 on macOS, u64 on 64-bit Linux).
#[allow(clippy::unnecessary_cast)]
fn space_from_statvfs(fs: &libc::statvfs) -> Space {
    let block = match fs.f_frsize {
        0 => fs.f_bsize as u64,
        n => n as u64,
    };
    // Used is what the files take, as df counts it; free leaves out any blocks kept for root.
    Space {
        total: (fs.f_blocks as u64).saturating_mul(block),
        used: (fs.f_blocks as u64)
            .saturating_sub(fs.f_bfree as u64)
            .saturating_mul(block),
        free: (fs.f_bavail as u64).saturating_mul(block),
    }
}

pub fn free_bytes(dir: &Path) -> Option<u64> {
    space(dir).map(|s| s.free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_frsize_falls_back_to_bsize() {
        let mut fs: libc::statvfs = unsafe { std::mem::zeroed() };
        fs.f_frsize = 0;
        fs.f_bsize = 4096;
        fs.f_blocks = 100;
        fs.f_bfree = 40;
        fs.f_bavail = 30;
        assert_eq!(
            space_from_statvfs(&fs),
            Space {
                total: 409_600,
                used: 245_760,
                free: 122_880,
            }
        );
    }

    #[test]
    fn huge_block_counts_saturate_instead_of_overflowing() {
        let mut fs: libc::statvfs = unsafe { std::mem::zeroed() };
        fs.f_frsize = 4096;
        fs.f_blocks = libc::fsblkcnt_t::MAX;
        fs.f_bfree = 0;
        fs.f_bavail = libc::fsblkcnt_t::MAX;
        let s = space_from_statvfs(&fs);
        assert_eq!(s.total, u64::MAX);
        assert_eq!(s.used, u64::MAX);
        assert_eq!(s.free, u64::MAX);
    }
}
