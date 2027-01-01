<p align="center">
  <img src="data/icons/hicolor/scalable/apps/io.github.Mars7x.Jellyfiche.svg" width="128" height="128" alt="">
</p>

<h1 align="center">Jellyfiche</h1>

<p align="center">A file manager for Linux, with an iOS preview.</p>

![Jellyfiche showing a folder of files](docs/images/jellyfiche.png)

Jellyfiche lets you browse, find, copy, move and preview your files. It fits a
desktop, a laptop or a phone-sized screen.

Jellyfiche is written in Rust with the [Skaera](https://github.com/Mars7x/Skaera)
toolkit. It runs on Linux with Wayland. The [iOS preview](docs/ios.md) uses the same compact controls and file browser artwork.

## Linux features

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

## Install on Linux

You need:

- a Wayland desktop
- a graphics card with a Vulkan driver
- `flatpak`

Then download the file for your computer from the
[latest release](https://github.com/Mars7x/Jellyfiche/releases/latest) and open it:

- `jellyfiche-x86_64.flatpak` for most PCs (Intel and AMD)
- `jellyfiche-aarch64.flatpak` for 64-bit ARM computers

To update, do the same with the new release.

### Build it yourself

You also need `git`. Run:

```sh
git clone https://github.com/Mars7x/Jellyfiche
cd Jellyfiche
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.flatpak.Builder
flatpak run org.flatpak.Builder --user --install --force-clean --disable-rofiles-fuse \
    --install-deps-from=flathub --state-dir=target/flatpak-state \
    target/flatpak-build packaging/flatpak/io.github.Mars7x.Jellyfiche.yml
```

This builds Jellyfiche and adds it to your app grid, for your user only. The first
time, it also downloads the build tools, so it takes a while.

To update, get the new code with `git pull` and run the last command again.

To uninstall:

```sh
flatpak uninstall io.github.Mars7x.Jellyfiche
```

### What it may reach

A file manager needs more than most Flatpaks. Jellyfiche may read and change all the
files you can, other Flatpaks' own data included, use your drives, and start other apps
to open your files. So the sandbox doesn't protect your files from it. It has no
internet access of its own.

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
