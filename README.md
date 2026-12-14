<p align="center">
  <img src="data/icons/hicolor/scalable/apps/aera.svg" width="128" alt="">
</p>

<h1 align="center">Aera</h1>

<p align="center">A file browser for Linux, written in Rust.</p>

![Aera](docs/screenshots/aera.png)

## Install

You need a Wayland desktop, [Rust](https://rustup.rs) and a C linker
(`gcc` on Fedora, `build-essential` on Debian and Ubuntu, `base-devel` on
Arch). Then:

```sh
git clone https://github.com/Mars7x/Aera
cd Aera
scripts/install-desktop.sh
```

The script fetches [Skaera](https://github.com/Mars7x/skaera), the UI toolkit,
beside Aera the first time, builds Aera and adds it to the app grid for your
user. Nothing is installed system-wide. Run it again to update, or with
`--remove` to uninstall.

The guide is in [docs/usage.md](docs/usage.md), and how Aera is made is in
[docs/engineering.md](docs/engineering.md).

## Licence

MIT or Apache 2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
