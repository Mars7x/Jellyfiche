<p align="center">
  <img src="data/icons/hicolor/scalable/apps/jellyfiche.svg" width="128" height="128" alt="">
</p>

<h1 align="center">Jellyfiche</h1>

<p align="center">A file manager for Linux.</p>

![Jellyfiche showing a folder of files](docs/images/jellyfiche.png)

Jellyfiche lets you browse, find, copy, move and preview your files. It fits a
desktop, a laptop or a phone-sized screen.

Jellyfiche is written in Rust with the [Skaera](https://github.com/Mars7x/Skaera)
toolkit, and runs on Linux with Wayland.

## Features

- Previews of pictures, videos, album art and camera raw files, and small
  pictures of what's inside a folder
- Quick look, which fills the window with a picture, PDF, video, song, document or
  archive, plays most films, finds words, and trims, crops and turns
- Search that starts as you type, in one folder or everything under it
- Tabs, and split view with two folders side by side
- Copying that shows its progress, never leaves half a file behind, and can be
  undone
- Archives: open ZIP, RAR, 7z and tar, with a password if they have one, and
  make ZIP and tar.zst
- USB drives, encrypted drives, disk images, phones and cameras
- Network folders over SMB, SFTP, FTP and WebDAV
- Recent, for files you opened, downloaded or captured lately
- A file picker for other apps to open and save with, if you
  [turn it on](docs/usage.md#choosing-files-in-other-apps)

## Install

You need:

- a Wayland desktop
- a graphics card with a Vulkan driver
- `git` and [Rust](https://rustup.rs)
- a C linker: `gcc` on Fedora, `build-essential` on Debian and Ubuntu, or
  `base-devel` on Arch

Then run:

```sh
git clone https://github.com/Mars7x/Jellyfiche
cd Jellyfiche
scripts/install-desktop.sh
```

This builds Jellyfiche and adds it to your app grid, for your user only. The first
time, it also downloads Skaera and the other parts it's built from.

To update, get the new code and install again:

```sh
git pull
scripts/install-desktop.sh
```

To uninstall:

```sh
scripts/install-desktop.sh --remove
```

## Good to know

- Previews are made in locked-down helper processes, so a harmful file can't
  reach your other files or the network.
- Phones, cameras and network folders need GVfs, which most desktops have.
- Jellyfiche isn't on Flathub, and there's no ready-made download yet.

## Documentation

- [Using Jellyfiche](docs/usage.md): the user guide, with every keyboard shortcut
- [Design](docs/design.md): how Jellyfiche looks and behaves
- [Engineering](docs/engineering.md): how to build, test and change it
- [Benchmarks](bench/README.md): how to measure its speed
- [Changelog](CHANGELOG.md): what changed, newest first

## Licence

MIT or Apache 2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE). The licences of other projects'
parts are in `notices/`, `docs/licenses/` and `assets/LICENSE`.
