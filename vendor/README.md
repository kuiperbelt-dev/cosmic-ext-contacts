# Code carried in this repository

Do not edit `eds-calendar/`, `account-bar/`, `fake-goa.py` or `cosmic-ext-parts/` here. They are copies of
code shared with other apps. `tools/sync-shared.sh` makes the first three; its `--check` fails when they differ from the
source.

| Path | What it is | Source commit | License |
|---|---|---|---|
| `eds-calendar/` | Evolution Data Server over D-Bus; Contacts uses its account health and sign-in rules | cosmic-ext-eds a95d42d32270e866eb576fb1adccbb4183f72fa1 | GPL-3.0-or-later |
| `account-bar/` | the warning bar and mark for an online account that is not working | the same | GPL-3.0-or-later |
| `fake-goa.py` | a stand-in Online Accounts for tests | the same | GPL-3.0-or-later |
| `cosmic-ext-parts/` | menus, drawer, sidebar, search box and empty page; copied by that repository's `tools/copy-to.sh` | named in its `SOURCE` | GPL-3.0-or-later |
| `iced_graphics/` | libcosmic's renderer crate with one change, see its `PATCH.md` | not synced | MIT |

The time zone table in `eds-calendar/src/winzones.rs` comes from Unicode CLDR (Unicode License v3).
