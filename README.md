<img src="res/dev.kuiperbelt.Contacts.svg" alt="" width="96" align="right">

# Contacts

The missing link to your Google contacts. Fix a phone number on your desktop and it's right on your phone too. Works with other accounts as well.

[Manual](docs/MANUAL.md) · [kuiperbelt.dev/contacts](https://kuiperbelt.dev/contacts/) · [What's new](CHANGELOG.md)

![The contact list and a card](docs/images/list.png)

Other accounts means Nextcloud and anything else that speaks CardDAV, or no account at all: contacts can stay on this computer. The contacts are the same ones Evolution and GNOME Contacts show.

## Install

Add my package source once, and you get updates with the rest of your system:

```sh
curl -LO https://apt.kuiperbelt.dev/kuiperbelt-archive.deb
sudo apt install ./kuiperbelt-archive.deb
sudo apt update
sudo apt install cosmic-ext-contacts
```

After that all my apps are in COSMIC Store too.

If you'd rather not add it, download the `.deb` from the [releases page](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/releases), open a terminal in the folder it's in, and run:

```sh
sudo apt install ./cosmic-ext-contacts_*_amd64.deb
```

On Fedora:

```sh
sudo curl -Lo /etc/yum.repos.d/kuiperbelt.repo \
  https://dnf.kuiperbelt.dev/kuiperbelt.repo
sudo dnf install cosmic-ext-contacts
```

It's for Pop!_OS, Ubuntu 24.04 or newer, Debian 13, and Fedora 44 and 45, on 64-bit Intel and AMD processors. Contacts is made for COSMIC.

## First steps

Click **Accounts…** at the bottom of the sidebar, add your Google or other account, and leave its contacts switched on. Its address book shows up in the sidebar. If you have a `.vcf` file from somewhere else, use **File > Import…**.

| Key | Does |
|---|---|
| Ctrl+F | Search names, companies, numbers, addresses and notes |
| Ctrl+N | New contact |
| Ctrl+E | Edit |
| Ctrl+S | Save |
| Ctrl+Z | Undo, also a delete |
| Ctrl+? | All keys |

If a contact changed somewhere else while you were editing it, you see both versions and pick what to keep.

## Known limits

- It doesn't merge duplicates.
- You add people to a group one at a time, and can't rename a whole group.
- You export one contact at a time.
- Mailing lists, chat accounts and social profiles are shown but can't be edited.
- English only.

## Privacy and files

Contacts doesn't collect anything and makes no network connections of its own. Your contacts are kept and synced by Evolution Data Server, a part of the system that other apps use too, and it talks to your accounts. Without a maps app, clicking an address opens OpenStreetMap in your browser.

| Where | What |
|---|---|
| `~/.local/share/evolution/`, `~/.cache/evolution/` | The contacts, kept by Evolution Data Server |
| `~/.config/cosmic/io.github.prestonbrown.cosmic_ext_contacts/` | Settings |
| `~/.local/state/cosmic-ext-contacts/` | Edits you haven't saved, and cards that an import replaced |

## Build it yourself

You need a current stable [Rust](https://rustup.rs) and these packages:

```sh
sudo apt install build-essential just pkg-config libxkbcommon-dev libwayland-dev
git clone https://github.com/kuiperbelt-dev/cosmic-ext-contacts
cd cosmic-ext-contacts
just build-release
sudo just install
```

`tools/build-deb.sh` makes the `.deb`. Run it on Ubuntu 24.04 with Rust installed; it gets the rest with `apt`.

## Feedback and contributing

My apps don't phone home, so I only know what you tell me. What broke, what's missing, what gets on your nerves? [Send feedback](https://kuiperbelt.dev/feedback/) or open an [issue](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/issues). Tell me if you like something, too.

If you like to tinker, it's all here. Take Contacts apart, build your own version, send me a pull request. [docs/DESIGN.md](docs/DESIGN.md) explains how it works inside.

## License

[GPL-3.0-or-later](LICENSE). The package includes some GPL-3.0-only code from COSMIC, so the package as a whole is GPL-3.0. [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) lists everything built into it.

COSMIC is a trademark of System76, Inc. Contacts is an independent project and is not affiliated with or endorsed by System76.

This project was written with substantial help from AI coding tools, and reviewed and tested by a human.
