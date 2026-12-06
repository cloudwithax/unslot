use slot::unzip;
use slot::zipout::{safe_name, ZipWriter};

#[test]
fn a_zip_written_reads_back_whole() {
    let mut zip = ZipWriter::new(Vec::new());
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    zip.add_bytes("Saves/GBA/Emerald.srm", 1_700_000_000, b"save")
        .unwrap();
    zip.add_reader("States/big.state", 1_700_000_000, &mut &big[..])
        .unwrap();
    zip.add_bytes("Config/empty", 0, b"").unwrap();
    let bytes = zip.finish().unwrap();

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("out.zip");
    std::fs::write(&file, &bytes).unwrap();
    let dest = dir.path().join("x");
    assert_eq!(unzip::extract(&file, &dest, "").unwrap(), 3);
    assert_eq!(
        std::fs::read(dest.join("Saves/GBA/Emerald.srm")).unwrap(),
        b"save"
    );
    assert_eq!(std::fs::read(dest.join("States/big.state")).unwrap(), big);
    assert_eq!(std::fs::read(dest.join("Config/empty")).unwrap(), b"");
}

#[test]
fn a_real_unzip_agrees_when_the_machine_has_one() {
    let mut zip = ZipWriter::new(Vec::new());
    zip.add_bytes("a/b.txt", 1_700_000_000, b"hello").unwrap();
    let bytes = zip.finish().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("out.zip");
    std::fs::write(&file, &bytes).unwrap();
    // Checks the checksum and sizes after the data, which our own reader does not.
    match std::process::Command::new("unzip")
        .arg("-tq")
        .arg(&file)
        .output()
    {
        Ok(o) => assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout)),
        Err(_) => eprintln!("no unzip here; skipped"),
    }
}

#[test]
fn names_that_climb_out_of_the_zip_are_refused() {
    for bad in [
        "../x",
        "a/../x",
        "/etc/passwd",
        "a//b",
        "a\\b",
        "",
        "./a",
        "a/",
    ] {
        assert!(!safe_name(bad), "{bad:?}");
        let mut zip = ZipWriter::new(Vec::new());
        assert!(zip.add_bytes(bad, 0, b"x").is_err(), "{bad:?}");
    }
    assert!(safe_name("Saves/GBA/a b.srm"));
}

#[test]
fn an_empty_zip_is_just_an_end() {
    let bytes = ZipWriter::new(Vec::new()).finish().unwrap();
    assert_eq!(bytes.len(), 22);
    assert_eq!(&bytes[..4], b"PK\x05\x06");
}
