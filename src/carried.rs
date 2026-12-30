//! What goes by the app's ID, taken over from the one before: the settings, and the user's choice of default app.

use cosmic_ext_contacts::APP_ID;
use cosmic_ext_log::warning;
use cosmic_ext_new_id::{Carried, carry, home_folders, rename_default_app, xdg};

/// The ID up to version 0.2.1.
const BEFORE: &str = "io.github.prestonbrown.cosmic_ext_contacts";

/// Call before anything reads the settings.
pub fn take_over() {
    if let Carried::Failed(e) = carry(&home_folders(BEFORE, APP_ID)) {
        warning!(
            "settings-not-carried",
            "The settings of the earlier version were not taken over: {:?}",
            e.kind()
        );
    }
    let renamed = xdg("XDG_CONFIG_HOME", ".config").map(|c| rename_default_app(&c, BEFORE, APP_ID));
    if let Some(Err(e)) = renamed {
        warning!(
            "default-app-not-carried",
            "The default app of the earlier version was not taken over: {:?}",
            e.kind()
        );
    }
}
