//! Makes a shelf OS image, laid out as slot's os_image.rs says, signed with the release key as
//! make_pak does.
//!
//!     UNSLOT_PAK_KEY=... cargo run -p slot --no-default-features --example make_os_image -- \
//!         1.0.0 "rg35xxsp rg40xxv" migrate payload OUT

use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("make_os_image: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [version, targets, migrate, payload, out] = args.as_slice() else {
        return Err("needs VERSION TARGETS MIGRATE PAYLOAD OUT, with UNSLOT_PAK_KEY set".into());
    };
    let seed = std::env::var("UNSLOT_PAK_KEY").unwrap_or_default();
    let seed: [u8; 32] = (0..seed.trim().len())
        .step_by(2)
        .map(|i| u8::from_str_radix(seed.trim().get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()
        .and_then(|b| b.try_into().ok())
        .ok_or("UNSLOT_PAK_KEY is not a 32-byte seed in hex")?;
    if slot::pak::build::public_key(seed) != slot::pak::RELEASE_KEY {
        return Err("UNSLOT_PAK_KEY is not the key unslot checks images against".into());
    }
    let read = |path: &String| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let image = slot::os_image::build(version, targets, &read(migrate)?, &read(payload)?, seed);
    std::fs::write(out, image).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: shelf {version} for {targets}");
    Ok(())
}
