# Engineering

How Aera's code is organised, how to build and test it, what it guarantees,
and what has and hasn't been checked. What Aera does for its user is in
[usage.md](usage.md), the interface rules are in [design.md](design.md), and
changes over time are in the [changelog](../CHANGELOG.md).

## Building and testing

Aera builds against [Skaera](https://github.com/Mars7x/skaera), its UI toolkit,
checked out beside it as `../skaera`. Clone it there first (or run
`scripts/install-desktop.sh` once, which does). Then:

```sh
cargo build --release --locked           # the app: target/release/aera
cargo test --locked                      # filesystem, archives, decoders in real sandboxes
cargo test --locked --features ui-tests  # the real window, on Skaera's headless test platform
cargo test --locked -p aera-core         # the library alone
cargo clippy --locked --all-targets --no-deps -- -D warnings
scripts/check-nothing-custom.sh          # no control drawn by hand (see design.md)
cargo fmt                                # format Aera's own code
```

Rust's version is pinned in `rust-toolchain.toml`, and rustup fetches it.
To install what you built for your user, see the [README](../README.md#install).

Debug builds optimise their dependencies, so a debug window starts and scrolls
quickly. Release builds are optimised as one program (fat LTO, one codegen
unit), which makes them slower to build. `Cargo.toml` gives the measured costs.

## Repository layout

| Path | What's there |
| --- | --- |
| `src/` | The window, on Skaera: `main.rs` and the modules in the map below |
| `src/ui_tests/` | Tests that drive the real window (`--features ui-tests`) |
| `crates/aera-core/` | The library with no GUI: listing, search, file operations, archives, previews |
| `tests/` | Preview worker tests in real sandboxes, and their fixtures |
| `data/` | The desktop entry, the app icon, and the file type colours |
| `assets/` | Operating systems' logos |
| `scripts/` | The installer, the check for hand-drawn controls, and fixture generators |
| `bench/` | Measurement scripts; `bench/README.md` has the results |
| `vendor/` | Drafted reports for upstream projects |
| `notices/`, `docs/licenses/` | Third-party licences |

## Frontend boundary

Aera is split in two. A *frontend* draws the window and takes input; Aera's is
the `aera` crate in `src/`, on Skaera. The work that doesn't need a window is in
a library, `aera-core`, that another frontend could use too.

`crates/aera-core` is a Linux library with no GUI dependencies. It owns
directory enumeration, native filenames, search, directory watching, metadata
sorting, file operations, Trash, undo, batch rename, archive creation and
extraction, and file properties.

A frontend can consume listing batches from a worker thread and receive
search and watch updates through async channels. Keep native `OsString`
values for filesystem operations and use `names::label` for display. Run
long-running file operations off the UI thread. Their conflict choices,
progress snapshots, and undo steps are shared Rust types. A frontend can
configure the staging journal once with `leftovers::set_record_path` and
call `leftovers::clear` at startup.

Aera's window, built on Skaera, consumes the same APIs. Its window state, navigation and selection
interaction, progress easing, rendered previews,
and operation dispatcher are frontend code. A second frontend can use its own
toolkit for widgets, focus, clipboard and drag events. Preview decoding, folder miniature selection, drag and press motion curves,
and the disk cache are shared. Scheduling around visible rows and holding rendered
textures live in the frontend.

For previews, construct `media::Decoder` with the absolute path to the
`aera-preview-worker` executable built by `cargo build --locked -p aera-core
--bin aera-preview-worker`. Call `decode` off the UI thread with a rendition and
a cancellation callback. A frame gives its dimensions and tightly packed
straight-alpha BGRA8 bytes, with a row stride of four bytes per pixel.
Alternatively, a frontend can dispatch worker arguments via
`media::dispatch_worker` before initializing its toolkit, as Aera's window does.

Use `selection::Selection` with native names within one folder and full paths
across folders. Selection matches the inode observed at each location. A new
listing drops selected entries that disappeared or whose inode changed. The
shared range helper uses the frontend's current ordering.

`navigation::History` owns the bounded back and forward stacks. A visit pairs
a destination with optional frontend restoration data. Aera's window attaches its
focus and scroll offset and restores them when the new listing arrives.
Another frontend can attach its own state or use `()`.

Use `navigation::resolve_local` and `navigation::breadcrumb_paths` for typed
paths and breadcrumb trails. The caller supplies the current directory, Home,
and named roots. The frontend assigns labels and icons and handles network
addresses through its platform integration.

`recent::newest` ranks recent activity independently of its source.
`recent::desktop` reads XBEL and Downloads on Linux, merges the sources, and
filters private and expired entries. Frontends supply the desktop privacy
settings. Preview rendition selection takes a display scale and an optional
cover size in physical pixels.

A future mobile frontend can reuse those rules with its own storage and
preview services. The Rust crate as a whole currently targets Linux.

Focus movement, viewport offsets and when a widget scrolls to a selection
depend on the frontend.

Run `cargo test --locked -p aera-core` to test the library on its own.

## Module map

| Area | Modules |
| --- | --- |
| The window's state | `main.rs`: the `Browser` entity (the place shown, selection, focus, surfaces, job results) |
| Commands | `commands/`: one dispatcher (`Cmd`), with `files.rs` and `navigation.rs` |
| Rendering | `view/`: `mod.rs` composes the window from `root` (window-level input), `header`, `sidebar`, `directory`, `tiles`, `list`, `compact` (phone layout), `recent`, `menus`, `overlay` (dialogs, on Skaera's `Dialog`, `AlertDialog` and `ShortcutsDialog`), `settings`, `split` and helpers |
| Items | `view/item.rs`: what an item does, once for every view (a folder's tiles and rows, search results, Recent's cards and rows): its press and tap, holding to start selection mode (`view/select_mode.rs`), picking with Ctrl, Shift or the mode, opening, its menu and dragging. A view passes a `Source` (where its picks are kept, how an item opens, its menu) and lays the item out; a change to items belongs here, so it reaches every view |
| Design system | `design.rs` (tokens and shared pieces), `motion.rs`, `focus.rs` (focus ring); moving the window from a header, the frame, the window buttons and GNOME's settings for them are Skaera's (`widgets::window`), `fields.rs` (Skaera's shared text field, `skaera::widgets::TextInput`, in Aera's frames); every page, pane and dialog is a Skaera `ToolbarView` (`view::toolbar_view`: the window's page view, a phone's header and tabs, the sidebar), which casts the header and footer shadows, none placed by hand (`scripts/check-nothing-custom.sh`) |
| Keys | `shortcuts.rs`: window keys by scope, and the Keyboard shortcuts dialog's sections; `view/keys.rs`: what each key does where it's pressed (Tab between the window's sections through Skaera's `focus_next_section`, the arrows within the sidebar and the files) |
| Listing | `crates/aera-core` (enumeration in `catalog.rs`, names, search and watching), `jobs.rs` (app workers), core `folder_preview.rs` (miniature selection) |
| File operations | `crates/aera-core` (operations, Trash, undo, batch rename, progress, `leftovers.rs`), `file_clipboard.rs` and `progress.rs` (Skaera integration) |
| Archives | core `archive.rs` (creation), `extract.rs` (extraction, passwords), `archive_input.rs` (multipart input) |
| Previews | `crates/aera-core` (sandbox, decoders, cache and pixel frames), `media.rs` (Skaera buffer adapter), `jobs.rs` (preview scheduling and textures), `file_types.rs`, core `type_accents.rs` |
| Desktop | `places.rs`, core `volumes.rs` (UDisks2), `network.rs` (GVfs: servers, phones and cameras), core `recent/desktop.rs` (shared history), `platform.rs` (portals, launching), core `preferences.rs` (settings) |

## Threads

The UI thread owns the `Browser` and never touches the filesystem in rendering.

- **Listing** runs on a navigation lane in `jobs.rs`. `catalog.rs` publishes 64
  entries, then batches of 256, then the final order (directories first, natural
  byte order). A folder holds at most 200,000 entries or 16 MiB of names; beyond that
  it shows an incomplete-listing notice.
- **Previews** decode on half the processor's threads (2 to 8), each job in a
  sandboxed worker process (below). Decoded previews are kept within a fixed budget,
  never evicting what's on screen.
- **Only what's in view is built**: the file view and Recent are Skaera's
  `GridView` and `ListView`, which build only the items in view (Recent's, in a page
  that scrolls as a whole, through `LazyRows` and `Windowing`). Both then call
  `keep_previews` with what
  they draw, which protects those previews and drops work queued for anything scrolled
  away, and `request_previews` for each item, which also asks for a folder's
  miniatures.
- **Watching**: one non-recursive inotify watch on the folder shown. Network
  filesystems (NFS, SMB, 9p, Ceph, AFS, GVfs mounts) don't report changes, so they're
  polled every 3 seconds.
- **Cancellation** is by generation: stale work is dropped when it reports. A
  filesystem call already blocked in the kernel can't be interrupted.

## Preview sandbox

Every decode runs in a fresh preview worker process: Aera's own executable, started
with a worker argument (see Command-line modes below):

- The file is opened read-only by the parent and passed as stdin; stdout and stderr
  are pipes (the end of stderr is kept for errors); the environment is cleared.
- Before parsing, the worker closes other descriptors, sets hard limits (512 MiB
  address space; 2 s of CPU for a tile's image, 5 s for video and for Quick look's or
  a large tile's, which may decode a whole 24 megapixel photo) and installs a
  default-deny seccomp filter: no file opens, network, processes or threads. A tile's
  photo takes as much memory as a large one: Skaera's decoders scale in linear light,
  through a 16-bit copy of the whole photo.
- A HEIC or HEIF for a tile is decoded from the preview a camera stores beside the
  photo (a phone's is 416 px or so), when there's one at least 256 px wide: a fraction
  of the time and memory of the photo. Larger renditions decode the photo up to
  32 megapixels, past which the preview is used.
- The parent kills it after 2 s (a tile's image) or 5 s (video, large), admits at most 32 MiB of
  input, and accepts one frame of at most 512 px (1,024 for a large tile on a dense
  display, 2,048 for Quick look), checking its size and the source's identity.
- Frames are 8-bit sRGB. HDR video (HLG, PQ) is tone-mapped to SDR in the worker, so
  Aera never shows an HDR picture and Skaera keeps its window in SDR on an HDR display.
- On a phone, camera or share (GVfs), a thumbnail already in the cache is used before
  the file is fetched; files are fetched two at a time, since GVfs serves one at a time;
  a file the device failed to send isn't asked for again while Aera runs; and a video
  over 40 MB through `gphoto2` gets no poster, as the whole file would be fetched first.
- Thumbnails are cached as PNG in `$XDG_CACHE_HOME/aera/thumbnails/v2/large`, private
  to Aera (it never touches the shared desktop cache), validated by URI, size, mtime,
  inode and change time, and trimmed to 384 MB once past 512 MB.

| Input | Decoder |
| --- | --- |
| JPEG, PNG, WebP, GIF, JPEG XL | `skaera-decode` (Skaera's decoders: `image`, jxl-rs; colour profiles to sRGB with moxcms, scaled in linear light; an animation's first frame) |
| Icons inside Windows programs (ICO), and pictures inside other files | `image` |
| HEIC, HEVC (8- and 10-bit; HLG/PQ tone-mapped to SDR) | `heic-rs` |
| H.264 in MP4, MOV, MKV and MPEG-TS | `rust_h264` with Aera's own MP4 reader (`aera-core/src/mp4.rs`) / `matroska-demuxer` |
| AV1 | `rav1d` (Rust port of dav1d, no assembly, one thread); its C API calls are in `poster_av1.rs` |
| VP8, VP9 | `image-webp`, `rusty_vp9` |
| Motion JPEG MOV | `image` |
| SVG (no external or embedded images) | `resvg` |
| Windows program icons | `object` and `image` |
| Album art, AppImage icons, camera raw previews | `embedded.rs`, `raw_preview.rs` |

All decoders are Rust. FFmpeg is used only to make test fixtures
(`scripts/make-*-fixtures.py`), never at runtime.

## File safety

- **Copy** builds each item under a hidden `.aera-…part` name in the destination,
  checks it against the source, syncs it, and gives it its real name with a no-replace
  rename. A cancelled or failed copy removes the part. Folders copy whole; links are
  copied as links. If Aera stops partway, `leftovers.rs` clears what it left: every
  folder a copy or extraction builds in is noted in `~/.local/state/aera/staging` with
  the run's pid and start time (from `/proc`), and the next start removes, from the
  folders of runs that have ended, only names that run gave its own unfinished items
  (`.aera-<pid>-<n>.part`, `.aera-extract-<pid>-…`). ACLs, xattrs, hard links and sparseness aren't kept.
- **Filesystems without the Linux extras.** ntfs-3g (Windows drives through FUSE) and
  some network filesystems refuse `RENAME_NOREPLACE` and `O_TMPFILE`. There Aera checks
  the name is free and then renames plainly, as GIO does (another program could take
  the name in between), and writes a new file under a hidden staging name, noted as a
  leftover and removed if anything fails. Both are workarounds, commented in
  `linux.rs` and `operations.rs`, until ntfs-3g supports them.
- **Move** within a drive is `renameat2(RENAME_NOREPLACE)` after comparing the
  source's inode. Across drives it copies, then removes only sources still exactly as
  copied. Linux can't make "rename if still this inode" atomic, so a hostile
  concurrent replacement by the same user is outside the guarantee.
- **Trash** is Aera's own XDG Trash: the home Trash, or on other drives a sticky,
  non-symlink `.Trash/uid` or `.Trash-uid`, each private to the user. The receipt is
  written before the item moves, by one no-replace rename. Restore refuses an occupied
  name and doesn't follow symlinks in the original's parent. **Empty Trash** checks
  each item against what was shown when asked and uses no-follow, same-mount removal,
  with no limit on how many files or how deep: it walks down with a list of open
  folders, not recursion.
- **Undo** records the inverse of each step that succeeded, checking identities before
  replaying, and stops rather than overwrite; a step whose item has gone or been
  replaced is skipped. It is kept in memory for as long as Aera runs (32 operations each
  way), not across restarts: kept on disk, Ctrl+Z on a fresh start undid an earlier
  session's work in folders not in view.
- **Extraction** pins every file and folder by descriptor and publishes no-follow and
  no-replace, rejecting traversal, cycles and escaping symlink chains; staging is
  removed on failure. Limits: 512 parts, 32 GiB, 8 GiB per file, 100,000 entries,
  128 MiB per decoder dictionary (not a total memory bound). An encrypted ZIP (AES or
  ZipCrypto), 7z or RAR fails with `PasswordNeeded` before anything is written; the
  window asks for the password and extracts again with it.
- **Compression** streams files, stores links as links, refuses devices, and publishes
  the archive with `O_TMPFILE` and `linkat` (a hidden staging name where the
  filesystem has no `O_TMPFILE`). ZIP uses Deflate; tar.zst uses `ruzstd`'s
  fastest mode in independent 1 MiB frames, which bounds memory and cancellation.
- **Settings** are a bounded text file (4 MiB) written atomically (temporary file,
  fsync, rename, directory fsync).
- **Opening** a program runs it from a pinned descriptor with no shell; everything
  else goes through the desktop's default app or the Open URI portal.

## Desktop integration

| Area | What Aera does | Not yet |
| --- | --- | --- |
| Drag out | `wl_data_device.start_drag` with `text/uri-list` and the FileTransfer portal format; over its own window Aera draws the drag and hides the compositor's icon, from the drag's first frame, before its own card is drawn | Link action |
| Drag in | URI lists up to 1 MiB / 1,024 paths, local files only | Portal `RetrieveFiles` |
| Clipboard | URI lists with GNOME's `x-special/gnome-copied-files` cut convention; pasted images, text and HTML saved as files. Reads bounded to 64 MiB and 2 s | KDE's cut format; Skaera's clipboard read is synchronous, so a slow app can delay a paste |
| Menus | `xdg_popup` with the last input serial and a grab (none when a finger opened it: mutter 51 crashes granting a grab for a touch); Aera closes them on clicks in its own window | |
| Touch | `wl_touch`, read as clicks, pans and long presses (`crates/skaera-wayland/src/wayland/touch.rs` in Skaera): Skaera has no touch events | Pinch zoom, dragging items by touch |
| Frames | dma-bufs through `zwp_linux_dmabuf_v1`, else `wl_shm`; 8-bit sRGB, as Aera shows no HDR pictures | |
| Phones and cameras | GVfs's `afc`, `gphoto2` and `mtp` mounts, listed with `gio mount`; an iPhone's photos are read from its `afc` storage (DCIM) rather than its `gphoto2` camera | |
| Portal dialogs | The window's handle exported over `xdg_foreign` | |
| Appearance | Colour scheme, accent and animation setting from the settings portal; title-bar double-click and button layout from GNOME settings | |
| FileManager1 | Not registered | |
| Logout | While a file operation runs, the inhibit portal holds off logout and user switching, so GNOME asks first | Suspend |

The compositor acknowledges an incoming drop before Aera has copied anything, so a
source must never be removed on that acknowledgement; Aera's own result is what counts.

## Vendored crates

Nothing is vendored or patched in this repository.

- **Skaera** (started from GPUI 0.2.2, Zed's UI toolkit) is the checkout beside
  Aera, `../skaera`, shared with Skiff and Luma. Aera depends on its `skaera`
  crate: the core at `skaera::...`, the widgets at `skaera::widgets::...`.
- Skaera keeps blade-graphics, blade-util, blade-macros, kbvm and taffy in its
  own `vendor/`, each with a `PATCHES.md` listing its changes. Change them
  there, each change as a commit of its own.
- **MP4 and QuickTime posters** are read by Aera's own reader
  (`crates/aera-core/src/mp4.rs`), which reads only the boxes a poster needs.
  It replaced the unmaintained `mp4` crate, which Aera had patched.

## Command-line modes

`aera [folder]` opens a window, on Home without one. The other first arguments are
for Aera itself: `--image-worker-v1`, `--poster-worker-v1` and `--cache-worker-v1`
start one of Aera's sandboxed decoders, and `--skaera-decode-worker-v1` one of
Skaera's (the parent runs these), and `--measure`, `--measure-search`,
`--measure-preview`, `--measure-tile` and `--measure-folder-preview` print timings for
the scripts in `bench/`.

## What the tests reach

The UI tests drive the actual `Browser`, its layout and input, but not a GPU, a
compositor or physical input. To check behaviour on a compositor without touching
your session:

- **sway**: `WLR_BACKENDS=headless sway` gives a display for screenshots with `grim`;
  `wayvnc` with a small RFB client injects pointer input.
- **GNOME's mutter**: `mutter --headless --wayland --virtual-monitor 1000x700` on a
  private `dbus-daemon` session bus; its RemoteDesktop and ScreenCast D-Bus APIs inject
  input and capture frames (through `gst-launch-1.0 pipewiresrc`).

Checked this way: fractional scales of 125%, 150% and 175% (drawn at the screen's
resolution, edges on whole pixels), a window moved between monitors at different
scales, and touch (mutter's RemoteDesktop can inject touchscreen events; its virtual
touchscreen appears on the first touch, which is lost, so tests tap once first).

Not verified on hardware: touchscreens, IME, drag and drop and clipboard with every
other app, power loss and drive disconnection during operations.

## Pure Rust

Aera's build compiles no C or C++, and the binary links only glibc (`libc`, `libm`,
`libgcc_s`). Where a dependency would have brought C in, it's replaced:

| Was | Now |
| --- | --- |
| `libwayland-client` | wayland-rs's Rust backend |
| Vulkan's Wayland window surface (needs libwayland) | Frames handed over as dma-bufs (`zwp_linux_dmabuf_v1`), or copied into shared memory (`wl_shm`) |
| `libxkbcommon` | `kbvm`, a Rust XKB: keymaps, modifiers, compose |
| `font-kit` (FreeType, fontconfig) | `cosmic-text` (with `fontdb`) and Skaera's own CSS font matching |
| GPUI's HTTP client (`ring`, `reqwest`) | Removed: Aera loads nothing over the network |
| `stacker`/`psm` (assembly) | Removed |
| rav1d's assembly | Off |

What stays C is outside Aera: the kernel, glibc, the compositor, and the GPU driver.
The Vulkan loader and driver are opened when Aera starts, and Mesa's driver itself
links `libwayland-client` and the X11 libraries for the window surfaces Aera doesn't
use. Drawing without them would mean drawing on the CPU.

How frames reach the compositor: each window draws into three images in turn
(`crates/skaera-render/src/frames.rs` in Skaera). Where the GPU can export them
(`VK_EXT_external_memory_dma_buf`) and the compositor takes dma-bufs, they're shared
directly, in a tiled layout both the GPU and the compositor take
(`VK_EXT_image_drm_format_modifier`; single-plane layouts only), else linearly;
otherwise each frame is copied out and written into shared
memory. A dma-buf frame carries its drawing's completion as a sync file attached to the
buffer, so the compositor waits for the GPU and Aera doesn't (kernels before 6.0, and
shared-memory frames, wait on the CPU instead). An image isn't drawn into again until
the compositor releases it. `SKAERA_SHM_FRAMES=1` forces the shared
memory path, to test it.

To check: `readelf -d target/release/aera` lists only `libc`, `libm`, `libgcc_s` and
the dynamic loader, and no crate in `cargo tree` builds C (`cc` remains a build
dependency of rav1d, for assembly that's switched off, and of wayland-backend, for a
C logging shim behind its `log` feature, which is off).

## Dependencies

`Cargo.lock` pins everything; the toolchain is pinned in `rust-toolchain.toml`. All
decoders and archive formats are Rust (RAR through `unrar-rs` with its Rust crypto; its
licence is in `docs/licenses/`). Interface icons (Lucide-based, ISC)
and Inter (OFL) come with Skaera's widgets (`notices/`); the systems' logos are in `assets/LICENSE`. Before a release: `cargo audit`, a licence
review, and `readelf -d target/release/aera` to confirm the linked libraries.
