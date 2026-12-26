//! shelf's OS image, and the way onto it from BaseOS. An image at the card's root is known by
//! the bytes it starts with and never by its name, so it can be called anything.
//!
//! What is here ships before the OS does and cannot be changed on a card that never updates
//! again, so it knows nothing of how that OS is laid out. It checks that the image is whole, is
//! signed and is for this handheld, and hands over to the migrator the image carries, which
//! does the rest. Numbers are little-endian:
//!
//!   0   8   magic      89 "SHELF" 0d 0a
//!   8   4   format     1; an image with any other is left alone, for a later unslot to read
//!   12  4   length     of the manifest
//!   16  64  signature  ed25519, over bytes 0..16 and then the manifest
//!   80      manifest   key=value lines; ones not known here are ignored:
//!                        version=1.0.0
//!                        targets=rg35xxsp rg40xxv        BASEOS_TARGET, separated by spaces
//!                        migrate-size=, migrate-sha256=
//!                        payload-size=, payload-sha256=
//!           migrator   an executable, up to 16 MiB
//!           payload    whatever the migrator makes of it, up to the end of the file
//!
//! The migrator is run by System/launch_frontend.sh, in the launcher's place and as root, as
//!
//!   migrate IMAGE PAYLOAD-OFFSET PAYLOAD-SIZE CARD-ROOT
//!
//! from RAM, with nothing of slot's left holding the card open. It is to check the battery, draw
//! its progress, write the OS, take the image off the card and restart. If it exits instead,
//! BaseOS starts the launcher again and unslot comes up as usual; it is run again next boot,
//! `TRIES` times in all. To wait without using those up, as on a low battery, it removes
//! CARD-ROOT/.unslot-update/os-tries.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const MAGIC: [u8; 8] = *b"\x89SHELF\r\n";
const FORMAT: u32 = 1;
const HEADER: u64 = 80;
const MANIFEST_MAX: u32 = 65_536;
const MIGRATE_MAX: u64 = 16 << 20;
const TRIES: u32 = 3;

/// An image that checked out, with its migrator written out ready to run.
#[derive(Debug, PartialEq, Eq)]
pub struct Ready {
    pub image: PathBuf,
    pub payload_at: u64,
    pub payload_size: u64,
}

struct Image {
    path: PathBuf,
    version: String,
    migrate_at: u64,
    migrate_size: u64,
    migrate_sha: String,
    payload_size: u64,
    payload_sha: String,
}

/// The newest image for `target` at the card's `root`, its migrator written to `migrate`. One
/// that is damaged, or whose migrator has been run `TRIES` times, is renamed to end in .bad,
/// which is the one ending passed over.
pub fn prepare(root: &Path, migrate: &Path, target: &str, key: &[u8; 32]) -> Option<Ready> {
    let image = find(root, target, key)?;
    let tries = root.join(".unslot-update/os-tries");
    let tried = std::fs::read_to_string(&tries)
        .ok()
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(0);
    let ready = if tried >= TRIES {
        Err(format!("did not install in {TRIES} tries"))
    } else {
        check(&image, migrate)
    };
    match ready {
        Ok(ready) => {
            // Without a count there is no end to the tries, so it is not run.
            if let Err(e) = count(&tries, tried + 1) {
                eprintln!("{}: {e}", image.path.display());
                return None;
            }
            eprintln!("{}: starting shelf {}", image.path.display(), image.version);
            Some(ready)
        }
        Err(e) => {
            eprintln!("{}: {e}; left as .bad", image.path.display());
            let mut bad = image.path.clone().into_os_string();
            bad.push(".bad");
            let _ = std::fs::rename(&image.path, bad);
            let _ = std::fs::remove_file(&tries);
            None
        }
    }
}

fn count(tries: &Path, n: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(tries.parent().unwrap_or(tries))?;
    let mut file = File::create(tries)?;
    writeln!(file, "{n}")?;
    file.sync_all()
}

fn find(root: &Path, target: &str, key: &[u8; 32]) -> Option<Image> {
    let mut best: Option<Image> = None;
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Hidden files are half-synced ones, or a Mac's.
        if name.starts_with('.')
            || name.ends_with(".bad")
            || !entry.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        match read_header(&entry.path(), target, key) {
            Ok(Some(image)) => {
                if best
                    .as_ref()
                    .is_none_or(|b| crate::update::newer(&image.version, &b.version))
                {
                    best = Some(image);
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("{name}: {e}; left alone"),
        }
    }
    best
}

/// `None` for a file that is not an image at all.
fn read_header(path: &Path, target: &str, key: &[u8; 32]) -> Result<Option<Image>, String> {
    let io = |e: std::io::Error| e.to_string();
    let mut file = File::open(path).map_err(io)?;
    let mut magic = [0; 8];
    if file.read_exact(&mut magic).is_err() || magic != MAGIC {
        return Ok(None);
    }
    let mut rest = [0; HEADER as usize - 8];
    file.read_exact(&mut rest).map_err(io)?;
    let word = |at: usize| u32::from_le_bytes([rest[at], rest[at + 1], rest[at + 2], rest[at + 3]]);
    let (format, length) = (word(0), word(4));
    if format != FORMAT {
        return Err(format!("shelf image format {format} needs a newer unslot"));
    }
    if length > MANIFEST_MAX {
        return Err("the shelf image's manifest is too large".into());
    }
    let mut signed = magic.to_vec();
    signed.extend_from_slice(&rest[..8]);
    let start = signed.len();
    signed.resize(start + length as usize, 0);
    file.read_exact(&mut signed[start..]).map_err(io)?;
    let sig: String = rest[8..].iter().map(|b| format!("{b:02x}")).collect();
    crate::pak::verify("the shelf image", &signed, &sig, key)?;

    let manifest = std::str::from_utf8(&signed[start..]).map_err(|e| e.to_string())?;
    let field = |key: &str| {
        crate::baseos::lookup(manifest, key).ok_or(format!("the shelf image has no {key}"))
    };
    let size = |key: &str| {
        field(key)?
            .parse::<u64>()
            .map_err(|_| format!("the shelf image's {key} is not a number"))
    };
    let image = Image {
        path: path.to_path_buf(),
        version: field("version")?,
        migrate_at: HEADER + u64::from(length),
        migrate_size: size("migrate-size")?,
        migrate_sha: field("migrate-sha256")?,
        payload_size: size("payload-size")?,
        payload_sha: field("payload-sha256")?,
    };
    if !field("targets")?
        .split_whitespace()
        .any(|t| t.eq_ignore_ascii_case(target))
    {
        return Err(format!("shelf {} is not for the {target}", image.version));
    }
    if image.migrate_size > MIGRATE_MAX {
        return Err("the shelf image's migrator is too large".into());
    }
    let whole = (image.migrate_at + image.migrate_size).checked_add(image.payload_size);
    if whole != Some(file.metadata().map_err(io)?.len()) {
        return Err(format!("shelf {} is not all there", image.version));
    }
    Ok(Some(image))
}

fn check(image: &Image, migrate: &Path) -> Result<Ready, String> {
    use std::os::unix::fs::PermissionsExt;
    let io = |e: std::io::Error| e.to_string();
    let mut file = File::open(&image.path).map_err(io)?;
    file.seek(SeekFrom::Start(image.migrate_at)).map_err(io)?;
    let mut out = File::create(migrate).map_err(io)?;
    let checked =
        copy(&mut file, image.migrate_size, &image.migrate_sha, &mut out).and_then(|()| {
            copy(
                &mut file,
                image.payload_size,
                &image.payload_sha,
                &mut std::io::sink(),
            )
        });
    drop(out);
    if let Err(e) = checked {
        let _ = std::fs::remove_file(migrate);
        return Err(e);
    }
    std::fs::set_permissions(migrate, std::fs::Permissions::from_mode(0o755)).map_err(io)?;
    Ok(Ready {
        image: image.path.clone(),
        payload_at: image.migrate_at + image.migrate_size,
        payload_size: image.payload_size,
    })
}

fn copy(from: &mut File, size: u64, sha: &str, to: &mut impl Write) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 65_536];
    let mut left = size;
    while left != 0 {
        let count = left.min(buffer.len() as u64) as usize;
        from.read_exact(&mut buffer[..count])
            .and_then(|()| to.write_all(&buffer[..count]))
            .map_err(|e| e.to_string())?;
        hash.update(&buffer[..count]);
        left -= count as u64;
    }
    if !hex(&hash.finalize()).eq_ignore_ascii_case(sha) {
        return Err("the shelf image is damaged".into());
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An image made of its parts and signed by the key `seed` is the secret half of.
pub fn build(
    version: &str,
    targets: &str,
    migrate: &[u8],
    payload: &[u8],
    seed: [u8; 32],
) -> Vec<u8> {
    use ed25519_dalek::{Signer, SigningKey};
    let manifest = format!(
        "version={version}\ntargets={targets}\nmigrate-size={}\nmigrate-sha256={}\n\
         payload-size={}\npayload-sha256={}\n",
        migrate.len(),
        hex(&Sha256::digest(migrate)),
        payload.len(),
        hex(&Sha256::digest(payload)),
    );
    let mut signed = MAGIC.to_vec();
    signed.extend_from_slice(&FORMAT.to_le_bytes());
    signed.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
    signed.extend_from_slice(manifest.as_bytes());
    let sig = SigningKey::from_bytes(&seed).sign(&signed).to_bytes();
    [&signed[..16], &sig, &signed[16..], migrate, payload].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::build::{test_key, TEST_SEED};

    const MIGRATE: &[u8] = b"#!/bin/sh\necho moved\n";

    fn image(version: &str) -> Vec<u8> {
        build(
            version,
            "rg35xxsp rg40xxv",
            MIGRATE,
            &[7; 200_000],
            TEST_SEED,
        )
    }

    struct Card(tempfile::TempDir);

    impl Card {
        fn with(files: &[(&str, &[u8])]) -> Card {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join("root")).unwrap();
            for (name, bytes) in files {
                std::fs::write(dir.path().join("root").join(name), bytes).unwrap();
            }
            Card(dir)
        }
        fn root(&self) -> PathBuf {
            self.0.path().join("root")
        }
        fn migrate(&self) -> PathBuf {
            self.0.path().join("migrate")
        }
        fn prepare(&self) -> Option<Ready> {
            prepare(&self.root(), &self.migrate(), "rg40xxv", &test_key())
        }
        fn has(&self, name: &str) -> bool {
            self.root().join(name).exists()
        }
    }

    #[test]
    fn an_image_is_known_by_its_header_whatever_it_is_called() {
        for name in ["shelf.img", "update", "Holiday photo.jpg", "x.bosupd"] {
            let bytes = image("1.0.0");
            let card = Card::with(&[(name, &bytes), ("notes.txt", b"hi"), ("empty", b"")]);
            let ready = card.prepare().unwrap();
            assert_eq!(ready.image, card.root().join(name));
            assert_eq!(std::fs::read(card.migrate()).unwrap(), MIGRATE);
            assert_eq!(&bytes[ready.payload_at as usize..], &[7; 200_000]);
            assert_eq!(ready.payload_size, 200_000);
        }
        assert!(Card::with(&[("shelf.img", b"not one")]).prepare().is_none());
    }

    #[test]
    fn the_newest_image_is_picked() {
        let (old, new) = (image("1.9.0"), image("1.10.0"));
        let card = Card::with(&[("a", &old), ("b", &new), ("c", &old)]);
        assert_eq!(card.prepare().unwrap().image, card.root().join("b"));
    }

    #[test]
    fn an_image_that_is_not_ours_to_run_is_left_alone() {
        let good = image("1.0.0");
        let mut future = good.clone();
        future[8] = 2;
        let mut huge = good.clone();
        huge[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut tampered = good.clone();
        tampered[80 + "version=".len()] = b'9';
        let unsigned = build("1.0.0", "rg40xxv", MIGRATE, b"os", [9; 32]);
        let other = build("1.0.0", "rgcubexx rg40xxvs", MIGRATE, b"os", TEST_SEED);
        let longer = [good.as_slice(), b"x"].concat();
        let cases: [&[u8]; 9] = [
            &future,
            &huge,
            &tampered,
            &unsigned,
            &other,
            &longer,
            &good[..good.len() - 1],
            &good[..100],
            &good[..9],
        ];
        for (i, bytes) in cases.iter().enumerate() {
            let card = Card::with(&[("os", bytes)]);
            assert!(card.prepare().is_none(), "case {i}");
            assert!(card.has("os"), "case {i}");
            assert!(!card.migrate().exists(), "case {i}");
        }
        let card = Card::with(&[(".syncthing.os.tmp", &good), ("os.bad", &good)]);
        assert!(card.prepare().is_none());
    }

    #[test]
    fn a_damaged_image_is_set_aside_before_anything_runs() {
        let good = image("1.0.0");
        let migrate_at = good.len() - 200_000 - MIGRATE.len();
        for at in [migrate_at, good.len() - 1] {
            let mut bytes = good.clone();
            bytes[at] ^= 1;
            let card = Card::with(&[("os", &bytes)]);
            assert!(card.prepare().is_none());
            assert!(!card.migrate().exists());
            assert!(card.has("os.bad") && !card.has("os"));
        }
    }

    #[test]
    fn a_migrator_that_never_finishes_is_not_run_for_ever() {
        let card = Card::with(&[("os", &image("1.0.0"))]);
        for _ in 0..TRIES {
            assert!(card.prepare().is_some());
        }
        assert!(card.prepare().is_none());
        assert!(card.has("os.bad"));
        // The next image starts its own count.
        std::fs::write(card.root().join("os2"), image("1.0.1")).unwrap();
        assert!(card.prepare().is_some());
    }
}
