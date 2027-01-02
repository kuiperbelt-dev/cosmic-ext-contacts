<img src="https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-contacts/main/res/dev.kuiperbelt.Contacts.svg" alt="" width="96" align="right">

# Contacts

An address book for your Google, Nextcloud and other CardDAV contacts. Changes sync to your phone, or keep contacts only on this computer.

[Manual](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/blob/main/docs/MANUAL.md) · [kuiperbelt.dev/contacts](https://kuiperbelt.dev/contacts/) · [What's new](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/blob/main/CHANGELOG.md)

![The contact list and a card](https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-contacts/main/docs/images/list.png)

The contacts are the same ones Evolution and GNOME Contacts show.

When you edit a contact, you can drag a photo onto the picture from your web browser or file manager. You can also drag a contact from the list into another app.

## Install

For Pop!_OS, Ubuntu 24.04 or newer, Debian 13, and Fedora 44 and 45, on 64-bit Intel and AMD processors. Contacts is made for COSMIC.

On Pop!_OS, Ubuntu and Debian, add my package source once, and you get updates with the rest of your system:

```sh
wget https://apt.kuiperbelt.dev/kuiperbelt-archive.deb
sudo apt install ./kuiperbelt-archive.deb
sudo apt update
sudo apt install cosmic-ext-contacts
```

After that all my apps are in COSMIC Store too.

On Fedora:

```sh
sudo curl -Lo /etc/yum.repos.d/kuiperbelt.repo \
  https://dnf.kuiperbelt.dev/kuiperbelt.repo
sudo dnf install cosmic-ext-contacts
```

To install without the package source, download the `.deb` from the [releases page](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/releases), open a terminal in that folder and run `sudo apt install ./cosmic-ext-contacts_*_amd64.deb`. The Fedora `.rpm` is on the same page.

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

## Feedback and contributing

My apps don't phone home, so I only know what you tell me. What broke, what's missing, what gets on your nerves? [Send feedback](https://kuiperbelt.dev/feedback/) or open an [issue](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/issues). Tell me if you like something, too.

If you like to tinker, it's all here. Take Contacts apart, build your own version, send me a pull request. [docs/DESIGN.md](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/blob/main/docs/DESIGN.md) explains how it works inside.

## License

[GPL-3.0-or-later](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/blob/main/LICENSE). The package includes some GPL-3.0-only code from COSMIC, so the package as a whole is GPL-3.0. [THIRD-PARTY-LICENSES.md](https://github.com/kuiperbelt-dev/cosmic-ext-contacts/blob/main/THIRD-PARTY-LICENSES.md) lists everything built into it.

COSMIC is a trademark of System76, Inc. Contacts is an independent project and is not affiliated with or endorsed by System76.

This project was written with substantial help from AI coding tools, and reviewed and tested by a human.
