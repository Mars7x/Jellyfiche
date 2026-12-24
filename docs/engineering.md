# Engineering

How to build and test Jellyfiche, how its code is organised, and the promises it makes
about people's files. What Jellyfiche does is in [Using Jellyfiche](usage.md), and how it
looks is in [Design](design.md).

- [Building and testing](#building-and-testing)
- [How the code is organised](#how-the-code-is-organised)
- [Threads and listing](#threads-and-listing)
- [File safety](#file-safety)
- [Previews and their sandbox](#previews-and-their-sandbox)
- [Archives](#archives)
- [Working with the desktop](#working-with-the-desktop)
- [Screen readers](#screen-readers)
- [Command line and environment](#command-line-and-environment)
- [Dependencies](#dependencies)
- [Known limits and workarounds](#known-limits-and-workarounds)

## Building and testing

Jellyfiche builds against [Skaera](https://github.com/Mars7x/Skaera), its UI toolkit,
at the release `Cargo.toml` names, which Cargo downloads.
`scripts/install-desktop.sh` builds and installs Jellyfiche. By hand:

```sh
cargo build --release --locked           # the app: target/release/jellyfiche
cargo test --locked                      # files, archives, previews in the sandbox
cargo test --locked --features ui-tests  # the window, with no display needed
cargo test --locked -p jellyfiche-core         # the library alone
cargo clippy --locked --all-targets --no-deps -- -D warnings
scripts/check-nothing-custom.sh          # no control drawn by hand
cargo fmt
```

Rust's version is set in `rust-toolchain.toml`, and rustup fetches it. A full
build needs a lot of memory. Add `-j2` on a small machine.

The UI tests drive the real window's layout and input, but no GPU, compositor or
touchscreen. To check those without disturbing your own session:

- `WLR_BACKENDS=headless sway` gives a hidden display. `grim` takes pictures of
  it.
- `mutter --headless --wayland --virtual-monitor 1000x700`, on a session bus of
  its own, can also inject touch and pointer input over D-Bus.

[bench/README.md](../bench/README.md) covers the speed measurements.

## How the code is organised

| Path | What's there |
| --- | --- |
| `src/` | The window, built on Skaera |
| `src/ui_tests/` | Tests that drive the window |
| `crates/jellyfiche-core/` | Everything that needs no window: listing, search, file jobs, archives, previews |
| `tests/` | Tests of the preview processes, and their sample files |
| `data/` | The desktop entry, the app icon and the file type colours |
| `assets/` | Logos of operating systems |
| `scripts/` | The installer, the hand-drawn control check, and makers of sample files |
| `bench/` | Speed measurements |
| `vendor/upstream/` | Bug reports drafted for other projects |
| `notices/`, `docs/licenses/` | Licences of the code Jellyfiche uses |

### The window

| Part | Where |
| --- | --- |
| The state of a window or pane (`Browser`) | `src/main.rs` |
| Commands (`Cmd`) and what they do | `src/commands/` |
| Shortcuts, and the list the dialog shows | `src/shortcuts.rs` |
| What each key does where it's pressed | `src/view/keys.rs` |
| What an item does in every view | `src/view/item.rs`, `src/view/select_mode.rs` |
| Folders, search results and Recent | `src/view/directory.rs`, `tiles.rs`, `list.rs`, `recent.rs` |
| Tabs | `src/view/tabs.rs` |
| The phone layout and split view | `src/view/compact.rs`, `src/view/split.rs` |
| Dialogs, Settings and menus | `src/view/overlay.rs`, `settings.rs`, `menus.rs` |
| Background work and textures | `src/jobs.rs`, `src/media.rs` |
| Sizes, colours and timings | `src/design.rs`, `src/motion.rs` |
| Servers, phones and cameras | `src/network.rs` |

A change to how an item is pressed, picked, opened or dragged belongs in
`view/item.rs`, so that every view gets it.

### The library

`jellyfiche-core` has no toolkit in it, so another interface could use it. It runs on
Linux only.

- Names are kept as the bytes the filesystem gave (`OsString`). Use
  `names::label` only to show them.
- Listing, search and watching report through channels. File jobs and
  `media::Decoder` block, so call them off the UI thread.
- Call `leftovers::set_record_path` once and `leftovers::clear` at startup, so
  that unfinished copies are cleaned up.
- Call `media::dispatch_worker` first thing in `main`, or give `media::Decoder`
  the path of the `jellyfiche-preview-worker` program.

## Threads and listing

The UI thread never touches the filesystem while drawing.

- A folder is listed in the background and shown in batches: 64 items first, so
  something appears quickly, then 256 at a time, then the final order.
- A folder shows at most 200,000 items or 16 MiB of names, and says so if there
  are more.
- Only the items in view are built. Previews are asked for as items come into
  view, and dropped from the queue as they leave it.
- One inotify watch follows the folder shown. Network filesystems don't report
  changes, so they are read again every 3 seconds.
- Work that's no longer wanted is dropped when it reports. A call already stuck
  in the kernel can't be stopped.

## File safety

These are promises. Don't weaken one without saying so to the person using Jellyfiche.

| Action | What Jellyfiche guarantees |
| --- | --- |
| Copy | Built under a hidden name, checked, written to disk, and only then given its real name. It never replaces an existing file |
| Move on one drive | A rename that never replaces, after checking the item is still the same one |
| Move between drives | A copy, then the originals are removed only if they're exactly as they were copied |
| Skipping an item | Only when the person says so. In a move, a skipped original and the folders it's in stay |
| Trash | The desktop's standard Trash, with the record written before the item moves |
| Restore | Refuses a name that's taken |
| Empty Trash | Removes only what was shown when asked, never follows links and never leaves the drive |
| Undo | Checks each item is the one it acted on. Stops rather than replace a file |
| Extract | Stays inside its own new folder and replaces nothing |
| Settings and bookmarks | Written to a new file, then swapped in, so they're never half written |
| Open | Programs are started directly, never through a shell |

More detail:

- Links are copied as links. Extended attributes, access lists, hard links and
  gaps in sparse files aren't kept.
- Hidden names are `.jellyfiche-<pid>-<n>.part` and `.jellyfiche-extract-<pid>-…`. The
  folders they're in are noted in `~/.local/state/jellyfiche/staging`. The next start
  removes only what a run that has ended left there.
- Undo is kept in memory for 32 actions and never saved, so Ctrl+Z can't undo
  something from an earlier session.
- Linux has no way to rename a file only if it's still the same one. Another
  program run by the same person could swap a file in between, and Jellyfiche can't
  prevent that.
- When a drop comes in, the desktop confirms it before Jellyfiche has copied anything.
  Never remove the source on that confirmation.

## Previews and their sandbox

A preview is made by a separate process: Jellyfiche itself, started with a worker
argument. The file could be harmful, so the process is locked down before it
reads anything:

- It gets the open file and nothing else: no environment, no other files.
- A seccomp filter refuses everything but a short list of system calls. It can't
  open files, use the network or start programs.
- It may use 512 MiB of memory, and 2 seconds for a picture at tile size or 5
  for a video or a large picture. After that it is killed.
- The main process takes at most 32 MiB of input for a picture and one image
  back, whose size it checks.

A preview is at most 512 pixels, 1,024 for large tiles on a sharp display, and
2,048 for Quick look. HDR video is converted to normal range.

| File | Read by |
| --- | --- |
| JPEG, PNG, WebP, GIF, JPEG XL | `skaera-decode` |
| HEIC and HEVC video | `heic-rs` |
| H.264 | `rust_h264` |
| AV1 | `rav1d` |
| VP8, VP9 | `image-webp`, `rusty_vp9` |
| MP4 and MOV containers | Jellyfiche's own reader, `mp4.rs` |
| MKV and WebM containers | `matroska-demuxer` |
| SVG, without linked or embedded pictures | `resvg` |
| Windows program icons | `object` and `image` |
| Album covers, AppImage icons, camera raw | `embedded.rs`, `raw_preview.rs` |

- A HEIC tile uses the small preview the camera stored, when there is one. The
  whole photo is read for larger sizes, up to 32 megapixels.
- From phones, cameras and servers, files are fetched two at a time, and one that
  failed isn't tried again. A video over 40 MB from a camera gets no preview.
- Previews are kept in `~/.cache/jellyfiche/thumbnails/v2/large`. Past 512 MB, the
  cache is trimmed to 384 MB. The desktop's shared cache is never touched.

## Archives

`extract.rs` reads archives, `archive_input.rs` joins ones in several parts, and
`archive.rs` makes them.

- Limits are 512 parts, 32 GiB in all, 8 GiB a file and 100,000 items. They
  protect against archives made to fill a disk.
- Paths that would leave the folder are refused, links included.
- An archive that needs a password fails with `PasswordNeeded` before anything
  is written. The window asks for it and tries again.
- Extracted files are readable by their owner alone, whatever the archive says.

## Working with the desktop

| Area | How it works |
| --- | --- |
| Drag and drop, clipboard | The desktop's standard file lists, with GNOME's way of marking cut files |
| Drives | UDisks2 |
| Phones, cameras and servers | GVfs, through the `gio` program |
| Recent | The desktop's shared history (`recently-used.xbel`) and the Downloads folder |
| Bookmarks | GTK's file, shared with GNOME's Files |
| Light or dark, accent, animations | The settings portal |
| Window buttons, header double click | GNOME's settings |
| Default apps | GIO, then the Open URI portal |
| Logging out | Held back through the inhibit portal while a file job runs |

`gio mount -o` runs while a window is open, to hear about phones coming and
going. It ends with the window.

## Screen readers

Skaera describes the window through AccessKit, which passes it to screen readers
over the desktop's accessibility bus. Its widgets carry their own role, name and
state, so most of the work is there.

When you add something to the window:

- Use a Skaera widget. If you must build an element yourself, give it an id and
  a role, and a name if it has no text.
- Name every icon-only button in `icon_label` (`src/view/controls.rs`).
- Name dialogs and lists.

A UI test checks that every button, tab, switch, radio button and heading has a
name and the right state.

Still to do:

- Read out an item's kind and size, whether it's cut, and its position in the
  folder.
- Name each side of a split view, and the window itself.
- Announce short messages, such as "Path copied".
- Extend the test to the file view, dialogs and menus.
- Go through the whole app with Orca. This hasn't been done yet.

## Command line and environment

`jellyfiche` opens Home and `jellyfiche <folder>` opens a folder. Arguments ending in
`-worker-v1` start a preview process, and those starting with `--measure` print
timings for `bench/`. Neither is for people.

| Variable | Effect |
| --- | --- |
| `JELLYFICHE_PRIVATE=1` | Doesn't read or write the preview cache |
| `JELLYFICHE_TOUCH=1` | Larger controls, sized for fingers |
| `SKAERA_NO_A11Y=1` | Turns off the description for screen readers |
| `SKAERA_SHM_FRAMES=1` | Sends frames through shared memory, for testing. Slower |
| `SKAERA_LINEAR_FRAMES=1` | Shares frames in a plain layout, for comparison |

Settings are in `~/.config/jellyfiche/settings`.

## Dependencies

- Skaera is one of its releases, the same in `Cargo.toml` and
  `crates/jellyfiche-core/Cargo.toml`. Changes to the toolkit, or to the crates it
  keeps in its own `vendor/`, are made there. To move to a newer release, change the
  tag in both and run `cargo check`.
- `Cargo.lock` pins everything else. Nothing is patched or vendored here.
- The build compiles no C or C++. Keep it so: choose Rust crates, and check that
  `readelf -d target/release/jellyfiche` lists only `libc`, `libm`, `libgcc_s` and the
  loader. The graphics driver is loaded when Jellyfiche starts.
- FFmpeg is used only to make sample files for the tests.

To try a change to Skaera here before it's released, add this to the end of
`Cargo.toml`, with Skaera checked out beside this repository. Don't commit it, or the
`Cargo.lock` it changes:

```toml
[patch."https://github.com/Mars7x/Skaera"]
skaera = { path = "../skaera/crates/skaera" }
skaera-decode = { path = "../skaera/crates/skaera-decode" }
```

Before a release, run `cargo audit`, check the linked libraries as above, and
review the licences. A new dependency whose licence asks for a notice needs its
text in `notices/`. The licence of `unrar-rs` is in `docs/licenses/`, and those
of the logos in `assets/LICENSE`.

## Known limits and workarounds

| Workaround | Why, and when it can go |
| --- | --- |
| Checking a name is free, then renaming plainly | ntfs-3g and some network drives refuse a rename that never replaces. Another program could take the name in between. Until they support it |
| New files under a hidden name | The same drives have no unnamed temporary files |

Not supported yet:

- Dragging items by touch, and pinching to zoom.
- Cut files from KDE's apps, which mark them in their own way.
- Files offered only through the file transfer portal, when dropped on Jellyfiche.
- Opening as the desktop's file manager when another app asks to show a file
  (the FileManager1 service).
- Holding back sleep during a file job. Only logging out is held back.

Not tested on real hardware: touchscreens, input methods, and losing power or a
drive in the middle of a job.
