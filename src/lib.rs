//! Contacts for the COSMIC desktop: a viewer over Evolution Data Server.

#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;
pub mod accounts;
pub mod actions;
pub mod app;
pub mod card;
pub mod decide;
pub mod draft_io;
pub mod edit_app;
pub mod edit_host;
pub mod edit_ops;
pub mod edit_view;
pub mod editor;
pub mod fl;
pub mod focus;
pub mod form_row;
pub mod guard;
pub mod help;
pub mod import;
pub mod import_app;
pub mod import_undo;
pub mod layers;
pub mod layout;
pub mod leave;
pub mod list;
pub mod names;
pub mod perf;
pub mod photos;
pub mod picture;
pub mod picture_ui;
pub mod probe;
pub mod settings;
pub mod share;
pub mod share_app;
pub mod state;
mod undo_toast;
pub mod view;

/// The application id, also the cosmic-config id and the D-Bus name of the single running window. libcosmic turns the
/// id into an object path by replacing dots with slashes and does not replace hyphens, which a path may not hold,
/// so the id has none.
pub const APP_ID: &str = "dev.kuiperbelt.Contacts";
