<p align="center">
  <img src="data/icons/hicolor/scalable/apps/aera.svg" width="128" height="128" alt="">
</p>

<h1 align="center">Aera</h1>

<p align="center">A file manager for Linux.</p>

![Aera showing a folder of files](docs/images/aera.png)

Aera lets you browse, find, copy, move and preview your files. It fits a
desktop, a laptop or a phone-sized screen.

Aera is written in Rust with the [Skaera](https://github.com/Mars7x/Skaera)
toolkit, and runs on Linux with Wayland.

## Features

- Grid and list views, sorted by name, date, size or type
- Previews of pictures, videos, album art and camera raw files, and small
  pictures of what's inside a folder
- Search that starts as you type, in one folder or everything under it
- Split view, with two folders side by side
- Copying that shows its progress, never leaves half a file behind, and can be
  undone
- Archives: open ZIP, RAR, 7z and tar, with a password if they have one, and
  make ZIP and tar.zst
- USB drives, encrypted drives, disk images, phones and cameras
- Network folders over SMB, SFTP, FTP and WebDAV
- Recent, for files you opened, downloaded or captured lately
- Swiping back and forward, on a touchpad or a touchscreen
- Full keyboard use, and names for screen readers on every control
- Light and dark styles that follow your desktop

## Install

You need:

- a Wayland desktop
- a graphics card with a Vulkan driver
- `git` and [Rust](https://rustup.rs)
- a C linker: `gcc` on Fedora, `build-essential` on Debian and Ubuntu, or
  `base-devel` on Arch

Then run:

```sh
git clone https://github.com/Mars7x/Aera
cd Aera
scripts/install-desktop.sh
```

This builds Aera and adds it to your app grid, for your user only. The first
time, it also downloads Skaera into a folder beside Aera.

To update, get the new code and install again. Do the same in the `skaera`
folder beside it:

```sh
git -C ../skaera pull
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
- Aera isn't on Flathub, and there's no ready-made download yet.

## Documentation

- [Using Aera](docs/usage.md): the user guide, with every keyboard shortcut
- [Design](docs/design.md): how Aera looks and behaves
- [Engineering](docs/engineering.md): how to build, test and change it
- [Benchmarks](bench/README.md): how to measure its speed
- [Changelog](CHANGELOG.md): what changed, newest first

## Licence

MIT or Apache 2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE). The licences of other projects'
parts are in `notices/`, `docs/licenses/` and `assets/LICENSE`.
