//! Starting GNOME Online Accounts, where accounts are added today. Copied from `cosmic-ext-contacts/crates/eds`.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PROGRAM: &str = "gnome-online-accounts-gtk";

const APT_INSTALL: &str = "sudo apt install gnome-online-accounts-gtk";
const DNF_INSTALL: &str = "sudo dnf install gnome-online-accounts-gtk";

fn find_in(path: &OsStr, program: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|d| d.join(program))
        .find(|p| is_executable(p))
}

fn is_executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn search_path() -> OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

/// The command that installs the accounts tool, shown to the user and never run.
pub fn accounts_install_command() -> &'static str {
    install_command_in(&search_path())
}

/// apt wherever it is, since Debian can have dnf beside it; dnf where there is only that.
fn install_command_in(path: &OsStr) -> &'static str {
    let has = |program| find_in(path, program).is_some();
    if has("dnf") && !has("apt") {
        DNF_INSTALL
    } else {
        APT_INSTALL
    }
}

/// Whether `program` is on the PATH.
pub fn program_installed(program: &str) -> bool {
    find_in(&search_path(), program).is_some()
}

/// Whether `gnome-online-accounts-gtk` is on the PATH.
pub fn online_accounts_installed() -> bool {
    installed_in(&search_path())
}

/// Starts it. The program runs on its own; this returns once it has been launched.
pub fn open_online_accounts() -> io::Result<()> {
    open_in(&search_path())
}

pub(crate) fn installed_in(path: &OsStr) -> bool {
    find_in(path, PROGRAM).is_some()
}

pub(crate) fn open_in(path: &OsStr) -> io::Result<()> {
    let program = find_in(path, PROGRAM).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "gnome-online-accounts-gtk is not installed",
        )
    })?;
    let mut child = Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reaping it avoids a zombie when the app keeps running.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A folder with a stand-in program. The runnable one is a link to a file in the repository: a program a test
    /// wrote itself can fail to start with "Text file busy" while another thread is starting a process.
    fn fake_dir(tag: &str, executable: bool) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("eds-goa-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let program = dir.join(PROGRAM);
        if executable {
            let stand_in = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/fake-accounts.sh");
            std::os::unix::fs::symlink(stand_in, &program).unwrap();
        } else {
            fs::write(&program, "").unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let marker = dir.join("started");
        (dir, marker)
    }

    #[test]
    fn the_install_command_names_the_package_tool_of_the_system() {
        let cases: [(&[&str], &str); 5] = [
            (&["apt"], "sudo apt install gnome-online-accounts-gtk"),
            (&["dnf"], "sudo dnf install gnome-online-accounts-gtk"),
            // Debian can have dnf installed beside apt.
            (
                &["apt", "dnf"],
                "sudo apt install gnome-online-accounts-gtk",
            ),
            (&[], "sudo apt install gnome-online-accounts-gtk"),
            (&["dnf5"], "sudo apt install gnome-online-accounts-gtk"),
        ];
        for (i, (tools, command)) in cases.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("eds-pm-{i}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            for tool in *tools {
                fs::write(dir.join(tool), "").unwrap();
                fs::set_permissions(dir.join(tool), fs::Permissions::from_mode(0o755)).unwrap();
            }
            assert_eq!(install_command_in(dir.as_os_str()), *command, "{tools:?}");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_missing_program_is_not_installed_and_does_not_start() {
        let empty = std::env::temp_dir().join("eds-goa-empty-nothing");
        assert!(!installed_in(empty.as_os_str()));
        assert_eq!(
            open_in(empty.as_os_str()).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn a_program_on_the_path_is_found_and_started() {
        let (dir, marker) = fake_dir("run", true);
        assert!(installed_in(dir.as_os_str()));
        open_in(dir.as_os_str()).unwrap();
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(marker.exists(), "the fake program did not run");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_is_not_executable_does_not_count() {
        let (dir, _) = fake_dir("noexec", false);
        assert!(!installed_in(dir.as_os_str()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_first_directory_on_the_path_wins() {
        let (a, marker_a) = fake_dir("first", true);
        let (b, marker_b) = fake_dir("second", true);
        let path = std::env::join_paths([&a, &b]).unwrap();
        open_in(&path).unwrap();
        for _ in 0..100 {
            if marker_a.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(marker_a.exists());
        assert!(!marker_b.exists());
        fs::remove_dir_all(a).unwrap();
        fs::remove_dir_all(b).unwrap();
    }
}
