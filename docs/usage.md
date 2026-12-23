# Using Aera

This guide says what Aera does and how to use it. For why it looks and moves
as it does, see [design.md](design.md).

## Contents

- [The window](#the-window)
- [Keyboard](#keyboard)
- [Touch](#touch)
- [Browsing](#browsing)
- [Search](#search)
- [Sorting](#sorting)
- [Copying and moving](#copying-and-moving)
- [File operations](#file-operations)
- [Archives](#archives)
- [Previews](#previews)
- [Places and drives](#places-and-drives)
- [Recent](#recent)
- [Quick look and Properties](#quick-look-and-properties)
- [Settings](#settings)
- [Light, dark and accent](#light-dark-and-accent)
- [Screen readers](#screen-readers)
- [Environment variables](#environment-variables)

## The window

Run `aera` to open Aera on your Home folder, or `aera <folder>` to open a
folder.

In a window 600 points wide or more you see:

- **the sidebar** on the left, with your places. Its header says Aera and holds
  the main menu (☰).
- **the header** above the files, with Back, Forward and the path.
- **the file view**, with the folder's contents.

A point is Aera's unit of size. It is one pixel at 100% scale, and grows with
the display's scale.

Drag the header to move the window. Double-click it to do what GNOME's
title-bar setting says (maximize, by default). The window buttons follow
GNOME's button layout. The window remembers its size. The smallest is 320 by
320 points.

Open **About Aera** from the main menu to see the version, recent changes and
credits. Choose **System details**, then **Copy**, to paste them into a bug
report.

### Phone width

Narrower than 600 points, Aera works like a phone's file app:

- Two tabs run along the bottom: **Recent** and **Browse**.
- Browse starts on the list of places, full screen. It has the same sections
  as the sidebar (Folders, Bookmarks, Storage, Drives, Network). The main menu
  (☰) is here too.
- Each folder is a page. Its header has Back at the top left, the folder's name
  in the middle and the sort button at the right. A search field below it
  searches the folder. Press Ctrl+L to type a path.
- Pages slide in from the right and back out. Changing tabs fades.
- Every dialog rises from the bottom as a sheet across the window. Tap above a
  sheet to close it. Settings shows its pages as tabs along the sheet's bottom.
- There's no split view.

### Split view

Press **Ctrl+\\**, or choose **Split view** in the main menu, to show a second
folder beside the first. Press Ctrl+\\ again to close it.

- Each pane has its own path, history, search and selection.
- The pane you last clicked in is the one in use. The sidebar acts on it.
- Drag items between panes to move them. Hold Ctrl to copy.
- Ctrl+W in the second pane closes the split. In the first pane, it closes the
  first and keeps the second.
- A copy or move keeps running when its pane closes. Its progress moves to the
  pane that stays.

## Keyboard

No action needs an F key: many laptops hide them behind Fn.

### Browsing

| Action | Keys |
| --- | --- |
| Open | Enter |
| Quick look (Left and Right step through the folder) | Space |
| Properties | Alt+Enter |
| Back | Alt+Left, or the mouse's Back button |
| Forward | Alt+Right, or the mouse's Forward button |
| Up a folder | Alt+Up |
| Type a location | Ctrl+L, or click the path |
| Filter this folder | Start typing |
| Search this folder and its subfolders | Ctrl+F |
| Show hidden files | Ctrl+H |
| Bigger tiles | Ctrl+Plus, or Ctrl+scroll up |
| Smaller tiles | Ctrl+Minus, or Ctrl+scroll down |
| Standard tile size | Ctrl+0 |

### Files

| Action | Keys |
| --- | --- |
| Select all | Ctrl+A |
| Add to the selection | Ctrl+Space, or Ctrl+click |
| Clear the selection | Escape |
| Copy, Cut, Paste | Ctrl+C, Ctrl+X, Ctrl+V |
| Rename (with several chosen, rename them together) | Ctrl+R |
| New folder | Ctrl+Shift+N |
| Move to Trash | Delete |
| Undo | Ctrl+Z |
| Redo | Ctrl+Shift+Z, or Ctrl+Y |
| Context menu | Ctrl+M, or the Menu key |

### Window

| Action | Keys |
| --- | --- |
| Split view | Ctrl+\\ |
| Close split view, or the window | Ctrl+W |
| Close the window | Ctrl+Q |
| Keyboard shortcuts | Ctrl+? |

**Keyboard shortcuts** (Ctrl+?, or the main menu) lists these keys in three
sections: Browsing, Files and Window. Type in its search field to filter them.
Menus show the same keys beside their actions.

### Moving around with the keyboard

- **Tab** and **Shift+Tab** move between the window's sections: the sidebar's
  header (with the main menu), the places, the header bar and the files. You
  come back to a section where you left it.
- **The arrows** move within a section:
  - In the files, the arrows, Home, End, Page Up and Page Down move the
    selection. Hold Shift to extend it.
  - In the sidebar, Up and Down move between places. Right goes into the files.
  - Elsewhere, such as the header bar or a dialog, an arrow moves to the
    nearest control in that direction on screen.
- **Escape** clears the selection. With nothing selected, it closes what's open
  or goes back.
- In a dialog, Tab goes round its controls. It skips Close, which is for the
  pointer.

A focus ring shows where the keyboard is. It's a line in the accent colour,
just outside the item. It fades after three seconds without a key press, and
comes back with the next one.

## Touch

On a touchscreen:

- Tap to click. Tap twice quickly to double-click.
- Drag a finger to scroll. Let go mid-swipe and the list keeps gliding.
- Swipe right to go back and left to go forward (see
  [Swiping back and forward](#swiping-back-and-forward)).
- Hold a finger still for half a second to open the item's menu.
- Aera follows one finger at a time. There's no pinch to zoom, and you can't
  drag items by touch yet.

## Swiping back and forward

Swipe across the files with two fingers on a touchpad, or one on a touchscreen:

- **Right** goes back. The folder and its header follow your fingers and
  uncover the one before it, as you left it.
- **Left** goes forward again. The next folder comes in over this one with your
  fingers.

Let go past half way, or flick, and you're there. Let go sooner and nothing
changes.

In a split view, the pane under your fingers is the one that moves. In a narrow
window the whole page moves, and swiping right from the first folder leads to
Browse. While you're searching, selecting or have a dialog open, swipes do
nothing.

## Browsing

Click a folder to open it, or a file to open it in its default app. To open
with a double click instead, choose **Settings → Behaviour → Open items with →
Double click**. A single click then selects.

- **Grid or list.** Choose from the main menu. The list has Name, Size,
  Modified and Type columns. Click a column to sort by it, and again to reverse.
  Size and Modified hide when the window is narrow.
- **Tile size.** Five sizes. One size applies to every folder and both views,
  and Aera remembers it.
- **The path** is a row of buttons, one for each folder on the way. It starts
  from Home, a drive or `/` (the top of the filesystem). To type a location,
  click the folder you're in, click the empty space after it, or press Ctrl+L.
  Enter goes there. Escape cancels.
- **Selecting.** Ctrl+click adds or removes an item. Shift+click selects a
  range. Drag from empty space to draw a selection box. A plain click doesn't
  highlight an item. Dragging an item selects it.
- **Live updates.** Changes to the folder show at once, whether Aera or another
  program made them. Network folders don't report changes, so Aera checks them
  every 3 seconds.

### Selection mode

Selection mode works as on a phone. Press and hold an item with the mouse
for half a second to pick it and start the mode.

- Every item shows a circle. A click picks an item, or lets it go, instead of
  opening it.
- The arrows move without changing what's picked.
- The header counts what's picked and has **Select all**.
- A bar at the bottom copies, cuts or moves the picked items to Trash. **…**
  has the other actions.
- The mode ends with **×**, Escape, letting go of the last item, or acting on
  the items.
- Holding an item and moving away drags it, as usual.
- It works on search results and in Recent too. A new search ends it.
- At phone width, the mode takes over the header, and its actions replace the
  tab bar.

## Search

Start typing to filter the folder you're in. Press **Ctrl+F** to search its
subfolders too, or to widen a search you've typed. Results appear as they're
found. Each one shows the folder it's in.

- Press Down to reach the results. The arrows move through them.
- Enter opens a result. Space shows it in Quick look.
- Ctrl+A chooses every result. Copy, Cut and Delete then act on them all.
- Right-click a result for **Open item location** (its folder, with it
  selected), **Open with…**, **Properties**, **Copy path**, **Copy**, **Cut**
  and **Move to Trash**.
- Escape empties the search field, then closes the search.

Search looks at names only, not at what's inside files. It follows the
hidden-files setting. It stays on one drive and doesn't follow links to other
folders. It shows up to 1,000 matches, up to 48 folders deep, and says what it
skipped.

## Sorting

The sort button in the header offers **Alphabetical**, **Date modified**,
**Size** and **File type**, and **Reverse order**. Trash also offers
**Recently deleted**, and Downloads **Recently downloaded**.

- Folders always come first and hidden items last.
- A choice made with the sort button is for that folder only. Items glide to
  their new places.
- With no choice made, Downloads shows the newest first, Trash the most
  recently deleted first, and every other folder sorts by name.
- **Settings → Sorting → Default sort order** sets the order for every folder
  without its own.
- **Settings → Sorting → Custom folder orders → Reset** clears the choices made
  for single folders.

## Copying and moving

Ctrl+C, Ctrl+X and Ctrl+V use the system clipboard, so they work with other
file managers too. Cut items look dimmed until you paste them.

- Folders copy with everything inside. Links inside them are copied as links.
- Devices, sockets and pipes (special files that aren't documents) are refused.
- A copy appears under its real name only once it's complete. A cancelled or
  failed copy leaves nothing behind. If Aera itself stops partway (killed,
  crashed, or you logged out), the unfinished copy stays hidden, and Aera
  removes it next time it starts.
- Moving within one drive just renames. Moving to another drive copies, then
  deletes only the originals that are still exactly as they were copied.
- Windows (NTFS) drives work too, including ones mounted with ntfs-3g.
- Pasting into the same folder makes a copy named "(copy)".
- Pasted text becomes a file named `Pasted text.txt`. A pasted image becomes
  `Pasted image`, with its type's extension.
- When a paste or drop finishes, what it brought in is selected.

### Name clashes

When items with the same names are already there, Aera asks once for the
whole batch:

- **Skip** leaves those items out (offered only for several items).
- **Keep Both** gives the new ones numbered names, such as `Photo (2).jpg`.
- **Replace** moves the existing items to Trash. Undo brings them back.
- **Cancel** changes nothing.

### Drag and drop

- Drag items onto a folder to move them there. Hold Ctrl to copy instead; the
  dragged stack shows a "+". You can press or let go of Ctrl during the drag.
- Between drives, items copy. Hold Shift to move them.
- Dragging one of several selected items drags them all. They show as a stack,
  with a count on its corner. Dragging an item that isn't selected drags it
  alone, and selects it.
- Hold a drag over a folder, in the view or the sidebar, for just over a
  second, and the folder opens. Its highlight fills, then blinks. The drag goes
  on, so you can drop deeper in.
- Drag a folder onto the sidebar to pin it there.
- Drags to and from other apps use the desktop's standard file drag.
- Let go where a drop would do nothing, or press Escape, and the items glide
  back.

## File operations

Right-click an item for **Open**, **Open with…**, **Quick look**,
**Properties**, **Rename**, **Copy**, **Cut**, **Compress…**, **Move to Trash**,
**Copy path**, **Pin to sidebar** and **Open terminal here**.

Right-click empty space for **Paste**, **New folder**, **New file…**, **Copy
location** and the view's choices.

- **Open** uses the default app set in GNOME Settings → Default Apps.
  **Open with…** shows the desktop's app chooser.
- **Open terminal here** uses `xdg-terminal-exec` if it's installed. Otherwise
  it uses the first terminal it finds of Ptyxis, Console, GNOME Terminal,
  Konsole, Xfce Terminal, Tilix, Alacritty, kitty, foot, WezTerm and xterm.
- In a menu, type the first letters of an action to jump to it. A click
  anywhere outside a menu closes it.

### Renaming several items

Choose several items and press Ctrl+R. There are two ways to rename them:

- **Replace** swaps one piece of text for another in every name.
- **Pattern** builds new names from your text and the pieces `[number]`,
  `[name]` and `[date]`. Extensions are kept.

A preview shows every new name. It refuses names that are empty, clash, or
can't be used. One Ctrl+Z undoes the whole rename.

### Progress

A job that takes more than a moment shows a card in the bottom-right corner.

- The card has a bar and what's done so far, such as "1 of 3, 1.2 of 3.4 GB".
  After two seconds it shows the time left.
- **Cancel** stops that job only. Jobs run side by side, each with its own card.
- In the destination, items on their way look dimmed, with their own bar. Each
  becomes the real item as soon as it's complete.
- When a job is done, the card says what happened, with a small picture of the
  item and **Undo**. A line along its bottom runs down over four seconds, then
  the card slides away. While the pointer is on the card, it stays.
- When a job fails, the card says so and stays until you close it.
  **Details** shows the full error.

If you close the window while a job runs, Aera asks first:

- **Close When Done** waits for every job to finish, then closes.
- **Stop and Close** stops them, removes anything half copied, and closes.
- **Keep Open** carries on.

While a job runs, GNOME asks before you log out or switch user.

### Undo

Ctrl+Z undoes up to 32 operations. Ctrl+Shift+Z or Ctrl+Y redoes them.

- Undo covers renames, moves, Trash, restoring from Trash, copies, pastes, new
  files and folders, and archives.
- Undoing something Aera created moves it to Trash. It isn't deleted.
- If an item has gone since, or another item has taken its place, Aera skips
  it. When nothing is left to undo, Ctrl+Z does nothing.
- If undoing would overwrite something, Aera stops and says why.
- Undo only covers what you did since Aera opened. It never reaches into an
  earlier session.

### Trash

- Delete, or **Move to Trash**, moves items to the Trash. The next item is then
  selected.
- Open **Trash** in the sidebar to see what's in it.
- To put an item back, choose **Restore to original location** from its menu.
  If that name is taken, Aera stops and keeps both.
- **Empty Trash…** asks first, and can't be undone. It removes everything, even
  a folder of hundreds of thousands of files.

## Archives

An archive is one file that holds many, often compressed: a ZIP, for example.
Aera shows archives as folders with a zip on them.

- Click one, or choose **Extract here**, to extract it into a new folder beside
  it. Nothing is overwritten.
- **Open with…** still opens it in another app.
- While an archive is made or extracted, the zip on its tile closes or opens.

| Format | What's supported |
| --- | --- |
| ZIP, ZIPX | Stored, Deflate, Deflate64, Bzip2 |
| 7z | LZMA and LZMA2, PPMd, Bzip2, Deflate, solid archives |
| RAR, RAR5 | Including solid archives and sets in several parts |
| TAR | Plain, or compressed with gzip, xz, bzip2, Zstandard, LZMA or LZ4 |
| GZ, XZ, BZ2, ZST, LZMA, LZ4 | One file, extracted into a new folder |

- **Passwords.** For an archive with a password (ZIP with AES or ZipCrypto, 7z,
  RAR), Aera asks for it before extracting, and asks again if it's wrong.
- **Archives in several parts.** Keep every part in the same folder, and open
  any one of them.
- **Not supported:** sparse TAR files, RAR file-copy records, and ZIP64 in
  `.z01` sets.
- **Limits:** 512 parts, 32 GiB in and out, 8 GiB for one file, and 100,000
  entries.
- Extracted items are private to you: only you can read them. Their original
  owners and times aren't restored.

**Compress…** makes an archive of the selected items in the same folder. The
originals stay as they are. Choose **ZIP**, which every system can open, or
**tar.zst Fast**, which uses fast Zstandard compression.

## Previews

- Folders show up to six small pictures of what's inside, pictures first, in
  the folder's own order.
- Standard folders, such as Documents and Downloads, show their own icon.
- Every file has a coloured label with its type.

Aera makes previews of:

- **pictures:** JPEG, PNG, WebP, GIF, JPEG XL, HEIC, and SVG drawings (not
  pictures they link to or hold inside);
- **videos:** H.264, HEVC (including HDR), AV1, VP8, VP9 and Motion JPEG, in
  MP4, MOV, M4V, MKV, WebM and MPEG transport streams (`.m2ts`, `.mts`,
  `.mpeg`, `.mpg`);
- **album art** in music files;
- **program icons** in Windows programs (`.exe`) and AppImages;
- **camera raw files** (DNG, CR2, NEF, ARW and other formats built on TIFF),
  from the preview the camera stores in them.

A video shows a frame about a third of the way in, skipping blank frames. If
the video has cover art or a chosen poster time, Aera shows that instead. HDR
(high dynamic range) video, in HLG or PQ, is converted to normal range for the
preview.

All decoding runs in sandboxed worker processes, which can't open files or
reach the network. Aera keeps its own thumbnail cache in
`~/.cache/aera/thumbnails/v2/large`, up to 512 MB. It doesn't share the cache
other apps use.

To turn previews off, switch off **Settings → Display → Thumbnails**.

## Places and drives

The sidebar lists:

- **Home** and **Recent**;
- **Folders**: your standard folders (Documents, Downloads, Music and the
  rest), and Projects if you have one;
- **Bookmarks**: folders you've pinned;
- **Storage**: Trash, and the filesystem with its free space;
- **Drives** and **Network**, when there are any.

### Bookmarks

**Pin to sidebar** (in a folder's menu, or drag the folder onto the sidebar)
adds a bookmark. GNOME's Files app shows the same bookmarks. **Unpin from
sidebar** removes it.

### Drives

Aera lists drives through UDisks2, the system service that manages disks.
Drives are removable drives, and internal ones the system isn't using (another
operating system's partition, for example).

- Each drive shows what it is. If it holds an installed system Aera recognises,
  it shows that system's logo.
- Click a drive to mount it (make it readable) and open it.
- An encrypted drive asks for its passphrase.
- **Eject** unmounts and locks a removable drive, so it's safe to unplug.
  Internal drives offer **Unmount**.
- **Disk images** (`.img` files) open read-only, as GNOME's Disk Image Mounter
  does. They show under Drives until you eject them.

### Phones and cameras

Phones and cameras show under Drives. Aera reaches them through GVfs, GNOME's
service for devices and network shares.

- Android phones connect over MTP, the protocol phones use for file transfer.
- Cameras connect through gphoto2, GVfs's camera support.
- An iPhone's photos open from its own storage (DCIM). Its apps' documents are
  named after their apps.

### Network

Type an address into the location bar (Ctrl+L) to connect to a server through
GVfs. Aera takes `smb://`, `sftp://` (or `ssh://`), `ftp://`, `ftps://`,
`dav://` and `davs://` (or `webdav://`), `afp://` and `nfs://` addresses.

If the server asks for a login, or asks a question, Aera shows a dialog. Your
password goes straight to GVfs.

## Recent

**Recent** shows:

- files opened lately, in Aera or any app that records the desktop's shared
  file history (Flatpak apps included);
- files downloaded in the last 30 days.

Each item says how it arrived: **Opened**, **Downloaded** (a browser saved it)
or **Captured** (a screenshot or screen recording you haven't opened yet). An
archive you extracted in Aera shows as its folder.

The newest items are large cards. The rest are in a list under **Today**,
**Yesterday**, **Past week** and **Earlier**, each with its folder under its
name. Recent updates while it's shown.

Recent works like a folder:

- The keyboard moves through it as in a folder.
- Right-click an item for **Open with…**, **Open item location**,
  **Properties** and **Copy path**.
- Ctrl+click, Shift+click and Ctrl+A choose items. Escape, or a click between
  items, clears the choice.
- Drag chosen items together, or copy and cut them with Ctrl+C and Ctrl+X.
- Hold an item to start selection mode.

To keep a place's files out of Recent, choose **Hide from Recent** in its menu.
**Settings → Privacy** lists the hidden places. Recent follows GNOME's file
history setting, which **Settings → Privacy → File history** turns on or off.

## Quick look and Properties

**Quick look** (Space) shows a large preview: a picture, a video's frame, the
start of a text file, or a large icon.

- Left and Right step through the folder.
- Enter opens the item.
- Space or Escape closes Quick look.

**Properties** (Alt+Enter) shows an item's name, location, kind, size, date
modified, permissions, owner, and the free space on its drive.

- A folder's size is counted in the background.
- With several items chosen, it adds them all up.
- For the top folder of a drive, it shows how full the drive is.

## Settings

Open **Settings** from the main menu. It saves each change at once, and opens
again on the page you last used.

| Page | Settings |
| --- | --- |
| Display | Thumbnails; File extensions (hidden by default); Hidden files (also Ctrl+H) |
| Behaviour | Open items with a single click (the default) or a double click |
| Sorting | Default sort order; Custom folder orders, with Reset |
| Sidebar | A switch for each standard folder found. Desktop, Public and Templates start off. Turning one off only hides it |
| Privacy | File history (GNOME's setting); places hidden from Recent |

Click anywhere on a row to flip its switch.

## Light, dark and accent

Aera follows the desktop's light or dark style and its accent colour, and
changes with them at once. It reads them through the XDG settings portal, the
standard way desktop apps ask for these settings.

Folders take the palette nearest to the accent colour, in a shade for the
current style.

If you turn off animations in GNOME's settings, everything in Aera happens at
once.

## Screen readers

Aera describes its window to screen readers, such as Orca, through AccessKit,
a library for accessibility.

- Every control has a name, and says what it is and its state.
- The sidebar is a landmark (a region a screen reader can jump to), with
  headings. Each place says whether it's the one shown.
- The file view is a grid, or a list, of items named after their files. It
  says which item the keyboard is on as it moves.
- Text fields let a screen reader follow the caret and read what's selected.
- Dialogs, alerts and menus are named. A job's card is announced when it
  appears.

What's left to do is in [accessibility-plan.md](accessibility-plan.md).

## Environment variables

Set these before starting Aera, for example `AERA_TOUCH=1 aera`.

| Variable | Effect |
| --- | --- |
| `AERA_PRIVATE=1` | Don't read or write the thumbnail cache |
| `AERA_TOUCH=1` | Larger, touch-sized controls. Touch input works without it |
| `SKAERA_NO_A11Y=1` | Don't describe the window to screen readers |
| `SKAERA_SHM_FRAMES=1` | Send frames to the compositor through shared memory instead of dma-bufs (GPU buffers). Slower; for testing |
| `SKAERA_LINEAR_FRAMES=1` | Share frames laid out row by row instead of in the GPU's tiled layout. For comparison |
