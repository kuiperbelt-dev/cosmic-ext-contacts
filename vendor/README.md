# Code carried in this repository

Do not edit `eds-calendar/`, `eds-contacts/`, `contacts-core/`, `account-bar/`, `fake-goa.py` or
`cosmic-ext-parts/` here. They are copies of code shared with other apps. `tools/sync-shared.sh` makes all but
the last; its `--check` fails when they differ from the source.

| Path | What it is | Source commit | License |
|---|---|---|---|
| `eds-calendar/` | Evolution Data Server over D-Bus; Contacts uses its account health and sign-in rules | cosmic-ext-eds b67d294ab46db7c1a62c9ee72fe176d93eca97c4 | GPL-3.0-or-later |
| `eds-contacts/` | address books over D-Bus, with writing, and the private test server in `rig/` | the same | GPL-3.0-or-later |
| `contacts-core/` | contact cards: reading, searching, merging and writing vCards | the same | GPL-3.0-or-later |
| `account-bar/` | the warning bar and mark for an online account that is not working | the same | GPL-3.0-or-later |
| `fake-goa.py` | a stand-in Online Accounts for tests | the same | GPL-3.0-or-later |
| `cosmic-ext-parts/` | menus, drawer, sidebar, search box and empty page; copied by that repository's `tools/copy-to.sh` | named in its `SOURCE` | GPL-3.0-or-later |
| `smithay-clipboard/` | the toolkit's clipboard and drag library with a patch, see its `PATCH.md`; copied by that repository's `tools/copy-to.sh --crate smithay-clipboard` | named in its `SOURCE` | MIT |
| `iced_graphics/` | libcosmic's renderer crate with one change, see its `PATCH.md` | not synced | MIT |

The time zone table in `eds-calendar/src/winzones.rs` comes from Unicode CLDR (Unicode License v3).
