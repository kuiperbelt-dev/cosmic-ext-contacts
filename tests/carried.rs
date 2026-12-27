//! The first start under the new ID, as the program does it, in a made-up home.

use std::fs;
use std::path::Path;
use std::process::Command;

const OLD: &str = "io.github.prestonbrown.cosmic_ext_contacts";
const NEW: &str = "dev.kuiperbelt.Contacts";

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// An argument the program does not know: it starts, takes over and ends, with no window and no bus.
fn start(home: &Path) {
    let status = Command::new(env!("CARGO_BIN_EXE_cosmic-ext-contacts"))
        .arg("frobnicate")
        .env_clear()
        .env("HOME", home)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}

#[test]
fn the_first_start_takes_the_settings_and_the_default_app_along() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join(".config");
    put(&config.join(format!("cosmic/{OLD}/v1/sort_by")), "First");
    put(
        &config.join("mimeapps.list"),
        &format!("[Default Applications]\ntext/vcard={OLD}.desktop\n"),
    );
    start(home.path());
    for id in [OLD, NEW] {
        assert_eq!(
            read(&config.join(format!("cosmic/{id}/v1/sort_by"))),
            "First",
            "{id}"
        );
    }
    assert_eq!(
        read(&config.join("mimeapps.list")),
        "[Default Applications]\ntext/vcard=dev.kuiperbelt.Contacts.desktop\n"
    );
}
