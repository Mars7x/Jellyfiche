# Changelog

What changed in Jellyfiche, newest first. A release’s number is the day it was made:
year, month, day.

## 2027.1.2

### Changed

- Folders have a curved tab and lighter face. File icons use folded paper and clearer type labels when there is no preview.
- Archive boxes show compression and extraction progress in the handle.

- The selection bar's More menu uses the same controls as the toolbar, including in narrow windows.
- Properties, skipped files, Settings and the Save form share scrolling and scrollbar behaviour.
- Quick View follows the desktop accent, contrast and text size when editing and playing media.

- Search now fits the width of Cancel. Shared menus, scrolling, folder transitions and previews follow Skaera’s interaction settings.
- Menus and floating actions use solid backgrounds. Floating view tabs keep their blur.

### Fixed

- Screen readers announce incomplete folder listings and errors reading file properties. Back and Forward no longer announce a toggle state.
- Keyboard focus follows the outline of file actions, Save, Cancel and PDF password controls.

- The highlight on a notification’s close button now follows the circular countdown.

## 2027.1.1

### Changed

- The iPhone preview has been retired. Linux keeps its compact layout and touch controls.
- Settings and file chooser groups have clearer backgrounds and highlights that follow the card corners.
- The keyboard focus ring follows the rename field while the dialog opens.
- Menus open beside their buttons in narrow and wide windows. The button stays visible while the menu is open.

## 2026.12.31

### Changed

- Quick View keeps videos and photos still when controls appear or disappear.
- Quick View leaves the whole picture visible without a thumbnail strip. Swipe or use the arrow keys to move in folder order.
- Play and pause from the progress bar on desktop or the middle of the video on phones. Return to a video to find it paused where you left it.
- Tap to show or hide controls sooner. Moving the mouse brings them back.

## 2026.12.30

### Changed

- Settings tabs sit in the title bar on desktop and stay at the bottom on phones. Display, sorting, behaviour and previews are together under General, alongside separate Sidebar and Privacy tabs.

### Fixed

- Header buttons keep desktop-sized mouse highlights in narrow windows.
- Switching back to a view with vector artwork reuses drawing textures.
- Full-window dialogs no longer leave a gap around the edges when the desktop draws the window frame.
- Toolbar highlights keep the same rounded corners when the window narrows or a button is pressed.
- Settings cards slide between tabs without cutting off controls at their resting edges.
- Dragging across a row or tile and back no longer opens it when you let go.
- Switching back to a tab quickly keeps rows and tiles moving individually.
- On phones, content behind floating tabs can extend to the bottom of the screen.

## 2026.12.29

### Changed

- At phone width the top buttons sit directly on the page and light up when pressed. Menus pick up colour from the page. Switches stretch as they slide.
- System details in About includes the Skaera version when you view or copy it.
- At narrow widths, menus stay clear of Close and labels appear in sequence as the menu grows.
- Switching tabs brings rows and tiles into view in a short sequence, with each heading beside its group.
- Header shadows fade smoothly. Floating pills sit directly on the content without shading the page.
- At phone width the menu grows from its button and folds back into it.

- Floating tabs pick up a little colour from the page. The highlight stays translucent as the pointer moves over the tabs.
- Quick View’s controls and menus blur the picture by the same amount as the tabs.

- At phone width the tabs, and what can be done with chosen files, float over the page in a
  pill.
- Sideways swipes no longer scroll a page up or down.
- On a phone, Recent and Browse slide side by side, as their tabs are. Tapping Browse again
  slides back to its list.
- Settings’ pages slide the same way.
- Titles and headings all have the same weight.
- The app icon has a taller page with clearer lines, and simpler drawings where it’s small.

### Fixed

- At phone width the main menu stays in the header when you switch to Recent.

- On a touchscreen the scrollbar widens as soon as you touch it. You can drag it
  straight away, with one pulse when you take hold.

- On drives that can’t rename safely, Jellyfiche uses a hard link or stops. It could
  previously replace a file another app had just created.
- When moving by hard link, Jellyfiche waits for the new name to reach the drive
  and checks both names again before removing the old one.
- Jellyfiche asks the desktop to postpone sleep while a file job runs.
- Pasting from another app no longer makes the window wait for that app to respond.
- Files cut in KDE apps move when pasted, and files offered only through the desktop’s
  transfer portal can be dropped in Jellyfiche.
- Dropping files from another app asks for a copy so the sender keeps the originals.
- Browse scrolls smoothly even if you start scrolling as it slides in beside Recent.
- Undo checks a file’s size and modification time too. It could rename a different file
  that had taken the old one’s place.
- Updated the library Jellyfiche uses to talk to the desktop to fix
  [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724).
- Jellyfiche asks before running a program or mounting a disk image.
- A broken video index can no longer send a preview round in circles. Saving part of
  a video stops if its packets add up to more than the whole file.
- Subtitles with long runs of angle brackets open promptly.
- Going back to the tab just left always slides the highlight there. It could jump.
- Other Flatpak apps’ folders show in `.var/app`. Their recent files show in Recent too.
- What you put in the trash from there goes to your own trash.
- At phone width, messages and the name of what’s chosen sit just above the floating tabs.
- Recent no longer shows "Empty Trash" when you come to it from the trash.
- The filesystem is called that in the location bar, as it is in the sidebar.
- In the main menu, "Keyboard shortcuts" and "Split view" have icons of their own.
- Moving to the list’s column titles with the keyboard shows the focus ring.
- A search that finds nothing says so once, and messages are worded alike throughout.

## 2026.12.27

The first release. It runs on Linux with Wayland, and fits a desktop, a laptop or a
phone-sized screen.

- Previews of pictures, videos, album art and camera raw files, and small pictures of
  what’s inside a folder
- Quick look, which fills the window with a picture, PDF, video, song, document or
  archive, plays most films, finds words, and trims, crops and turns
- Search that starts as you type, in one folder or everything under it
- Tabs, and split view with two folders side by side. Drag a tab off its strip to open
  split view, or to give it a window of its own
- Copying that shows its progress, never leaves half a file behind, and can be undone
- Archives: open ZIP, RAR, 7z and tar, with a password if they have one, and make ZIP and
  tar.zst
- USB drives, encrypted drives, disk images, phones and cameras
- Network folders over SMB, SFTP, FTP and WebDAV
- Recent, for files you opened, downloaded or captured lately
- A file picker for other apps to open and save with, if you
  [turn it on](docs/usage.md#choosing-files-in-other-apps)
- Full keyboard use, and names and roles for screen readers

### Known problems

- Another program on your computer could cut Jellyfiche off from the desktop with a
  malformed message
  ([RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724)). It comes from
  `zbus`, which Jellyfiche uses to talk to the desktop.
