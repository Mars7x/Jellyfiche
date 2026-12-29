# Using Jellyfiche

How to use Jellyfiche, from finding a file to connecting a phone.

- [Getting started](#getting-started)
- [The window](#the-window)
- [Browsing](#browsing)
- [Selecting](#selecting)
- [Searching](#searching)
- [Sorting](#sorting)
- [Copying and moving](#copying-and-moving)
- [Renaming, new files and other actions](#renaming-new-files-and-other-actions)
- [Trash and undo](#trash-and-undo)
- [Archives](#archives)
- [Previews](#previews)
- [Drives, phones and servers](#drives-phones-and-servers)
- [Recent](#recent)
- [Choosing files in other apps](#choosing-files-in-other-apps)
- [Settings](#settings)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Touch](#touch)
- [Screen readers](#screen-readers)
- [Files and privacy](#files-and-privacy)
- [Troubleshooting](#troubleshooting)

## Getting started

Open Jellyfiche from your app grid. It starts in your Home folder. From a terminal,
`flatpak run io.github.Mars7x.Jellyfiche` does the same, and with a folder after it,
opens that folder.

- Click a folder to open it, or a file to open it in its usual app. Tap a file to see it
  in [Quick look](#quick-look).
- Right-click anything to see what you can do with it.
- Start typing to find a file in the folder you're in.
- Press Ctrl+Z if something went wrong.

## The window

- The sidebar, on the left, lists your places. The main menu (☰) is at the top
  of it.
- The header, above the files, has Back, Forward and the path: a row of buttons,
  one for each folder on the way.
- The rest of the window shows the folder's files.

Select a file to see its whole name and size at the bottom of the window. For a
folder, you see how many items are in it.

Drag the header to move the window. Jellyfiche remembers the window's size.

### The sidebar

| Section | What's there |
| --- | --- |
| Top | Home and Recent |
| Folders | Your standard folders, such as Documents and Downloads |
| Bookmarks | Folders you've pinned |
| Storage | Trash, and Filesystem (everything on this computer) |
| Drives | Drives, phones and cameras, when there are any |
| Network | Servers you're connected to, when there are any |

To pin a folder, drag it onto the sidebar, clear of the places there: the drag
says Pin to sidebar. To unpin it, right-click it and choose Unpin from sidebar.
Settings, Sidebar lists your pinned folders too, and adds or removes them.

Dropped onto a place, files go into that folder. Rest the drag there a moment
longer and the folder opens.

### Tabs

Tabs keep several folders open. The strip shows under the header once there's more
than one.

- Press Ctrl+T, or choose New tab in the menu, to open Home in a new tab.
- Click a folder with the middle button to open it in a tab behind this one. Open in
  new tab, in its menu, does the same. Both work on the sidebar's places.
- Press Ctrl+Tab for the next tab, and Ctrl+Shift+Tab for the one before.
- Drag a tab along the strip to move it, or out of the window to give it its own.
- Close a tab with its ×, the middle button or Ctrl+W.

When there are too many to fit, the strip scrolls. The number beside it lists them all.

In split view each side has its own tabs. Drag a tab to the other side to move it there,
or to the right of the files to open split view with it. Closing split view keeps the
tabs of a side that had several.

### Split view

Split view shows two folders side by side. Press Ctrl+\, or choose Split view
in the main menu. Do the same again to close it.

- Each side has its own path, history, search and selection.
- The sidebar acts on the side you last used, with the pointer or the keyboard.
- Drag items from one side to the other to move them.

### Narrow windows

In a narrow window, Jellyfiche works like a file app on a phone:

- Two tabs float along the bottom: Recent and Browse. Browse starts with your
  places.
- Each folder fills the window, with Back at the top left and a search field
  above the files.
- Dialogs rise from the bottom. Tap above one to close it.
- There are no folder tabs or split view.

## Browsing

- Choose List view or Grid view in the main menu. The list has columns for name,
  size, date and type. Click a column's title to sort by it.
- Make items bigger or smaller with Ctrl+Plus and Ctrl+Minus. There are five
  sizes.
- To type a location, press Ctrl+L or click the folder you're in, at the end of
  the path. Enter goes there and Escape cancels.
- Swipe across the files with two fingers on a touchpad to go back (right) or
  forward (left).
- Press Space for [Quick look](#quick-look), a large view of a file.
- Press Alt+Enter for Properties: size, date, permissions and more.

If you'd rather open items with a double click, change it in Settings,
Behaviour. A single click then selects. A tap still opens. Settings, Behaviour also has
whether a tap and a click show a file in Quick look or open it in its app.

Changes made by other apps show up at once. On network folders they take a few
seconds.

## Quick look

Press Space on a file to see it over the whole window: pictures, PDFs, videos,
music, text, spreadsheets, documents, archives, folders, fonts and 3D models. On a
touchscreen, tap it. Left and Right, or a swipe, go to the next file.

- Swipe down to close it, with a finger or two on a touchpad. In a PDF or a long text,
  go back to the top first.
- The name at the top opens a menu for the file, with the app it opens in first.
- Drag along the bar under a video or a song to go through it. Pull up from the bar as
  you drag to go finer, down to single frames. To keep going, push past the end of the
  bar. This works the same with a mouse and a finger. With two fingers on a touchpad,
  over the bar, go slowly for single frames.
- Up, Down, Page Up, Page Down, Home and End move through a PDF or a long text. The
  number at the foot is the PDF's page.
- Pinch to zoom, on a touchscreen or a touchpad, or use Ctrl and the wheel, Ctrl+Plus
  and Ctrl+Minus, or two clicks on a picture. Drag or scroll to move about in it, and
  tap to have the buttons back.
  Ctrl+0 shows it whole.
- Drag over a PDF's text to select it, or click twice for a word and three times for a
  line. Ctrl+C copies it. A scan can be selected from too, a second or two after its
  page shows. It's read on your computer, and nothing is sent anywhere. Letters of the
  Latin alphabet and Chinese are read, but not upright lines or handwriting that isn't
  clear.
- With a finger, hold on a word in a PDF to select it, and drag to take in more. Copy
  comes up as you let go.
- Ctrl+F finds words in a PDF, a text, a document, a table, or the names in an archive
  or a folder. Enter goes to the next, and Shift+Enter to the one before. In a scan,
  it finds more as each page is read.
- Ctrl+A selects all of a PDF's text. In a scan, that's the pages you've seen.
- Click or tap a link in a PDF to follow it, to the web or to another of its pages.
  Resting the pointer on one shows its address. Tab goes from link to link.
- A PDF that has a password asks for it. It isn't kept.
- A text longer than 16 MB is shown up to there.
- Space plays or pauses. Comma and full stop go back or on by one frame.
- The buttons beside play, or Shift+Left and Shift+Right, go back or on by ten seconds.
- The mouse wheel over the bar goes frame by frame.
- Tab goes round the preview's own buttons. Escape closes it, and leaves you on the
  last file you looked at.
- The button at the right of the bar has the speed, the sound and the subtitles. It
  finds a video's own subtitles, and files beside it with the same name.
- The pencil trims a video, crops a picture, and turns either. Drag a corner or an edge
  of the frame, or the arrow keys on a corner. Save a copy, or replace the original,
  which goes to the Trash.
- A cropped JPEG is written again, at a high quality. Only turning one changes nothing
  in the picture. What was cropped out isn't left in the small picture some hold.
- A document shows its words, without its pictures or its layout. A spreadsheet shows
  its values, up to 20,000 rows of a sheet. Older .doc, .xls and .ppt files open in
  their app.

| Plays | |
| --- | --- |
| Video | H.264, H.265, AV1, VP8, VP9, MPEG-1, 2 and 4 (DivX and Xvid), ProRes, Motion JPEG |
| Sound | AAC, MP3, Opus, Vorbis, FLAC, ALAC, WAV, Dolby Digital and Digital Plus, DTS |
| Files | MP4, MOV, MKV, WebM, AVI, FLV, and MPEG recordings such as .ts, .m2ts and .mpg |

It can't play films with copy protection, Windows Media Video, DivX 3, or Dolby TrueHD
sound. MP4 and MOV videos can be trimmed, and others can't. High-range (HDR) video is
shown as it is on a display that has it.

## Selecting

- Ctrl+click adds or removes an item.
- Shift+click selects everything in between.
- Drag from an empty spot to draw a box around items.
- Ctrl+A selects everything. Escape lets it all go.

For selecting many items, there is a selection mode:

1. Right-click an item, or hold a finger on it, and choose Select. Every item
   gets a circle.
2. Click items to pick them, or press Space or Enter on them. Select all is in
   the header.
3. Choose Copy, Cut or Trash in the bar at the bottom. The button with three
   dots has more actions.

Right-click a picked item for a menu that acts on everything you picked. On
another item, the menu is for that item alone and your picks stay.

The mode ends when you use one of the actions, press Escape or click the cross
in the header.

## Searching

- Start typing to filter the folder you're in.
- Press Ctrl+F to search its subfolders too. Each result shows its folder.
- Press Enter or Down to move into the results, then Enter to open one. The keys
  for files work on results too.
- Keep typing to change the search, or press Up from the first row to go back to
  it.
- Right-click a result and choose Open item location to go to its folder.
- Escape goes back from the results to the search, clears it, then closes it.

Search looks at names, not at what's inside files. It shows up to 1,000 matches
and stays on the drive you're on.

## Sorting

The sort button in the header offers Alphabetical, Date modified, Size, File
type and Reverse order. Trash also has Recently deleted, and Downloads has
Recently downloaded.

- Your choice is remembered for that folder only.
- Folders come first and hidden items last.
- Unless you choose, Downloads shows the newest first, Trash the most recently
  deleted first, and other folders go by name.

To change the order everywhere, use Settings, Sorting.

## Copying and moving

Copy, cut and paste with Ctrl+C, Ctrl+X and Ctrl+V. They work with other file
managers too. Pasting text or a picture makes a new file from it.

### Dragging

- Drag items onto a folder to move them there. Hold Ctrl to copy instead.
- Between two drives, dragging copies. Hold Shift to move.
- Hold the drag over a folder for about a second and the folder opens, so you
  can drop deeper inside.
- Press Escape to call a drag off.

### If a name is taken

Jellyfiche asks once for everything you're copying:

| Choice | What happens |
| --- | --- |
| Skip | The items with taken names are left out (shown for several items) |
| Keep Both | The new ones get a number, such as `Photo (2).jpg` |
| Replace | The existing items go to the Trash, and Undo brings them back |
| Cancel | Nothing changes |

### Progress

A longer job shows a card in the bottom-right corner with how far it is, the
time left and a Cancel button. You can carry on working, and start other jobs.

- When a job is done, its card offers Undo for a few seconds.
- If a job fails, its card stays until you close it. Details says why.
- If you close the window during a job, you can wait for it (Close When Done),
  stop it (Stop and Close) or go back (Keep Open).

### Items that can't be copied

If something in a copy or move can't go, such as a file you don't have permission
to read, Jellyfiche asks what to do with it and waits:

| Choice | What it does |
| --- | --- |
| Skip | Leaves it out and carries on with the rest |
| Try Again | Tries it again, once you've put it right |
| Stop | Ends the job. A folder that was partway leaves nothing behind |

- Tick Skip every item with this problem to be asked only once for each kind of
  problem.
- At the end, a card says how many were skipped. Details lists them, with a button
  to try them again.
- In a move, a skipped item stays where it was.
- If the drive is full or gone, the job ends without asking.

## Renaming, new files and other actions

Right-click an item to find these actions, or an empty spot for New folder, New
file and Paste.

- Rename (Ctrl+R) changes a name.
- Open with lets you choose another app.
- Open terminal here starts your terminal in that folder.

To rename several items at once, select them and press Ctrl+R:

- Replace swaps some text for other text in every name.
- Pattern builds new names from your own text and the pieces `[name]`,
  `[number]` and `[date]`.

You see every new name before anything changes. One Ctrl+Z undoes them all.

## Trash and undo

Delete moves items to the Trash. To put one back, open Trash in the sidebar,
right-click the item and choose Restore to original location.

Empty Trash removes everything in it for good. Jellyfiche asks first, as this can't be
undone.

Ctrl+Z undoes your last 32 actions: renames, moves, copies, new files, archives
and moves to the Trash. Ctrl+Shift+Z does them again.

- Undoing something Jellyfiche made moves it to the Trash.
- Undoing a copy or move that replaced something puts back what was there.
- Otherwise, undo never replaces a file. If it would have to, it stops and says why.
- Undo starts afresh each time you open Jellyfiche.

## Archives

An archive is one file that holds many, such as a ZIP. Jellyfiche draws archives as
folders with a zip.

- Click an archive to extract it into a new folder beside it. Your other files
  aren't touched, and only you can read what's extracted.
- If it has a password, Jellyfiche asks for it.
- For an archive in several parts, keep the parts together and open any one.
- To make an archive, select items, right-click and choose Compress. ZIP opens
  everywhere. tar.zst is faster to make.

| Kind | File types Jellyfiche can extract |
| --- | --- |
| Archives | ZIP, ZIPX, 7z, RAR, TAR |
| Compressed TAR | gz, xz, bz2, zst, lzma, lz4 |
| Single compressed files | GZ, XZ, BZ2, ZST, LZMA, LZ4 |

An archive can hold up to 100,000 items and 32 GiB, with no file over 8 GiB.

## Previews

Files show a small picture of what's in them, and folders show up to six.

| Kind | File types |
| --- | --- |
| Pictures | JPEG, PNG, WebP, GIF, JPEG XL, HEIC, SVG |
| Camera raw | DNG, CR2, NEF, ARW and similar |
| Videos | MP4, MOV, M4V, MKV, WebM, MPEG |
| Music | The album cover, if the file has one |
| Programs | Icons of Windows programs and AppImages |

To turn previews off, use Settings, Display, Thumbnails.

## Drives, phones and servers

### Drives

- Click a drive to open it. If it's encrypted, Jellyfiche asks for its passphrase.
- Before you unplug a drive, right-click it and choose Eject.
- Click an `.img` disk image to open it like a drive. It's read-only.

### Phones and cameras

Plug in an Android phone, an iPhone or a camera and it shows under Drives. Click
it to open it. You may need to unlock the phone first.

### Servers

Press Ctrl+L and type the server's address, such as `smb://nas/photos` or
`sftp://example.com`. Jellyfiche asks for a name and password if the server wants
them.

Addresses can start with `smb://`, `sftp://`, `ftp://`, `ftps://`, `dav://`,
`davs://`, `afp://` or `nfs://`.

## Recent

Recent shows files you opened lately in any app or in Quick look, files downloaded
in the last 30 days, and new screenshots and screen recordings. Each says whether
it was Opened, Downloaded or Captured.

- The newest are large cards. The rest are listed by day.
- Right-click a file and choose Open item location to go to its folder.
- To keep a folder out of Recent, open Settings, Privacy and add it there.
  The × beside it takes it off the list.
- To stop keeping a history, turn off File history in Settings, Privacy.

## Choosing files in other apps

Jellyfiche can be the window other apps open files and save them with. It isn't
used until you say so. First, tell the desktop it's there:

```sh
flatpak run io.github.Mars7x.Jellyfiche --offer-picker
```

Then add this line under
`[preferred]` in `~/.config/xdg-desktop-portal/portals.conf`, or in
`gnome-portals.conf` beside it if you have one, then log out and in:

```ini
org.freedesktop.impl.portal.FileChooser=jellyfiche;gnome;gtk;
```

The desktop's own window is still used if Jellyfiche is removed. To go back to it for
good, take the line out.

- Opening starts on Recent, or on Home with File history off. Choosing a folder rather
  than a file, Recent has the folders your recent files are in.
- An app or website you've picked from the same folder for twice opens there from then
  on. Firefox keeps a folder for each website, and Chrome one for all of them.
- The sidebar, the path and Back and Forward are as in Jellyfiche's own window. In a
  narrow one, Back leads to the places.
- Click a file and choose Open, or double-click it. Where an app takes several, a
  click ticks each one, and those ticked stay ticked in other folders.
- Type to search. From Recent it looks through all of Home.
- The sort button also has the kinds of file the app opens, where there's more than
  one, and any settings the app adds.
- Saving asks for a name and offers a few folders. Another folder has the rest, and
  you can make a new one there. Clicking a file there takes its name and its folder.

Escape goes back a step, then cancels. Ctrl+H shows hidden files.

Apps that don't ask the desktop for a file window, but bring their own, aren't changed.

## Settings

Open Settings from the main menu. Changes take effect at once.

| Page | What you can change |
| --- | --- |
| Display | Thumbnails, file extensions and hidden files |
| Behaviour | Open items with a single or a double click, and which of a tap and a click shows a file in Quick look |
| Sorting | The default sort order, and Reset for folders with their own order |
| Sidebar | Which standard folders are shown, and the folders you've pinned |
| Privacy | File history, and the folders kept out of Recent |

Light or dark style, the accent colour, animations and the order of the window's
buttons follow your desktop's settings.

## Keyboard shortcuts

Press Ctrl+? in Jellyfiche to see and search this list.

| Keys | What they do |
| --- | --- |
| Enter | Open |
| Ctrl+Enter | Open in its usual app |
| Space | Quick look |
| Alt+Enter | Properties |
| Alt+Left | Back |
| Alt+Right | Forward |
| Alt+Up | Up a folder |
| Ctrl+L | Type a location |
| Start typing | Filter this folder |
| Ctrl+F | Search subfolders too |
| Ctrl+H | Show hidden files |
| Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Bigger, smaller or standard size |
| Ctrl+A | Select all |
| Ctrl+Space | Add to the selection |
| Shift+arrows | Extend the selection |
| Escape | Clear the selection |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste |
| Ctrl+R | Rename |
| Ctrl+Shift+N | New folder |
| Delete | Move to Trash |
| Ctrl+Z | Undo |
| Ctrl+Shift+Z or Ctrl+Y | Redo |
| Ctrl+M or Menu | Open the item's menu, or the place's in the sidebar |
| Ctrl+Shift+M | Open the folder's own menu |
| Ctrl+\ | Split view |
| Ctrl+T | New tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next tab, previous tab |
| Ctrl+W | Close the tab, split view or the window |
| Ctrl+Q | Close the window, from a field, a menu or a dialog too |
| Ctrl+, | Settings |
| Ctrl+? | Keyboard shortcuts |

Tab moves between the parts of the window: the main menu, the places, the header
and the files, then the messages at the bottom when there are any. Shift+Tab goes
the other way. The arrow keys move within a part, and Home, End, Page Up and Page
Down go further. From the first row of files, Up goes to the header. From the
first column, Left goes to the sidebar. In a narrow window, Down from the last row
goes to the tabs, and Enter opens the one you're on.

## Touch

- Tap a folder to open it, or a file to see it in Quick look.
- Drag a finger to scroll.
- Hold a finger on an item until it lifts, then move to drag it.
- Keep holding to open its menu beside it. You can still drag the item from there,
  and the menu closes.
- Swipe right to go back and left to go forward.

In Quick look, pinch to zoom, and swipe down to close. You can't yet pinch the files themselves larger.

## Screen readers

Jellyfiche describes its window to screen readers such as Orca.

- Buttons, switches, fields and menus say their name and state.
- Files are a grid or list named by file, and the one you move to is read out.
- The sidebar is a landmark called Places, and says which place you're in.
- In text fields, the caret and selected text are followed.
- Dialogs say their title. Cards for file jobs are announced as they appear, and
  so are the number of search results, how many items you've picked, and errors.

An item's kind, its size and its position in the folder aren't read out yet.

## Files and privacy

- A copy appears under its real name only once it's complete. If it's cancelled
  or fails, nothing half made is left behind. If Jellyfiche itself stops partway, it
  clears up the next time it starts.
- Moving to another drive deletes an original only after it has been copied and
  only if it hasn't changed since.
- Previews are made by separate, locked-down processes, and so are the words of a
  document and the list of what's in an archive. A damaged or harmful file can't
  reach your other files or the network.
- Opening a document, a picture or anything else that isn't a program never runs it,
  even if it's marked as one.
- Previews are kept in `~/.cache/jellyfiche`, up to 512 MB. You can delete that folder
  at any time.
- Jellyfiche uses the network only for servers you connect to.
- The list of recent files is your desktop's, shared with your other apps.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| A file has no preview | Its type may not be supported, or it's too large to preview safely. It still opens as usual |
| A phone doesn't show up | Unlock it and allow file access. Jellyfiche needs GVfs, the desktop's service for phones and servers |
| A file opens in the wrong app | Choose the default app in your desktop's settings |
| Jellyfiche says no terminal app is installed | Install one, such as Ptyxis or Console |
| An archive won't extract | Sparse TAR files and a few rare RAR and split ZIP kinds aren't supported |

To report a problem, open About Jellyfiche in the main menu, then System details.
Copy puts the details on the clipboard, and Report a problem opens the project's
page.
