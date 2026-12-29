# Engineering

How to build and test Jellyfiche, how its code is organised, and the promises it makes
about people's files. What Jellyfiche does is in [Using Jellyfiche](usage.md), and how it
looks is in [Design](design.md).

- [Building and testing](#building-and-testing)
- [How the code is organised](#how-the-code-is-organised)
- [Threads and listing](#threads-and-listing)
- [File safety](#file-safety)
- [Previews and their sandbox](#previews-and-their-sandbox)
- [Quick look's movement](#quick-looks-movement)
- [PDFs](#pdfs)
- [Playing video and sound](#playing-video-and-sound)
- [Archives](#archives)
- [Working with the desktop](#working-with-the-desktop)
- [Screen readers](#screen-readers)
- [Command line and environment](#command-line-and-environment)
- [Dependencies](#dependencies)
- [Known limits and workarounds](#known-limits-and-workarounds)

## Building and testing

Jellyfiche builds against [Skaera](https://github.com/Mars7x/Skaera), its UI toolkit,
at the release `Cargo.toml` names, which Cargo downloads.
The [README](../README.md#build-it-yourself) says how to build and install its
[Flatpak](#the-flatpak). To work on it, without Flatpak:

```sh
cargo build --release --locked           # the app: target/release/jellyfiche
cargo test --locked                      # files, archives, previews in the sandbox
cargo test --locked --features ui-tests  # the window, with no display needed
cargo test --locked -p jellyfiche-core         # the library alone
cargo clippy --locked --all-targets --no-deps -- -D warnings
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
| `crates/jellyfiche-player/` | Plays video and sound, with no toolkit in it |
| `tests/` | Tests of the preview processes with their sample files, and that no control is drawn by hand |
| `examples/` | Programs for working on it: `fixtures` makes the sample files, `bench` measures speed |
| `data/` | The desktop entry, what the desktop needs for the file picker, the app icon and the file type colours |
| `assets/` | Logos of operating systems |
| `packaging/flatpak/` | The Flatpak's manifest, and the crates it's built from |
| `bench/` | How to measure speed, and what times a single function |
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
| The file picker for other apps | `src/picker/` |
| Quick look, its seek bar and editing | `src/quick/` |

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
- One inotify watch follows the folder shown (`folder_watch.rs`). Network filesystems
  don't report changes, so they are read again every 3 seconds.
- Settings change in the window at once and are written on a thread, one after
  another. Closing waits for the last (`finish_saving`).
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
- Hidden names are `.jellyfiche-<run>-<n>.part` and `.jellyfiche-extract-<run>-…`. The
  folders they're in are noted in `~/.local/state/jellyfiche/staging`. The next start
  removes only what a run that has ended left there. A run going on holds a lock on
  `running-<run>` beside it: two Flatpaks can't see each other's processes.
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
2,048 for Quick look. A picture zoomed into gets up to 4,096, let go of once it's
whole again. HDR video is converted to normal range.

| File | Read by |
| --- | --- |
| JPEG, PNG, WebP, GIF, JPEG XL | `skaera-decode` |
| HEIC and HEVC video | `heic-rs` |
| H.264 | `rust_h264` |
| AV1 | `rav1d` |
| VP8, VP9 | `image-webp`, `rusty_vp9` |
| MP4 and MOV containers | Jellyfiche's own reader, `mp4.rs` |
| MKV and WebM containers | `matroska-demuxer` for what's in them, and `matroska.rs` for the packets |
| SVG, without linked or embedded pictures | `resvg` |
| Windows program icons | Jellyfiche's own reader, `exe_icon.rs`, and `image` |
| PDFs' first pages | `pdf.rs`, by the worker that draws them for Quick look |
| Album covers, AppImage icons, camera raw | `embedded.rs`, `raw_preview.rs` |

- A HEIC tile uses the small preview the camera stored, when there is one. The
  whole photo is read for larger sizes, up to 32 megapixels.
- A film cut short has a list of what's where that points past its end. It's opened
  again without the list, and what's there is looked for.
- A `.ts` is TypeScript or a recording, which its first bytes tell. A worker is only
  started for a recording. One needs H.264 for a preview.
- What's in an archive, a document, a spreadsheet, a package or a 3D model is read by a
  worker too (`reading.rs`), with 1 GiB of memory and 12 seconds. An archive in
  several parts is read in Jellyfiche itself, as a worker gets only one file.
- From phones, cameras and servers, files are fetched two at a time, and one that
  failed isn't tried again. A video over 40 MB from a camera gets no preview.
- Previews are kept in `~/.cache/jellyfiche/thumbnails/v2/large`. Past 512 MB, the
  cache is trimmed to 384 MB. The desktop's shared cache is never touched.

## Quick look's movement

- `src/quick/flight.rs` has how far Quick look is out of its file, and how far fingers
  have pulled it. `Browser::quick_origin` finds the file's picture in the folder. A
  search result, or a file that's mostly out of sight, has none, and Quick look fades.
- A PDF, a text or a song is laid out in its place and drawn where it is on its way
  (`float.rs`), then clipped to the window. A PDF opens on the folder's picture of its
  first page, as a sketch the size of the page, until the file is open.
- The file's own picture is hidden while Quick look has it, so it's never there twice.
- On its way out, it shows the folder's small picture. The large one, and those of the
  files on either side, wait until it's about there (`QuickView::once_there`), or
  they'd stall it.
- Closed, Quick look stays until it's back in its file. The folder has the keyboard and
  the pointer from the start, and opening the same file again turns it round.
- Fingers that come down on the seek bar are the bar's, wherever they go from there.
  `scrub.rs` has what they do: how far up they are decides how much time a point is
  worth. Elsewhere, the first 6 points say whether they
  pull it down, turn to the next file, or scroll.

## Long texts

`src/quick/text.rs` shows a text in blocks. Only those near what's in sight are laid
out, and the others' heights are guessed until they are. A guess put right above what's
in sight moves the page by as much, so the text you're reading stays where it is.

## PDFs

`jellyfiche-core`'s `pdf.rs` draws a PDF's pages with `hayro`, for Quick look.

- It has a worker of its own, locked down as the preview worker is but with 1 GiB of
  memory besides the file, which is mapped. The worker lives while the PDF is open, so
  what it has read, and its fonts, serve every page.
- `src/quick/leaves.rs` lays the pages out. Only those within a view of the one that
  shows are drawn and kept, the one in the middle first.
- A page gets 12 seconds. One that fails, or brings the worker down, stays blank, and
  the next starts the worker again.
- A page is painted in strips 512 pixels high, only those in sight or a screen away,
  so a tall page costs no more to scroll than a short one. A wheel or a finger slides
  them, and the window is only drawn again every quarter of a screen.
- Strips are written off the main thread into memory the graphics card draws from
  (Skaera's `MappedImagePool`). Copied as they came into view, each held up a frame.
- The same worker says where each letter is (`pdf_text.rs`), a page at a time once the
  pages in view are drawn. That's what is selected and copied.
- It says where the links are too (`pdf_links.rs`), and where each leads: a page, or an
  address. Only `http`, `https` and `mailto` ones count, as a PDF can hold any.
- A password goes to the worker over its input, never in its arguments, where other
  programs could read it. It's kept in memory while the preview is open, and nowhere
  else.
- A page that says fewer than 40 letters may be a scan. `scan.rs` finds the lines in a
  picture of it and reads each, with PaddleOCR's PP-OCRv6 tiny models, which `rten`
  runs. They are 6 MB, in `crates/jellyfiche-core/models/`, and built into the program.
  A worker of its own does it, on one thread, once the pages have been still for 0.4
  seconds, and closes when nothing is left to read.
- `scan.rs` reads columns one after the other, and lines that lean a little. It doesn't
  read upright lines or pages on their side.
- Zoomed, pages are stretched until it settles, then drawn afresh at their new size.
- A PDF beside the one that shows has its first page drawn, ready for a swipe. Out of
  sight, it keeps only the pages it was left at.
- `cargo run -p jellyfiche-core --release --example pdf 1800 FILE` times a PDF and says
  what its worker takes in memory. With `SCAN=1`, it reads each page as a scan too.

## Playing video and sound

`jellyfiche-player` plays what Quick look shows. `player.rs` keeps the time and picks the
frame, and each part below is on a thread of its own.

| Part | Where |
| --- | --- |
| Finding frames in a file, and seeking | `source.rs`, with `mp4.rs`, `avi.rs`, `flv.rs`, `stream.rs` (MPEG's) and `own.rs` (their sound) |
| Decoding by the video chip (V4L2) | `chip.rs` |
| Decoding by the processor | `soft.rs` |
| Choosing between the two | `decode.rs` |
| Sound, and speed without a change of pitch | `sound.rs`, `stretch.rs` |
| The desktop's sound server | `pulse.rs` |
| The small pictures a video is trimmed on | `strip.rs` |
| The frames round a finger on the seek bar | `reel.rs` |
| Subtitles | `subtitles.rs` |
| Trimming and turning without decoding | `trim.rs` |

- A frame goes from the video chip to the graphics chip without being copied, as a
  dma-buf, and Skaera draws it by itself: nothing else in the window is made again.
- The video chip is tried first. If it refuses, or fails before its first frame, the
  processor starts over from the same packets.
- Sound keeps the time and the picture follows it. With no sound, a clock does.
- Files that say when each frame is decoded and not when it's shown (AVI, and some
  MKV) set `Picture::unordered`: the earliest time goes to the next frame out.
- A frame can't be decoded without those since its keyframe, so going back is slow.
  While a finger is on the seek bar, `reel.rs` keeps the frames around it, made
  smaller, in 192 MB at the most, and lets go of them four seconds after. Those
  nearest the finger are kept sharper as well, up to 2,560 pixels, in 224 MB of their
  own. When the finger stays or lets go, the film's own frame takes over. Too fast to decode every frame, only keyframes are.
- No decoder keeps up with a flick across a whole film. `spread.rs` makes 128 pictures
  all over it while it plays, at most 960 pixels wide and about 100 MB together, and
  the nearest shows until the reel has a better one. They take half of the chip's
  time at the most, none while a finger waits for a frame or the film that plays has
  few ready (it would skip some), and are gone once it's closed.
  In a short film with few keyframes, frames between those are made too. Films on a
  phone or a share go without, as it reads all over the file.
- Keyframes follow each other through one decoder. Opening a chip's decoder again
  takes two or three times as long as a keyframe does. One that keeps its frames back
  is noticed, and opened again for each.
- Several decoders work at once under a finger, and share the chip. They take turns
  by `decode::Turn`: the frame waited for first, the seek bar's exact pictures last.
- The reel keeps every frame it decodes on its way to the finger's, so they show
  meanwhile and are there to go back to. Its order is the finger's frame, 0.4 seconds
  after it, the same frame sharp, a second on either side, then the rest.
- What's decoded on the way isn't thrown away because the finger goes fast, only when
  another keyframe is nearer. The frame that shows at the finger's time wins over one
  that begins nearer to it.
- Snapdragon's chip has four decoders at once at 4K and refuses the next. So one that
  starts again closes first, those for small pictures let go of theirs while a finger's
  frames are made, and all of them try again after an error.
- On the way to an exact frame, H.264 and H.265 frames that no other is made from
  aren't decoded.
- In a long MKV or WebM, `matroska.rs` finds the last keyframe by reading only what
  comes before each packet. With no index it halves the file until it's near. A film
  recorded as it was sent has no length, so its last packet's time is used.
- A point on the bar stands for seconds of a long film. So a press goes to the keyframe
  nearest it when that's within the same point, as it shows at once, and to the very
  frame when none is. The bar takes the time of the frame that shows (`Scrub::aim`) and
  opens round it.
- After a press, a frame that's merely near isn't shown for the first quarter second.
- Letting go of the bar goes to the very frame, with one near it shown until it's come.
  The bar stays where it was let go: what shows by then may be from further on.
- If the frame waited for can't come from what's decoded, it's looked for again from
  its keyframe. After an error the file is opened again, up to three times in ten
  seconds.
- The playhead and its time go on by themselves (`Bar`), evenly, and lean to the time
  of each frame as it shows. The controls are drawn again once a second.
- A pointer over the bar has the reel's decoder opened, so a press has a picture at
  once. A finger on the screen gives no such notice.
- The bar has 32 small pictures of the whole film, however wide it is (`strip.rs`).
  They come spread over all of it first and fade in, and once kept are there from the
  start. Quick look makes those of the videos on either side ahead, and no others.
  Opened up, the bar uses the frames `reel.rs` has.
- The thumbnail grows with the preview as it opens, and fades into the first frame. The
  controls' glass is drawn from the first of it, too faint to see, so its textures
  aren't made half way.
- A video that's left closes its player but keeps its last frame (`Still`), for the file on
  either side only. It shows until the video is open again and has come to that frame.
- How soon the exact frame comes depends on how far it is from its keyframe: a
  Snapdragon X decodes about 300 frames of 4K VP9 a second, and between 150 and 190 in
  HDR, so six seconds of that at 60 frames a second take about two. The frames on the
  way show until then.
- Trimming keeps the frames as they are. A part that begins between keyframes keeps
  those before it, and an edit list hides them. Both ends are moved to where a frame of
  the picture begins, and every track is cut there.
- An index can say it has thousands of millions of frames in a few bytes. No track has
  more than `SAMPLES`.
- After its last try fails, a player waits. Play, or going somewhere, opens it again.
- Unlike previews, this runs in Jellyfiche's own process. Its decoders are Rust, and one
  that panics ends its thread and the playing, and not the app.

To check a change, from `crates/jellyfiche-player` run an example on a film:

| Example | What it says |
| --- | --- |
| `measure` | How fast it decodes and seeks, and whether each seek is to the exact frame |
| `drag` | How well the picture keeps up with a finger on the seek bar, slow to very fast, both ways |
| `sweep` | The same along the whole bar, which in a long film is far faster, and for presses all over it |
| `clicks` | Clicks all along the bar as the film plays: how soon and how exactly each is there, and any that never are |
| `deep` | Going all over the bar, holding still to open it up, and moving by single frames: how much of the time the right one shows |
| `seeks` | Where a seek's time goes: finding the keyframe, reading it, decoding it |
| `frames` | How far its frames are from a reference made by another decoder |
| `watch` | Frames shown late, skipped or wrong while it plays |
| `listen` | A file's sound: its length, loudness and clock |
| `packets` | A film's packets, their times and keyframes |
| `broken` | Whether a damaged film can make it panic or hang |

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
| Default apps | GIO, through `gio`, then the Open URI portal |
| Logging out | Held back through the inhibit portal while a file job runs |
| Choosing files for other apps | A backend of the file chooser portal |

`gio mount -o` runs while a window is open, to hear about phones coming and
going. It ends with the window.

### The Flatpak

It's built offline from `packaging/flatpak/cargo-sources.json`. Run
`flatpak-sources` whenever `Cargo.lock` changes. It's a tool of Skaera's, installed with
`cargo install --git https://github.com/Mars7x/Skaera flatpak-sources`.

The builder runs with `--disable-rofiles-fuse`, because `fusermount` fails inside it on
Ubuntu. That only guards the builder's cache, which one module hardly needs.

Inside its sandbox, much is the same: Home, `/media`, `/mnt` and `/run/media`. What
isn't is in `crates/jellyfiche-core/src/outside.rs`, and does nothing otherwise:

- `/`, `/etc`, `/usr` and `/var` are the sandbox's own. The computer's are under
  `/run/host/root`. `reach` says where a path is read from, and `shown` how the user and
  other apps know it. Every path that comes in or goes out passes through one of them.
- `~/.var/app` is mounted apart from Home, and nothing can be renamed from one mount to
  another. `whole` reaches both through the computer's root, where they're in one piece,
  so what's put in the trash there goes to the user's own.
- `command` runs a program on the computer itself, and `app` starts one that stays.
  Programs in the sandbox know nothing of the user's apps, mounts or settings.
- `dirs.rs` gives the user's own folders for settings, previews and data, not the ones
  Flatpak makes, so what other apps share is shared.

### The file picker

`xdg-desktop-portal` finds the picker through `data/jellyfiche.portal`, which it looks
for only outside a sandbox: `jellyfiche --offer-picker` puts it there. D-Bus starts it as
`jellyfiche --portal` when an app first asks. It's a process of its own, apart from any
Jellyfiche window, and stops after five minutes with nothing asked.

- `request.rs` reads what an app asks. Everything in it comes from another program:
  a name can't lead to another folder, and what's malformed is passed over.
- `service.rs` answers over D-Bus. A request is always answered. A window that goes
  without choosing, or fails to open, has cancelled.
- `types.rs` tells file types by name, from the shared MIME database, and reads the
  start of a file only when its name says nothing.
- `found.rs` lists folders, Recent and searches, off the UI thread.
- `view.rs` and `card.rs` draw the window and the save form. Pictures are the file
  view's own (`Browser::paint_cached_frame`).

It opens in the folder the app suggests only if the app has used it more than once
(`usual::come_back_to`), as nothing says which website asks. Firefox suggests the folder
a website last used, and Desktop for a new one, so a new one starts on Recent.

A file that's there is replaced by the app, not by Jellyfiche, and only after the
picker has asked. Files saved together (`SaveFiles`) are numbered rather than asked
about.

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

`jellyfiche` opens Home and `jellyfiche <folder>` opens a folder. `jellyfiche --portal`
is the [file picker](#the-file-picker), started by the desktop. Arguments ending in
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

Before a release, sync the Flatpak's crates, run `cargo audit`, check the linked libraries as above, and
review the licences. A new dependency whose licence asks for a notice needs its
text in `notices/`. The licence of `unrar-rs` is in `docs/licenses/`, and those
of the logos in `assets/LICENSE`.

A release's page on GitHub is laid out as Skaera's and its other apps' are, by Skaera's
`tools/release-notes`, which the workflow runs as a tag is built. It reads the
release's entry in the changelog: a first paragraph that sums it up, then Added, Changed,
Removed and Fixed (a first release has one list of what's in it), Moving to this release,
and Known problems. What's under any other
heading stays in the changelog. The name, the line under it and what's needed come from
the README.

## Known limits and workarounds

| Workaround | Why, and when it can go |
| --- | --- |
| Checking a name is free, then renaming plainly | ntfs-3g and some network drives refuse a rename that never replaces. Another program could take the name in between. Until they support it |
| New files under a hidden name | The same drives have no unnamed temporary files |

Not supported yet:

- In Quick look: selecting in a plain text, and Cyrillic, Korean and Japanese in scans.
- In Quick look: H.264 with full colour (4:4:4), AV1 where the video chip has none,
  Windows Media Video, and video chips on Intel and AMD computers, where the processor
  decodes.
- Dragging items by touch, and pinching the files larger. Pinching in Quick look
  hasn't been tried on real hardware.
- Cut files from KDE's apps, which mark them in their own way.
- Files offered only through the file transfer portal, when dropped on Jellyfiche.
- Opening as the desktop's file manager when another app asks to show a file
  (the FileManager1 service).
- Holding back sleep during a file job. Only logging out is held back.

Not tested on real hardware: touchscreens, input methods, and losing power or a
drive in the middle of a job.
