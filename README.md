<p align="center">
  <img src="data/icons/hicolor/scalable/apps/aera.svg" width="128" alt="">
</p>

<h1 align="center">Aera</h1>

<p align="center">A file manager for the GNOME desktop.</p>

![Aera](docs/screenshots/aera.png)

Aera lets you browse, find, copy, move and preview your files. It follows
GNOME's light or dark style, accent colour and window buttons. It fits a
desktop, a laptop or a phone-sized screen.

Aera is written in Rust. It is built on [Skaera](https://github.com/Mars7x/skaera),
a UI toolkit: the library that draws the window, its buttons and its menus.
Aera runs on Wayland only, the display system GNOME uses.

## Install

You need:

- a Wayland desktop, such as GNOME;
- [Rust](https://rustup.rs);
- a C linker: `gcc` on Fedora, `build-essential` on Debian and Ubuntu,
  `base-devel` on Arch.

Then run:

```sh
git clone https://github.com/Mars7x/Aera
cd Aera
scripts/install-desktop.sh
```

The script:

1. fetches Skaera into `../skaera`, beside Aera, if it isn't there yet;
2. builds Aera;
3. puts the program in `~/.local/bin/aera`;
4. adds Aera and its icon to the app grid.

It installs for your user only. Nothing is installed system-wide.

| Command | What it does |
| --- | --- |
| `scripts/install-desktop.sh` | Build and install, or update to the code you have |
| `scripts/install-desktop.sh --auto-update` | Also rebuild from your checkout every 5 minutes, with a systemd user timer |
| `scripts/install-desktop.sh --no-build` | Install what's already built |
| `scripts/install-desktop.sh --remove` | Uninstall, and remove the update timer |

To build and test without installing, see
[Building and testing](docs/engineering.md#building-and-testing).

## Features

- **Grid and list views**, in five tile sizes. Sort by name, date, size or type.
- **Previews** of pictures (JPEG, PNG, WebP, GIF, JPEG XL, HEIC), videos, SVG
  drawings, album art, program icons and camera raw files. Folders show small
  pictures of what's inside.
- **Search.** Start typing to filter a folder. Ctrl+F searches its subfolders too.
- **Split view**: two folders side by side.
- **Safe copying.** A copy appears only once it's complete, so a failed copy
  leaves nothing behind. Long jobs show their progress, and Ctrl+Z undoes them.
- **Archives.** Extract ZIP, RAR, 7z and tar archives. Make ZIP and tar.zst ones.
- **Drives, phones and servers**: USB and encrypted drives, Android phones,
  iPhones, cameras, disk images and network shares (SMB, SFTP, FTP, WebDAV).
- **Recent**: files you opened, downloaded or captured lately, in any app.
- **Keyboard and touch.** Everything works from the keyboard. Tap, swipe and
  hold work on a touchscreen. Swipe across a folder to go back or forward, on
  a touchpad too.
- **Phone layout.** In a narrow window, Aera works like a phone's file app.
- **Screen readers.** Orca, GNOME's screen reader, can name every control.

Previews are made in sandboxed worker processes. A sandbox is a locked-down
process: a damaged or hostile file can't reach your other files or the network.

## Documentation

- [Using Aera](docs/usage.md): the user guide, with every keyboard shortcut.
- [Design](docs/design.md): the rules the interface is built to, and why.
- [Engineering](docs/engineering.md): how the code is organised, how to build
  and test it, and what it guarantees.
- [Screen reader support](docs/accessibility-plan.md): what's done and what's left.
- [Benchmarks](bench/README.md): speed measurements and how to repeat them.
- [Changelog](CHANGELOG.md): what changed, newest first.

## Licence

MIT or Apache 2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE). Third-party licences are in `notices/`,
`docs/licenses/` and `assets/LICENSE`.
