# Vendored dependencies

`mp4` is an upstream crate with local changes. `patches/` holds the exact diff
against the pristine upstream source so the changes can be reapplied after an
upgrade:

```sh
mkdir /tmp/mp4-rebase && cd /tmp/mp4-rebase
curl -L https://crates.io/api/v1/crates/mp4/0.14.0/download | tar xz
mv mp4-0.14.0 mp4
patch -p1 < /path/to/Aera/vendor/patches/mp4-aera.patch
```

Paths in the patch start at the crate directory (`a/mp4/src/...`), so the extracted
crate has to be named after the vendor directory.

| Crate | Upstream | Why it is patched | Patch |
| --- | --- | --- | --- |
| `mp4` | crates.io 0.14.0 | `hdlr` box parsing rejected valid files with an unterminated name and kept trailing NULs; `mp4a` ignored the QuickTime sound description version, so `.mov` files with v1/v2 audio failed to parse; metadata with a PNG/BMP or other unlisted data type made the whole file unreadable | `patches/mp4-aera.patch` |

It is wired in through `[patch.crates-io]` in `Cargo.toml`.

## Skaera, blade-graphics and kbvm

These aren't vendored here: Skaera (started from GPUI 0.2.2) is the checkout beside
Aera, `../skaera`, shared with Skiff, with blade-graphics 0.7.0 and kbvm 0.2.0 in its
own `vendor/`. Its history keeps one commit per change over the pristine releases,
and its README lists them; change them there, where their tests run.

`upstream/kbvm.md` is the drafted upstream report for Skaera's kbvm fix, not yet
sent.
