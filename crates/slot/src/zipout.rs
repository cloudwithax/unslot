//! Writing a zip as it goes out, for a backup too big to hold in memory: every file is stored
//! as it is read, its size and checksum following it, and the list of what is in the zip comes
//! last. Offsets and counts past what a plain zip can say are written the ZIP64 way, so the zip
//! stays whole however much the card holds; one file is still held under 4 GiB.

use std::io::{self, Read, Write};

const LOCAL: u32 = 0x0403_4b50;
const DESCRIPTOR: u32 = 0x0807_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END64: u32 = 0x0606_4b50;
const LOCATOR64: u32 = 0x0706_4b50;
/// Sizes follow the data, and names are UTF-8.
const FLAGS: u16 = 0x0008 | 0x0800;
/// Where a field is too small for the number, it is this and the real one is in the extra.
const BIG: u64 = 0xffff_ffff;

struct Entry {
    name: String,
    crc: u32,
    size: u32,
    offset: u64,
    dos: (u16, u16),
}

pub struct ZipWriter<W: Write> {
    out: W,
    pos: u64,
    entries: Vec<Entry>,
}

impl<W: Write> ZipWriter<W> {
    pub fn new(out: W) -> Self {
        ZipWriter {
            out,
            pos: 0,
            entries: Vec::new(),
        }
    }

    /// Adds `name`, a path from the zip's root with `/` between its parts, holding all that
    /// `data` gives. `mtime` is seconds since 1970.
    pub fn add_reader(&mut self, name: &str, mtime: i64, data: &mut impl Read) -> io::Result<()> {
        if !safe_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{name} would land outside the zip"),
            ));
        }
        let dos = dos_time(mtime);
        let offset = self.pos;
        let mut head = Vec::with_capacity(30 + name.len());
        head.extend_from_slice(&LOCAL.to_le_bytes());
        head.extend_from_slice(&20u16.to_le_bytes());
        head.extend_from_slice(&FLAGS.to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(&dos.0.to_le_bytes());
        head.extend_from_slice(&dos.1.to_le_bytes());
        head.extend_from_slice(&[0; 12]);
        head.extend_from_slice(&(name.len() as u16).to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(name.as_bytes());
        self.put(&head)?;

        let mut crc = crc32fast::Hasher::new();
        let mut size = 0u64;
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let n = match data.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            size += n as u64;
            if size >= BIG {
                return Err(io::Error::other(format!("{name} is too big for a zip")));
            }
            crc.update(&buf[..n]);
            self.put(&buf[..n])?;
        }
        let (crc, size) = (crc.finalize(), size as u32);
        let mut tail = Vec::with_capacity(16);
        tail.extend_from_slice(&DESCRIPTOR.to_le_bytes());
        tail.extend_from_slice(&crc.to_le_bytes());
        tail.extend_from_slice(&size.to_le_bytes());
        tail.extend_from_slice(&size.to_le_bytes());
        self.put(&tail)?;
        self.entries.push(Entry {
            name: name.into(),
            crc,
            size,
            offset,
            dos,
        });
        Ok(())
    }

    pub fn add_bytes(&mut self, name: &str, mtime: i64, bytes: &[u8]) -> io::Result<()> {
        self.add_reader(name, mtime, &mut &bytes[..])
    }

    /// Writes the list of what is in the zip, and hands the writer back.
    pub fn finish(mut self) -> io::Result<W> {
        let start = self.pos;
        let entries = std::mem::take(&mut self.entries);
        for e in &entries {
            let far = e.offset >= BIG;
            let mut c = Vec::with_capacity(46 + e.name.len() + 12);
            c.extend_from_slice(&CENTRAL.to_le_bytes());
            // Made on Unix by 2.0; 4.5 is what a ZIP64 offset needs to read.
            c.extend_from_slice(&0x0314u16.to_le_bytes());
            c.extend_from_slice(&(if far { 45u16 } else { 20 }).to_le_bytes());
            c.extend_from_slice(&FLAGS.to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes());
            c.extend_from_slice(&e.dos.0.to_le_bytes());
            c.extend_from_slice(&e.dos.1.to_le_bytes());
            c.extend_from_slice(&e.crc.to_le_bytes());
            c.extend_from_slice(&e.size.to_le_bytes());
            c.extend_from_slice(&e.size.to_le_bytes());
            c.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            c.extend_from_slice(&(if far { 12u16 } else { 0 }).to_le_bytes());
            c.extend_from_slice(&[0; 6]);
            c.extend_from_slice(&(0o100644u32 << 16).to_le_bytes());
            c.extend_from_slice(&(if far { BIG as u32 } else { e.offset as u32 }).to_le_bytes());
            c.extend_from_slice(e.name.as_bytes());
            if far {
                c.extend_from_slice(&1u16.to_le_bytes());
                c.extend_from_slice(&8u16.to_le_bytes());
                c.extend_from_slice(&e.offset.to_le_bytes());
            }
            self.put(&c)?;
        }
        let (count, len) = (entries.len() as u64, self.pos - start);
        if start >= BIG || count >= 0xffff {
            let at = self.pos;
            let mut z = Vec::with_capacity(76);
            z.extend_from_slice(&END64.to_le_bytes());
            z.extend_from_slice(&44u64.to_le_bytes());
            z.extend_from_slice(&0x0314u16.to_le_bytes());
            z.extend_from_slice(&45u16.to_le_bytes());
            z.extend_from_slice(&[0; 8]);
            z.extend_from_slice(&count.to_le_bytes());
            z.extend_from_slice(&count.to_le_bytes());
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&start.to_le_bytes());
            z.extend_from_slice(&LOCATOR64.to_le_bytes());
            z.extend_from_slice(&0u32.to_le_bytes());
            z.extend_from_slice(&at.to_le_bytes());
            z.extend_from_slice(&1u32.to_le_bytes());
            self.put(&z)?;
        }
        let mut end = Vec::with_capacity(22);
        end.extend_from_slice(&END.to_le_bytes());
        end.extend_from_slice(&[0; 4]);
        let few = count.min(0xffff) as u16;
        end.extend_from_slice(&few.to_le_bytes());
        end.extend_from_slice(&few.to_le_bytes());
        end.extend_from_slice(&(len.min(BIG) as u32).to_le_bytes());
        end.extend_from_slice(&(start.min(BIG) as u32).to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        self.put(&end)?;
        self.out.flush()?;
        Ok(self.out)
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out.write_all(bytes)?;
        self.pos += bytes.len() as u64;
        Ok(())
    }
}

/// Whether a name stays inside the zip: relative, with no `..` and no empty or `\` part.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && name.len() <= u16::MAX as usize
        && name
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// The time and date words zip keeps, from seconds since 1970 (UTC), clamped to 1980..2107.
fn dos_time(secs: i64) -> (u16, u16) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Days since 1970 to a calendar date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    if !(1980..=2107).contains(&y) {
        return (0, 0x21);
    }
    let time = ((rem / 3600) << 11) | ((rem / 60 % 60) << 5) | (rem % 60 / 2);
    let date = ((y - 1980) << 9) | (m << 5) | d;
    (time as u16, date as u16)
}
