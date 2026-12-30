#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;
mod carried;

use cosmic::iced::Size;
use cosmic_ext_contacts::app::{App, Cli, DEFAULT_SIZE};
use cosmic_ext_contacts::{guard, leave};

const USAGE: &str = "usage: cosmic-ext-contacts [show BOOK-UID CONTACT-UID]\n       cosmic-ext-contacts --version | --help";

fn main() {
    let brief = std::env::args_os().skip(1).any(|a| {
        ["--version", "-V", "--help", "-h", leave::FINISH_DELETES]
            .iter()
            .any(|b| a == *b)
    });
    let start = if brief {
        cosmic_ext_log::start_quietly
    } else {
        cosmic_ext_log::start
    };
    start("cosmic-ext-contacts", env!("CARGO_PKG_VERSION"));
    // `args()` panics on text that is not UTF-8, and would print it.
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect()
    {
        Ok(a) => a,
        Err(_) => {
            say!("{USAGE}");
            std::process::exit(2);
        }
    };
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            answer!("cosmic-ext-contacts {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help" | "-h") => {
            answer!("{USAGE}");
            return;
        }
        _ => {}
    }
    if let Err(e) = guard::check_process_env() {
        cosmic_ext_log::error!(
            "refused-to-start",
            "refusing to start: the test folders are not a private rig"
        );
        cosmic_ext_log::debug!("refused-to-start", "{e}");
        std::process::exit(2);
    }
    carried::take_over();
    if args == [leave::FINISH_DELETES] {
        std::process::exit(leave::finish_deletes());
    }
    let cli = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => Cli::none(),
        ["show", book, uid] => Cli::show(book, uid),
        _ => {
            say!("{USAGE}");
            std::process::exit(2);
        }
    };
    let settings = cosmic::app::Settings::default()
        .size(Size::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1))
        .size_limits(
            cosmic::iced::Limits::NONE
                .min_width(360.0)
                .min_height(480.0),
        );
    if let Err(e) = cosmic::app::run_single_instance::<App>(settings, cli) {
        cosmic_ext_log::error!("window-failed", "The window could not run");
        cosmic_ext_log::debug!("window-failed", "{e}");
        std::process::exit(1);
    }
}
