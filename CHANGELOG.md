# Changelog

Changes that someone using Jellyfiche would notice, newest first.

## 2026.12.27

Jellyfiche is now a Flatpak, with a quick look that fills the window, folders in tabs, and
a file picker for your other apps.

### Added

- Jellyfiche is a Flatpak, and does all it did before: every file and drive, phones and
  servers, and opening files in your other apps.
- Quick look fills the window with a picture, PDF, video, song, document or archive. It
  finds words, and trims, crops and turns.
- Folders open in tabs. Drag one off its strip and the page makes room where split view
  can open, or let go outside the window to give it one of its own.
- Other apps can open and save files with Jellyfiche, if you
  [turn that on](docs/usage.md#choosing-files-in-other-apps).

### Changed

- Aera is now called Jellyfiche, with a new icon.
- A tab takes a firm pull to come off its strip, the same in every direction.
- Tabs, menus, dialogs and switches settle without swinging back and forth.
- Folders scroll more smoothly, and many small files are copied, renamed and moved to the
  Trash many times faster.

### Fixed

- Undo works for things moved to another drive, and puts back a file that was replaced.
- Ctrl+Q closes the window from anywhere, also from a menu or a dialog.
- Files no longer light up as a tab is dragged over them.
- Archives are read by newer parts, with the known security problems of the old ones
  fixed.

### Moving to this release

Your settings, previews and recent files come with you the first time you open it, from
Aera too. If you built Aera or Jellyfiche yourself before, `scripts/install-flatpak.sh`
also takes the old copy away.

### Known problems

- Another program on your computer could cut Jellyfiche off from the desktop with a
  malformed message
  ([RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724)).

### Choosing files in other apps

- Jellyfiche can be the window other apps open and save files with. It starts on
  Recent, with large pictures. [How to turn it on](docs/usage.md#choosing-files-in-other-apps).
- It looks and moves as Jellyfiche does, with its sidebar, path, Back and Forward, and the
  same keys. Saving to another folder keeps to the same small window.
- Type to search. It opens in the folder an app or website keeps using, once you've
  picked from it twice.
- A system folder, such as `/etc`, opens under its own name when another app opens it in
  Jellyfiche.

### Quick look

- Quick look fills the window, with its round buttons on glass over the picture. Swipe or
  use the arrows for the next file. A tap on a file opens it there, and a click opens it in its
  app. Settings, Behaviour can change either.
- It shows PDFs, page after page, drawn as you scroll to them. Their text can be
  selected and copied, even in a scan, and holding Up or Down scrolls smoothly.
- Zoom into anything with a pinch, Ctrl and the wheel, two clicks, or Ctrl+Plus. Only the
  picture stays on screen until you tap.
- It grows out of the file, and goes back into it when you close it. Swipe down to close.
- A link shows the file it leads to, and says if that's missing.
- Pictures are there at once, and sharpen. A file's name goes with it as you swipe.
- It plays videos and music, with subtitles and a choice of speed, and shows moving
  pictures. [What it plays](docs/usage.md#quick-look).
- Links in a PDF work, and Ctrl+A selects all its text. Hold a finger on a word to
  select it, and drag to take in more.
- A PDF with a password asks for it.
- Long texts are shown to their end, up to 16 MB.
- PDFs and long videos have thumbnails. So do HDR WebMs, HEVC in MKVs, films that were
  cut short, and `.ts` recordings.
- Click anywhere on the bar and the video goes exactly there, and carries on.
- Drag along the bar to find a place, and pull up from it to go finer, down to single
  frames. Push past the end of the bar to keep going. The picture keeps up however
  fast you go, in films of any length, also in 4K, and stays sharp.
- A song's bar shows how loud it is along the way.
- A video you come back to is on the frame you left it at, with no flash of its first.
- Recordings that don't say how long they are, and MKVs that were cut short, play and
  can be dragged through.
- Trim a video, crop a picture, or turn either, and save a copy or replace the original.
- Play is in the middle of a video, with ten seconds back and on beside it. The bar
  floats at the foot. A song has them under its cover.
- Find words in a PDF, a text, a document, a table or a list with Ctrl+F.
- It shows what's in an archive or a folder, spreadsheets, the words of Word,
  OpenDocument and PowerPoint files, fonts, and 3D models (STL, OBJ and 3MF).

- Documents, spreadsheets, 3D models, packages and archives are read by a separate,
  locked-down process, as pictures and PDFs are.
- A video fades in from its thumbnail as it opens, where it used to jump, and starts
  once it has opened, which makes that smoother.
- The bar no longer runs ahead and jumps back as a video starts, and sets off with it
  rather than a second later.
- A file grows out of its folder without a jump, also the first one you open.
- Skipping or dragging to the end of a short video goes all the way to it, and the bar
  is full there.
- The panel for speed, language and subtitles, and the file name's menu, are blurred
  glass, as the controls they open from.
- A click or a tap hides the controls over a picture or a video, and another shows them.
- What's been played no longer comes away from the start of the bar in a video's first
  moments.
- A trimmed video keeps its sound in step, and cuts exactly where you put the ends.
- A song that's over shows it, and can be played again. Sounds shorter than a moment
  are heard, and sound comes back after the desktop's sound server restarts.
- A video that was cut short plays up to where it ends. After a mistake in one, press
  play or go elsewhere in it and it carries on.
- Subtitles that overlap are all shown.
- An animated PNG isn't offered to be edited, which would have kept only its first
  picture.

### Files

- Moving to the Trash and back works on USB sticks with FAT and exFAT.
- Ejecting a drive or disconnecting a server leaves it in every tab and in both sides
  of a split view, so an open one no longer keeps it busy.
- Properties names the owner and group, and gives dates in words.
- Previews give back the memory they used, on the graphics card too, when they're
  closed and as pages go by.
- On a phone, Back from the Trash, a drive or a camera leads to the list it was opened
  from, which stays until they're ready.
- On a phone, the Trash is called that at the top of its page, not "files".
- The narrowest phones show two files side by side.
- Changing a setting no longer brings back the window's size from before.
- With hidden files shown, what's still being copied or extracted no longer appears under a working name.
- Settings are no longer lost to an odd window size, and a settings file that's a link stays one.
- As many as 16,384 items can be copied, moved, dropped or compressed at once, where it was 1,024.
- A bookmarks file that's a link stays one when a folder is pinned.
- Trashing a search result no longer hides other results that are hard links to the same file.
- A search ignores spaces before and after its words, so results no longer vanish while the next word is typed.
- A setting switched on and straight off again stays off.
- Enter no longer trusts a server that isn’t known: that takes choosing it.
- Holding Space down on a video or a song no longer starts and stops it over and over.
- Closing two tabs in quick succession on a busy computer can no longer quit the app or close the wrong one.
- The names of a film’s chapters are no longer offered as subtitles, nor left in a part saved from it.
- Network locations and phones work whatever language the desktop is in.
- A phone that has stopped answering no longer holds up the window as it opens.
- Browse measures the free space again each time it’s opened.
- Large `.tar.zst` archives Jellyfiche made can always be extracted again.
- Archives with a colon or backslash in a name are extracted. A link to something outside the archive is left out, rather than all of it refused.
- Ejecting an encrypted disk image locks it again.
- Cancel stops an edit that's being saved.
- A video that was muted, slowed or given subtitles is still so when you come back to it.
- Shift with the arrow keys goes along a wide table.
- Moved to another drive, a file is never open to a group it wasn't open to before.
- A server that shows another identity than the one you accepted asks again.
- After going to another file in the preview, that one is chosen as it closes, not the
  one you started from.
- Search results that couldn't be moved to the Trash are listed again.
- Settings are kept at once, without waiting for a busy disk. Two windows open together
  no longer undo each other's.
- Renaming thousands of items at once stays quick as you type.
- In the Trash, the bar for chosen items offers Copy and Restore.
- Eject, Disconnect and Copy address have icons of their own in menus.
- Chosen items that are cut or dragged fade together with their highlight in search
  results and Recent, as they do in folders.
- The window stays smooth while thousands of files arrive in the folder it shows.
- With the pointer resting on the line between two files, the window no longer draws
  itself over and over.
- While one page slides or is swiped over another, the focus stays on the one that's
  coming in, for screen readers too.

### Tabs

- Folders open in tabs, in a strip under the header: Ctrl+T, New tab in the menu, or
  the middle button on a folder. Each keeps its history, its picks and its place.
- In split view each side has its own tabs, and one can be dragged from side to side.
- Drag a tab off its strip and the page makes room at the right edge, where split view
  can open. Bring the tab over and that grows to half the window, the files moving aside
  to where they'll be. Let go, and the tab's folder opens there.
- With too many to fit, the strip scrolls and a button lists them all.
- A new tab shows its files from the start, with no blank page first.
- A dragged tab is on a spring and can be thrown. Let go outside the window, it gets a
  window of its own, with its folder and its way back.
- Ctrl+W closes a tab first, then the split view or the window.

### Scrolling

- Scrolling a folder, Recent, the sidebar or a PDF takes less work.
- Folders scroll more smoothly while their pictures are still coming in.
- The scroll bar is thinner and lighter, and squashes against its end as a page bounces.
- A right-click menu too tall for the screen scrolls right to its edges, with the scroll
  bar showing.

### Keyboard

- An arrow at the end of the sidebar no longer scrolls the page beside it.
- A page or sidebar that fits its window stays still under a swipe, where it bounced and
  hitched.
- Highlights fade in without a flash at the start.
- An item lights as the focus ring opens round it, not ahead of it.
- Up from the header nudges the ring on every control. It scrolled the files instead.
- Right from the menu goes along the header, not into the files.
- The focus ring stands clear of its item, and is on the next one at once. A key with
  nowhere to go gives it a small nudge.
- The window's buttons never take the keyboard's focus, Close included.
- The focus ring moves smoothly while the name at the page's foot changes.
- In Settings, the focus ring goes round a whole row, not close round its words.
- Delete, Enter and Rename act only on an item you can see is chosen. In a folder
  you've just opened, the first arrow goes to the first item.
- Ctrl+M opens the menu of a sidebar place or a search result too, beside it.
  Ctrl+Shift+M opens the folder's own menu, and Ctrl+, opens Settings.
- Up from the first row of files goes to the header, and Left from the first
  column goes to the sidebar, to the place level with the file. Right goes back to
  the file level with the place.
- Search shows its caret and no focus ring, and has no × in it. Escape empties it.
- The search button stays until the window is narrow enough for the page to have its
  own search field.
- In a narrow window, the arrows go through the places, the files and the tabs in
  order. Moving onto a tab no longer opens it, so Recent stays where you were.
  Enter opens a tab, and each tab keeps its place.
- End and Page Down in a narrow Recent scroll to the file they go to.
- Search results take the same keys as files. Typing on, or Up from the first
  row, goes back to the search.
- Escape in search goes back one step at a time. A dialog opened from a search
  gives the search back.
- In Recent, Ctrl+Space and Shift with the arrows choose files.
- In selection mode, Space and Enter tick an item, and Escape leaves the mode
  from anywhere.
- Enter on a folder in the path opens that folder.
- Back and Forward stay focused as you press them, and are faded when there's
  nowhere to go.
- Tab reaches the buttons on messages, such as Undo and Cancel.
- In a split view, the side you use with the keyboard is the one in use.
- Page Up, Page Down, Up, Down, Home and End scroll a text or PDF in Quick look.
- Enter and Space press the button you're on in Quick look, rather than opening the
  file or closing the preview.
- Keyboard shortcuts lists more of the keys.

### Menus and dialogs

- The window closes at once, even when the disk is busy.
- Right-click menus are shorter. Open, Quick look, Copy path, Hide from Recent and
  Pin to sidebar are gone from them.
- To pin a folder, drag it onto the sidebar between or below the places.
- Files dropped onto a folder in the sidebar go into it, as in the file view.
- Recent is there at once when you swipe to it, pictures and all.
- Settings, Sidebar lists your pinned folders, and you can add and remove them there.
- A message at the window's foot shows over an open dialog, not behind it. A ring
  round its close button shows how long it has left.
- A file's icon fits its picture in a message, with room round it.
- Nothing is blurred any more. Messages and the file name at the window's foot are
  solid, as menus are.
- Desktop, Public and Templates can be dragged to the sidebar as well, which shows
  them there again.
- Settings, Privacy lists the folders kept out of Recent, and you can add more
  there.
- The search bar drops into place without a bounce, and without shaking the files.
- Menus, dialogs, sheets and highlights move smoothly every time, even just after a
  pause.
- The name pill goes at once as Settings or a menu opens, never over it.
- Menus grow out of the pointer or the button that opens them, and dialogs grow and
  fade, as in Cubby and Henday.
- With a finger, hold an item and it lifts, there to be dragged. Hold on and its menu
  comes beside it.
- When an item can't be copied or moved, you can skip it, or every one with the same
  problem, and the rest still goes. What was skipped is listed at the end, to try
  again.
- A place in the sidebar no longer flickers as a swipe to it ends.
- Holding an item with a finger always lifts it, even right after you used the mouse
  or touchpad.
- A file or folder you let go of glides straight back to its place, with no flicker.
- Tapping a folder on a touchpad opens it as quickly as a click does.
- Words in the search bar no longer shift as it finishes opening.
- The choice of single or double click in Settings has its background again.
- A closed menu or dialog leaves the keyboard on the button that opened it.
- With several items chosen, Copy and Cut in their menu take them all.
- In selection mode, right-clicking an item you haven't picked keeps your picks.
- Messages show in Recent too.
- In selection mode, the bar of actions comes in as smoothly as a message does.

### Screen readers

- Recent says each file as you move to it.
- The number of search results, how many items are picked and errors in dialogs
  are announced.

### File names in full

- Select a file, or move to it with the keyboard, to see its whole name and size
  at the window's foot.
- On a folder, it says how many items are inside.

### Selecting

- Select, in an item's menu, starts picking several. With a finger, hold the item
  to open its menu. Pressing and holding with the mouse no longer does it.
- In a narrow window, the tabs at the foot have the same room on every side.
- The bottom row of files stays in view behind Copy, Cut and Trash.

### About Jellyfiche

- About has a larger icon, and its pages slide back with a two-finger swipe.
- Pages slide without flickering, and with a smoother shadow.
- System details has Report a problem beside Copy.
- About says which licences Jellyfiche is under: MIT or Apache 2.0, at your choice.

### Colours

- The chosen toggle or tab slides to the next one, and every highlight fades in and
  out.
- The accent, on folders too, keeps the hue you chose on your desktop. Yellow used
  to come out green.

### Tooltips

- Tooltips show for the pointer, not as you move with the keyboard.
- Tooltips stay away while a button's menu is open.
- A tooltip waits half a second each time, even on coming straight back to a
  button.
- The menu button's tooltip is Menu, as in Cubby and Henday.

### Narrow windows

- Split view slides open and closed. In a narrow half, Forward and then Search shrink
  out of the header, and grow back.
- In split view, Search, Grid view and List view in the main menu act on the side in use.
- As the window is resized, the files glide to their new places, the sidebar slides out
  and in, and the tabs rise at the foot, where each used to jump.
- Narrowed, a window stays in the folder it shows. The first time, it went to Browse.
- Opening a folder slides the whole page in, its title and search field too, as
  swiping back does. No item lights up as it comes.
- In a narrow window, Settings no longer squeezes the words beside Open items
  with.
- A narrow window works like a phone's file app, with Recent and Browse tabs and
  a page for each folder.
- Dialogs rise from the bottom as sheets, with their pages as tabs along the
  foot.
- Each folder has a search field at the top, which searches in place.
- In selection mode, the actions take the place of the tabs.

### Icons

- Jellyfiche's icons are the set shared with Cubby and Henday, drawn to stay sharp.
- Installed systems on your drives show their own logo, such as Windows, Fedora
  or Ubuntu.
- The app icon is a folder with a preview of what's inside.

### Swiping

- Swipe across the files with two fingers on a touchpad to go back or forward,
  the folder following your fingers.
- One finger does the same on a touchscreen.
- Each folder comes back as you left it, at the same place.
- In a split view, each side swipes on its own.
- The page behind stays still as you swipe, and no longer flickers.
- A quick swipe in a narrow window slides the page across, where it flashed.
- The sidebar's highlight glides to the other place with your fingers as you swipe.
- An empty folder's message is there at once when you swipe to it.

### Archives

- Jellyfiche asks for the password of a protected ZIP, 7z or RAR archive, and asks
  again if it's wrong.
- Click an archive to extract it into a new folder beside it.
- ZIP, 7z, RAR and TAR can be extracted, and so can archives in several parts.
- Compress makes a ZIP, or a faster tar.zst.
- Archives look like folders with a zip, which opens and closes as Jellyfiche works.

### Phones, cameras and drives

- Phones and cameras show in the sidebar under Drives when you plug them in.
- An iPhone's photos open straight from its storage, and its apps' folders have
  their names and icons.
- Browsing phones, cameras and servers is quicker, as previews already made are
  used again.
- Click a drive to open it, and enter the passphrase if it's encrypted. Eject
  makes it safe to unplug.
- Copying, moving and renaming work on Windows (NTFS) drives.
- Disk images (`.img`) open like a drive, read-only.
- Type a server's address in the location bar to connect to it.

### Keyboard

- Tab moves between the parts of the window, and the arrows move within one.
- The focus ring is a line in the accent colour, and is always whole at the
  window's edges.
- Every action has a key, and none needs an F key. Rename is Ctrl+R and split
  view is Ctrl+\.
- Ctrl+? shows every shortcut, with a search field.
- Menus show the keys for their actions.

### The window

- Everything that scrolls bounces at its ends, on a touchpad or a touchscreen.
- Highlights under the pointer are equally clear everywhere, quicker, and always
  rounded. What's chosen lights too.
- Dragging any button in the header moves the window, the menu's and Close too. Menus
  open as you let go.
- The main menu is at the top of the sidebar.
- Split view shows two folders side by side.
- The path is a row of buttons, one for each folder. Click the last one to type
  a location.
- Text grows with the desktop's Large Text setting.
- Double-clicking the header does what your desktop's setting says, such as
  maximising.
- The window remembers its size.
- Only a narrow band outside the window resizes it, so clicks near it reach the
  window behind.

### Dragging

- Several items drag as a stack, with a count.
- A label says what a drop will do. Ctrl switches between moving and copying
  during the drag, and a green plus shows a copy.
- Hold a drag over a folder and the folder opens, so you can drop deeper inside.
- Dropping into a folder moves, as in GNOME's Files. Between drives, it copies.
- A cancelled drag glides back to where it came from.
- Drag a folder onto the sidebar to pin it.

### Selecting

- Choose Select in an item's menu to start selection mode, then click to pick
  more.
- Selection mode works in folders, search results and Recent.
- A bar at the bottom copies, cuts or moves the picked items to the Trash.
- Drag from an empty spot to draw a box around items.

### Copying and moving

- Each job has a card in the corner with its progress, the time left and Cancel.
- A finished card shows Undo for a few seconds. A failed one stays until you
  close it.
- When a name is taken, choose Skip, Keep Both or Replace. The two files are
  shown side by side, with the newer one marked.
- A copy shows under its real name only once it's complete.
- Closing the window during a job asks whether to wait for it or stop it.
- Your desktop asks before logging out while a job is running.
- If Jellyfiche stops partway through a copy, it clears up the next time it starts.

### Undo and Trash

- Ctrl+Z undoes up to 32 actions, and Ctrl+Shift+Z does them again.
- Undo covers only what you've done since Jellyfiche opened.
- Items can be put back from the Trash where they came from.
- Empty Trash removes folders of any size or depth.

### Renaming

- Rename several items at once, by swapping text or from a pattern with numbers
  and dates.
- A preview shows every new name first, and one Ctrl+Z undoes them all.

### Previews

- Photos from phones (HEIC) show previews, and quickly.
- Previews cover JPEG, PNG, WebP, GIF, JPEG XL, SVG and camera raw files.
- Videos show a frame from partway in, skipping blank ones, or their cover art.
- HDR videos and videos from phones show a preview too.
- Music shows its album cover, and Windows programs and AppImages their icons.
- Folders show up to six pictures of what's inside.
- Previews are made in locked-down processes, away from your files and the
  network.

### Recent

- Recent shows files you opened, downloaded or captured lately, in any app.
- The newest are large cards. The rest are grouped by day.
- What you look at in Quick look is in it too, unless you only swipe past.
- Recent updates while you look at it.
- Its items can be selected, dragged, copied and cut as in a folder.
- Hide from Recent keeps a folder or drive out of it.
- File history can be turned off in Settings.

### Search

- Start typing to filter a folder. Ctrl+F searches its subfolders too.
- Right-click a result for its actions, or to open the folder it's in.
- Ctrl+A chooses every result, and Copy, Cut and Delete act on them all.

### Browsing

- Quick look (Space) shows a large preview of pictures, videos and text files.
- Files and folders come in five sizes, in the grid and in the list.
- The list has columns for name, size, date and type. Click a title to sort.
- Each folder remembers its own sort order, and items glide to their new places.
- Properties adds up the size of a folder, or of several items together.
- Files open in your desktop's default apps.
- Open terminal here starts your terminal in the folder.

### Appearance

- Jellyfiche follows the desktop's light or dark style and its accent colour.
- Folders take the colour nearest to the accent.
- Standard folders, such as Documents and Music, have their own icon.
- With the desktop's animations off, everything in Jellyfiche happens at once.

### Settings

- Settings has pages: Display, Behaviour, Sorting, Sidebar and Privacy.
- Choose whether items open with a single or a double click.
- Choose which standard folders the sidebar shows.
- Previews, file extensions and hidden files each have a switch.

### Touch

- Tap to click, drag to scroll, and hold an item for its menu.

### Screen readers

- Buttons, switches, fields and menus have names that a screen reader can say.
- The sidebar, files, dialogs and job cards are announced as what they are.

### Installing

- The installer adds Jellyfiche for your user alone, and can keep it up to date.
- Building Jellyfiche needs only Rust and a linker.
