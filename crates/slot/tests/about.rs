use slot::about::{device, os, version};
use slot::disk;

fn some(s: &str) -> Option<String> {
    Some(s.into())
}

#[test]
fn the_device_is_baseos_model_and_the_chip() {
    assert_eq!(
        device(some("Anbernic RG34XX"), some("rg34xx"), "h700"),
        "Anbernic RG34XX \u{b7} H700"
    );
    assert_eq!(
        device(some("Trimui Brick Pro"), some("brickpro"), "a133p"),
        "Trimui Brick Pro \u{b7} A133P"
    );
}

#[test]
fn a_release_file_with_no_model_names_the_target_readably() {
    assert_eq!(
        device(None, some("rgcubexx"), "h700"),
        "Anbernic RG CubeXX \u{b7} H700"
    );
    assert_eq!(
        device(some("  "), some("rgsp"), "h700"),
        "Anbernic RG34XX SP \u{b7} H700"
    );
    assert_eq!(device(None, some("rg99xx"), "h700"), "RG99XX \u{b7} H700");
    assert_eq!(device(None, some(""), "h700"), "H700");
    assert_eq!(device(None, some("   "), "h700"), "H700");
    assert_eq!(device(some("  "), some("  "), "h700"), "H700");
    assert_eq!(device(None, None, "h700"), "H700");
}

#[test]
fn the_os_is_baseos_or_trimuis_firmware_and_the_kernel() {
    assert_eq!(
        os("h700", some("1.3.0"), None, some("4.9.170")),
        "BaseOS 1.3.0 \u{b7} Linux 4.9.170"
    );
    assert_eq!(
        os("a133p", None, some("1.1.1"), some("4.9.191")),
        "TrimUI 1.1.1 \u{b7} Linux 4.9.191"
    );
    assert_eq!(
        os("a133p", None, None, some("4.9.191")),
        "TrimUI stock \u{b7} Linux 4.9.191"
    );
    assert_eq!(os("h700", None, None, some("6.1.0")), "Linux 6.1.0");
    assert_eq!(os("h700", None, None, None), "Unknown");
}

#[test]
fn the_version_is_the_installed_release_else_the_build() {
    let card = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(card.path().join("System")).unwrap();
    assert!(version(Some(card.path())).starts_with('v'));
    std::fs::write(card.path().join("System/version"), "v1.4.0\n").unwrap();
    assert_eq!(version(Some(card.path())), "v1.4.0");
}

#[test]
fn a_folders_space_adds_up() {
    let dir = tempfile::tempdir().unwrap();
    let space = disk::space(dir.path()).expect("statvfs on a temporary folder");
    assert!(space.total > 0);
    assert!(space.used <= space.total);
    assert!(space.free <= space.total);
    assert_eq!(disk::space(&dir.path().join("not there")), None);
}
