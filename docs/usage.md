# Using Aera

How Aera works, from the user's side. For why it looks and moves as it does, see
[design.md](design.md).

## Keyboard

Every action works without F keys.

| Action | Keys |
| --- | --- |
| Open | Enter |
| Quick look (Left / Right step through) | Space |
| Properties | Alt+Enter |
| Back / Forward / Up a folder | Alt+Left / Alt+Right / Alt+Up, or the mouse's Back and Forward buttons |
| Edit the location | Ctrl+L, or click the path |
| Filter this folder | Start typing |
| Search this folder and its subfolders | Ctrl+F |
| Show hidden files | Ctrl+H |
| Bigger / smaller tiles, standard size | Ctrl+Plus / Ctrl+Minus or Ctrl+scroll, Ctrl+0 |
| Select all, add to selection | Ctrl+A, Ctrl+Space or Ctrl+click |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V |
| Rename (several chosen: rename them together) | Ctrl+R |
| New folder | Ctrl+Shift+N |
| Move to Trash | Delete |
| Undo / Redo | Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y |
| Context menu | Ctrl+M or the Menu key |
| Split view | Ctrl+\\ |
| Close split view, or the window | Ctrl+W |
| Close the window | Ctrl+Q |
| Keyboard shortcuts | Ctrl+? |

**Keyboard shortcuts** (Ctrl+?, or the main menu) lists them in sections: Browsing,
Files and Window, with a search field that filters them as you type. Menus show the
same keys beside their actions.

**Tab** and **Shift+Tab** move between the window's sections: the sidebar's header
(the main menu), the places, the header bar and the files. The arrows move within a
section. In the files, the arrows, Home, End and Page Up/Down move the selection, and
Shift extends it. In the sidebar, Up and Down move between places and Right goes into
the files.

A focus ring in the accent colour, just outside the item, marks where the keyboard is.
It fades after three seconds without a key press and comes back with the next one.

Open **About Aera** from the main menu for the version, recent changes and credits.
Choose **System details** and then **Copy** to include the displayed information in a bug report.

## Touch

On a touchscreen, tap to click and tap twice quickly to double-click. Drag a finger
to scroll; let go mid-swipe and the list coasts. Hold a finger still for half a
second for the item's menu. Only one finger is followed at a time.

## The window

From 600 points wide: a sidebar of places, titled Aera with the main menu (☰) at the
end of its header, and beside it the folder's header with the path, above the file
view.
Drag the header to move the window; double-click it to do what GNOME's title-bar
setting says (maximize by default). The window buttons follow GNOME's button layout.
The window remembers its size; the smallest is 320 × 320.

### Phone width

Narrower than 600 points, Aera works like a phone's file app:

- Two tabs along the bottom, **Recent** and **Browse**. Browse starts on the sidebar's
  list of places, full screen, in its sections (Folders, Bookmarks, Storage, Drives, Network), the
  filesystem and drives showing their free space.
- A folder is a page: Back at the top left (to the folder before, or to Browse), the
  folder's name centred in the header, the sort button at the right, and a field that
  searches the folder in place. Ctrl+L shows the path to type in. The main menu (☰) is
  on Browse's list of places.
- Pages slide in from the right and back out; changing tabs fades.
- Every dialog rises from the bottom as a sheet across the window: Settings (its pages
  as tabs along the bottom), Keyboard shortcuts, Properties, the forms (a new folder's
  name, Rename, Compress, renaming several items, signing in to a server) and
  questions such as Empty Trash. Tap above one to close it.
- There's no split view.

### Split view

**Ctrl+\\**, or **Split view** in the menu, shows a second folder beside the first;
Ctrl+\\ again closes it. Each pane has its own path, history, search and selection;
the one you last pressed in is in use, and the sidebar acts on it. Drag items between
panes to move them (Ctrl copies). Ctrl+W in the second pane closes the split; in the
first, it leaves the second pane's folder in its place. A file operation keeps running
when its pane closes, its progress moving to the pane that stays.

## Browsing

Click a folder to open it, or a file to open it in its default app. **Settings →
Behavior → Open items with** switches to double click, where a click selects.

- **Grid or list**, from the menu. The list has Name, Size, Modified and Type columns:
  click one to sort by it, again to reverse. Size and Modified drop out when narrow.
- **Tile size**: five sizes for every folder and both views, remembered.
- **The path** is buttons for the folders on the way, starting from Home, a drive, or
  `/`. Click the folder you're in, the empty bar after it, or press Ctrl+L to type a
  location; Enter goes, Escape cancels.
- **Selecting**: Ctrl+click toggles, Shift+click extends, and dragging from empty space
  draws a selection rectangle. A plain click doesn't highlight an item; dragging one selects it.
- **Selection mode**: press and hold an item for half a second to pick it and start
  selection mode, as on a phone. Every item gets a circle; a click picks or lets go of an
  item instead of opening it, and the arrows move without changing your picks. The header
  counts what's picked and has **Select all**; a bar at the bottom copies, cuts or
  trashes them, and **…** has the rest. The **×**, Escape, letting go of the last item or
  acting on them ends it. While the bar is up there's room for it under the last
  item, so nothing is hidden behind it. Holding and moving away drags as usual. It works on search
  results too, from whatever folder they're in; a new search ends it. At phone width
  the mode takes the header (the title and search field fold away) and its actions
  take the tab bar's place.
- **Live**: what changes in the folder, from Aera or anything else, shows at once.
  Network filesystems are checked every 3 seconds, as they don't report changes.

## Search

Start typing to filter the folder you're in. **Ctrl+F** searches its subfolders too
(or widens a typed search); results stream in, each showing the folder it's in.

Down reaches the results; the arrows move through them, Enter opens, Space shows
Quick look. Ctrl+A chooses every result, and Copy, Cut and Delete then act on them all.
Right-click a result for **Open item location** (its folder, with it selected), Open
with…, Properties, Copy path, Copy, Cut and Move to Trash. Escape ends the search.

Search reads names only, follows the hidden-files setting, stays on one drive and
doesn't follow folder links. It shows up to 1,000 matches and up to 48 folders deep,
saying what it skipped.

## Sorting

The sort menu in the header offers Alphabetical, Date modified, Size and File type, and
Reverse order; in Trash also Recently deleted, and in Downloads Recently downloaded.
Folders stay first and hidden items last, either way. A choice made there is for that
folder only, and the view glides items to their new places.

With no choice made: Downloads newest first, Trash most recently deleted, everywhere
else by name. **Settings → Sorting** sets the order for every folder without its own,
and **Custom folder orders → Reset** clears the per-folder choices.

## Copying and moving

Ctrl+C, Ctrl+X and Ctrl+V use the system clipboard, so they work with other file
managers. Cut items show dimmed until pasted.

- Folders copy whole; links inside are copied as links. Devices, sockets and pipes are
  refused.
- A copy appears under its real name only once complete, so a cancelled or failed copy
  leaves nothing behind. If Aera itself stops partway (killed, crashed, or the session
  ended), the half-built copy stays hidden, and the next start removes it.
- Moving within a drive renames. Moving to another drive copies, then removes only the
  originals still exactly as they were copied.
- Windows (NTFS) drives work too, including ones mounted with ntfs-3g.
- Pasting into the same folder makes a "(copy)". Pasted text becomes `Pasted
  text.txt`, an image `Pasted image` with its type's extension.
- When a paste or drop finishes, what it brought in is selected.

**Name clashes** are asked about once for the whole batch: **Skip** (several items
only), **Keep both** (a numbered name such as `Photo (2).jpg`), or **Replace** (the
existing items go to Trash; Undo brings them back). Cancel changes nothing.

### Drag and drop

Drag items onto a folder to move them there; hold Ctrl to copy. Dragging one of
several selected items drags them all, in a folder, search results and Recent alike,
shown as a stack with how many go on its corner; dragging any other item drags it alone and selects
it. Hold a drag over a folder, in
the view or the sidebar, for just over a second and it opens (its highlight fills, then
blinks), the drag carrying on, to drop deeper in. Press Ctrl during a drag to copy
instead of move; the stack shows a "+". Across drives they
copy unless Shift forces a move. Drag onto the sidebar to pin a folder. Drags to and
from other apps use the desktop's standard file drag. Let go where a drop would do
nothing, or press Escape, and the item glides back.

## File operations

Right-click an item for Open, Open with…, Quick look, Properties, Rename, Copy, Cut,
Compress…, Move to Trash, Copy path, Pin to sidebar and Open terminal here. Right-click
empty space for Paste, New folder, **New file…**, Copy location and the view's actions.

- **Open terminal here** uses `xdg-terminal-exec` when installed, otherwise the first
  of Ptyxis, Console, GNOME Terminal, Konsole, Xfce Terminal, Tilix, Alacritty, kitty,
  foot, WezTerm or xterm.
- **Open** uses the default app set in GNOME Settings → Default Apps; **Open with…**
  shows the desktop's app chooser.
- A click anywhere outside a menu closes it. Type an action's first letters to jump to
  it.

### Renaming several items

Choose several items and press Ctrl+R. **Replace** swaps text in their names;
**Pattern** builds new names from text and `[number]`, `[name]` and `[date]` pieces,
keeping extensions. A preview shows every new name and refuses empty, clashing or
invalid ones. One Ctrl+Z undoes the whole rename.

### Progress

An operation that takes more than a moment shows a card in the bottom-right corner with
a bar, what's done ("1 of 3, 1.2 of 3.4 GB") and, after two seconds, the time left.
**Cancel** stops that job only. Jobs run side by side, each with its own card. In the
destination, items on their way show dimmed with their own bar, turning into the real
item the moment each is complete.

Closing the window while a job runs asks first: **Close when done** keeps it open until
every job has finished, then closes; **Stop and close** stops them, removing anything half
copied, and closes; **Keep open** carries on. While a job runs, GNOME asks before logging
out or switching user.

Cards rise into the corner. Finished, the card says what happened, with a small picture
of the item it acted on, a green tick popping in on it, and **Undo**. A line along its
bottom drains over four seconds, then it slides away; while the pointer is on it the
line stops, and it stays. A job that fails says so there instead, a red mark on the
picture, and stays until closed; **Details** shows the error in full.

### Undo

Ctrl+Z undoes up to 32 operations done since Aera opened, and Ctrl+Shift+Z or Ctrl+Y
redoes them. Undo covers
renames, moves, Trash, restore, copies, pastes, new files and folders, and archives.
Undoing something created sends it to Trash rather than deleting it. An item that has
gone since, or has another in its place, is skipped: there's nothing to undo for it,
and when nothing at all is left to undo, Ctrl+Z does nothing and says nothing. Where
undoing would overwrite something, it stops and says why. A fresh start has nothing to
undo, so Ctrl+Z never reaches into an earlier session.

### Trash

Delete, or **Move to Trash**, moves items to the Trash; the next item is then selected.
Open **Trash** in the sidebar to browse it, and **Restore to original location** from
an item's menu; if that name is taken, restore stops and keeps both. **Empty Trash…**
asks first and can't be undone; it removes everything, however big, such as a
build folder of hundreds of thousands of files.

## Archives

Archives (zip, rar, 7z, tar and its compressed forms, gz, xz, zst and the like) show as
folders with a zip. Click one, or choose **Extract here**, to extract it into a new
folder beside it; nothing is overwritten. **Open with…** still opens it in another app.
While an archive is made or extracted, its tile's zip closes or opens with the work.

| Format | Support |
| --- | --- |
| ZIP / ZIPX | Stored, Deflate, Deflate64, Bzip2 |
| 7z | LZMA/LZMA2, PPMd, Bzip2, Deflate, solid archives |
| RAR / RAR5 | Including solid and multipart sets |
| TAR | Plain, gzip, xz, bzip2, Zstandard, LZMA, LZ4 |
| GZ / XZ / BZ2 / ZST / LZMA / LZ4 | One file, inside a new folder |

An archive with a password (ZIP with AES or ZipCrypto, 7z, RAR) asks for it before
extracting, and asks again if it's wrong.

For multipart sets, keep every part together and open any one. Not supported:
sparse TAR files, RAR file-copy records, ZIP64 in `.z01` sets. Limits: 512
parts, 32 GiB in and out, 8 GiB per file, 100,000 entries. Extracted items are private
to you; owners and original times aren't restored.

**Compress…** on a selection makes a **ZIP** or **tar.zst Fast** archive in the same
folder, leaving the originals untouched.

## Previews

Folders show up to six miniatures of what's inside, pictures first, in the folder's own
order. Standard folders (Documents, Downloads and the rest) wear their icon. Every file
has a coloured type pill.

Previews are made for JPEG, PNG, WebP, GIF, JPEG XL, HEIC, video (H.264, HEVC including HDR,
AV1, VP8/VP9, Motion JPEG, MPEG transport streams), static SVG, icons in Windows
programs and AppImages, album art in music files, and the preview stored in camera raw
files (DNG, CR2, NEF, ARW and other TIFF-based formats). A video shows a frame about a
third of the way in, skipping flat frames, unless it has cover art or a poster time.
HDR video (HLG and PQ) is shown tone-mapped to standard range.

All decoding runs in sandboxed worker processes. Thumbnails are cached in
`~/.cache/aera/thumbnails/v2/large`, up to 512 MB, separate from other apps.
**Settings → Display → Thumbnails** turns previews off.

## Places and drives

The sidebar lists Home and Recent; **Folders** (your XDG folders, and Projects if there
is one); **Bookmarks** (GTK bookmarks); **Storage** (Trash, and the filesystem with its
free space); then **Drives** and **Network** when there are any.

- **Pin to sidebar** (a folder's menu, or drag it onto the sidebar) adds a GTK bookmark,
  which GNOME Files shows too. **Unpin from sidebar** removes it.
- **Drives** come from UDisks2: removable drives, and internal volumes the system isn't
  using (another OS's partition, for one). Each shows what it is, and an installed
  system's logo where one is recognised. Click one to mount and open it; a locked one
  asks for its passphrase. **Eject** unmounts and locks it so it's safe to unplug;
  internal volumes offer **Unmount**.
- **Phones and cameras** show under Drives, through GVfs: Android phones (MTP), cameras,
  and iPhones, whose photos open from the phone's own storage (DCIM) and whose apps'
  documents are named after their apps.
- **Disk images** (`.img`) open read-only, as GNOME's Disk Image Mounter does, and show
  under Drives until ejected.
- **Network**: type `smb://`, `sftp://` (or `ssh://`), `ftp://` or `davs://` addresses
  into the location bar to connect through GVfs. Logins and questions are asked in a
  dialog; passwords go straight to GVfs.

## Recent

**Recent** shows files opened lately, in Aera or any app using the desktop's shared
history (Flatpak apps' included), and files downloaded in the last 30 days. Each says
how it arrived: **Opened**, **Downloaded** (a browser saved it) or **Captured** (a
screenshot or screen recording not yet opened). An archive extracted in Aera shows as
its folder.

The newest are cards; the rest follow in a list under **Today**, **Yesterday**,
**Past week** and **Earlier**, each item with its folder under its name. Recent updates while it's
shown, and works with the keyboard as a folder does. Right-click an item for Open
with…, **Open item location**, Properties and Copy path. Ctrl+click and Shift+click
choose several items, Ctrl+A all of them, and Escape or a click between items none,
to drag them together, or copy and cut them with Ctrl+C and Ctrl+X. Holding an item
starts selection mode, as in a folder; its bar copies, cuts or trashes the picked items.

To keep a place's files out of Recent, choose **Hide from Recent** in its menu; Settings
→ Privacy lists hidden places. Recent follows GNOME's file history setting, which
Settings → Privacy can turn off.

## Quick look and Properties

**Quick look** (Space) shows a large preview: pictures, a video's frame, the start of a
text file, or a large icon. Left and Right step through the folder; Enter opens; Space or
Escape closes.

**Properties** (Alt+Enter) shows name, location, kind, size, modified time,
permissions, owner and the free space on its drive; a folder's size is counted in the
background. With several items chosen, it totals them all. For the top of a drive it
shows how full the drive is.

## Settings

Open Settings from the main menu. Its pages:

- **Display**: Thumbnails; File extensions (hidden by default); Hidden files (also
  Ctrl+H).
- **Behavior**: Open items with single click (default) or double click.
- **Sorting**: Default sort order; Custom folder orders, with Reset.
- **Sidebar**: a switch for each standard folder found (Desktop, Public and Templates
  start off). Turning one off only hides it.
- **Privacy**: GNOME's file history, and places hidden from Recent.

Click anywhere on a row to flip its switch. Settings reopens on the page it was last on
and saves at once.

## Light, dark and accent

Aera follows the desktop's light or dark preference and accent colour through the XDG
settings portal, live, from the first frame. Aera matches the accent to the nearest
folder palette and uses the shade for the current theme. Turning off animations
in GNOME makes everything in Aera happen at once.

## Screen readers

Aera describes its window to screen readers such as Orca through AccessKit. Every
control is named and says what it is and its state: the window buttons, the header,
the sidebar (a landmark with headings, each place a list item saying whether it's
the one shown), the path bar, Settings' switches, choices and pages, and the phone
layout's tabs. The file view is a grid (or a list) of items named after their files,
and says which item the keyboard is on as it moves. Text fields, dialogs, alerts and
menus are named, and a job's card is announced as it comes. What's left is in
[accessibility-plan.md](accessibility-plan.md).

## Environment variables

| Variable | Effect |
| --- | --- |
| `AERA_PRIVATE=1` | Don't read or write the thumbnail cache |
| `AERA_TOUCH=1` | Larger, touch-sized controls (doesn't enable touch input) |
| `SKAERA_NO_A11Y=1` | Don't describe the window to screen readers |
| `SKAERA_SHM_FRAMES=1` | Hand frames to the compositor through shared memory instead of dma-bufs (slower; for testing) |
| `SKAERA_LINEAR_FRAMES=1` | Share frames laid out row by row instead of in the GPU's tiled layout (for comparison) |
