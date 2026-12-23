# What's under the pointer

- Resting the pointer on a file says its whole name and its size in a pill at the page's foot, and on a folder how many items are in it. It moves to the other side when the pointer comes down to it. With the keyboard it says the focused file. It's frosted, as the messages at the window's foot are.
- The menu button's and Sort's tooltips stay away while their menus are open.
- The focus ring is always whole: going down a folder with the keyboard leaves room for it above the window's foot, where it ran past the window or was cut off by the screen.
- The menu button's tooltip is "Menu", as in Skaera's other apps.

- A tooltip waits its half second again when the pointer comes back to the button it was just on, rather than showing at once.

- In a narrow window's Settings, "Open items with" has its choices on a line of their own. They squeezed its words down to a letter a line.

- Folders sliding by, with a swipe or in a narrow window, slide as pages do in About and in Skaera's other apps: on a spring, with a soft shadow at their edge.

# About, tidied

- About Aera has a larger icon and no longer writes "About Aera" over it. A page slides in whole, its title with it, and two fingers (or one on a touchscreen) take it back, following them. System details has Report a problem beside Copy.

# Icons from Skaera's shared set

- Aera's icons are Skaera Icons, the set its other apps use: the same familiar shapes, 1.5 points thick, drawn to stay sharp. Only the systems' logos are still Aera's own.

# Nothing left running

- Closing a window or quitting ends the `gio mount -o` that tells Aera of phones and cameras coming and going. Each used to stay behind for good, until so many held file watches that Recent and folders could stop noticing changes.

# Swiping back and forward

- Two fingers across a touchpad, or one across a touchscreen, go back (right) and forward (left). Going back, the folder follows the fingers, header and all, and uncovers the one before it; going forward, the next one comes in over it the same way. Each is as it was left: the same files at the same place, under the list's column titles if it's a list. Let go past half way or with a flick, it goes; otherwise it comes back. It's Skaera's page swipe. Each pane of a split view swipes on its own; in a narrow window the whole page does, as far as Browse's list.
- Going forward from Browse's list leads to the folder it was gone back to from.
- In a narrow window, the folder sliding away is drawn as it was: its pictures at the tile size chosen rather than at 100%, and a list with its column titles, sizes and dates.

# Video posters read with Aera's own MP4 reader

- MP4, MOV and M4V posters read the movie with Aera's own reader (`aera-core/src/mp4.rs`): only what a poster needs (tracks, rotation, keyframes, H.264's parameter sets, cover art), nothing that writes. It replaces the `mp4` crate, unmaintained since 2023, which Aera had patched for three kinds of file it turned away; the reader skips what those were (sound descriptions, handler names, metadata types), so they can't make a file unreadable. Damaged files are refused, never a crash, and the movie's index is read once rather than twice.

# Licence

- Aera is free software under the MIT or Apache 2.0 licence, at your choice. About says so.

# Tab between the window's sections

- Tab and Shift+Tab move between the window's sections: the sidebar's header with the main menu, the places, the header bar and the files. The arrows move within a section. A section is entered where the keyboard last was in it.
- The focus ring is a 2-point line in the accent colour, just outside its item and following its corners. A long press's ring is the same accent.
- Tab in a dialog passes over Close, which is for the pointer.

# Windows (NTFS) drives

- Copying, moving and renaming work on drives mounted with ntfs-3g. Where a drive refuses a rename that never replaces, Aera checks the name is free and then renames, as GIO does. Where it can't make unnamed temporary files, a new item is written under a hidden name, removed if anything fails.

# Password-protected archives

- Extracting a ZIP (AES or ZipCrypto), 7z or RAR archive that has a password asks for it, as GNOME's Files does, and asks again when it's wrong.

# Phones and cameras

- Phones and cameras show under Drives. An iPhone's photos open from its own storage (DCIM), and its apps' documents are named and badged as their apps. Devices found last time show at once on starting.
- Phones, cameras and network shares are quicker to browse: thumbnails already made are used before a file is fetched, files are fetched two at a time, a file the device won't send isn't asked for again, and a folder's listing is kept for coming back to.

# Dragging a folder

- A dragged folder's card has the folder's shape, its shadow following its tab and body. The cards behind it and the tile left behind dim solid rather than see-through.
- A picture with transparent parts fades its type colour out as it fades in, rather than the colour snapping away at the end.

# The main menu in the sidebar

- The main menu is a ☰ at the end of the sidebar's header, which is titled Aera, centred. At phone width it's on the places page. Before, it was a … in the folder's header.

# Skaera's look

- Text is Inter's variable font on Skaera's type scale, and grows with GNOME's Large Text setting.
- Buttons, fields and bars are Skaera's rounded rectangles, and focus rings and fills follow their corners.
- Dialogs and the search bar open on Skaera's spring.
- At phone width, alerts rise as sheets too, as every other dialog does, and a page's title sits in the middle of its header.
- The text caret and selected text are in the accent colour.
- The folder view's foot casts no shadow: there's no bar there.
- A picture finished after thumbnails were turned off is dropped rather than shown.
- Release builds are optimised as one program (fat LTO, one codegen unit), and debug builds optimise their dependencies.

# The shared toolkit is Skaera

- The shared GPUI fork is now Skaera, at `../skaera`, and Aera depends on its one `skaera` crate, with the shared widgets at `skaera::widgets`.
- `AERA_NO_A11Y`, `AERA_SHM_FRAMES` and `AERA_LINEAR_FRAMES` are now `SKAERA_NO_A11Y`, `SKAERA_SHM_FRAMES` and `SKAERA_LINEAR_FRAMES`, the same names in every app on Skaera.
- The toolkit's name is spelled Skaera, not Skaero as it first was, so the variables above start with `SKAERA_`.

# GPUI from a shared fork

- The patched GPUI, blade-graphics and kbvm moved from `vendor/` to `../gpui-fork`, a repository shared with Skiff that keeps each change as its own commit over the pristine releases. The code Aera builds is unchanged; GPUI's tests now run in that repository.
- The window's frame and buttons are the fork's shared widgets, as Skiff's are: the window's outline is drawn just outside it, translucent, rather than solid inside it. The window buttons and the header's double click follow GNOME's settings as before.
- About Aera is the About dialog in the fork's widgets, as Skiff's is. Its rows are a settings group with chevrons, Back is a round button, and the shadow under its header is the shared one. What's new reads the changelog without its Markdown marks.

# Tidying after the move to a shared core

- A drag that moves from a folder onto a file in the search results no longer opens that folder a moment later.
- Folders are drawn in one palette. The folder colour and accent folder settings are gone, and an older settings file drops them when it's read.
- A dragged stack stays as it is over a file instead of dimming.
- Automatic updates from the desktop installer find cargo and distrobox wherever they're installed and cope with any characters in their paths. `--remove` also removes the update timer.

# Neutral folder drop highlights

- Folder drag targets and sidebar spring-open countdowns use the neutral selection palette; their outlines match keyboard focus in both themes, independently of the desktop accent.

# Phone sheets keep their shadow inside the window

- A full-width sheet no longer casts a second shadow into the floating window’s transparent resize margin as it opens or closes.

# About Aera in the main menu

- About Aera shows the app version, recent changes and credits. System details can be copied into a bug report. Pages slide in and back, with a close button in the top-right corner.

# The sort button holds still between folders

- At phone width, going from one folder into another, the header's sort button stays as it is instead of fading out and back with the page sliding in: both pages have it. It still fades in coming from a page without it, such as Browse's list.

# A menu lights nothing until the pointer moves

- A menu opened under a pointer that hasn't moved, as a right click's opens beside it and, near a window's edge, shifts until a row lies under it, lights no row for that. Rows light up once the pointer moves. The keyboard's row and a menu's current choice, such as the sort order, show as before.

# A sheet sinks smoothly

- At phone width, a closing sheet starts gently and speeds away as it leaves. It sank on its fade's curve, fastest at first while all of it was in view, its first frame jumping nearly 200 points, so the close looked as though it ran at a lower frame rate than the open; both draw 60 frames a second.

# The window's outline is one shade all the way round

- The window's outline is drawn in a solid shade, the one its 7% white wash gave over the window's background. As a wash it took on what was under it: at phone width, darker beside the page dimmed behind a sheet than beside the sheet itself, so it seemed to light up where the sheet began. Dialogs and menus keep their wash.

# Shorter Settings sheet, full width again

- At phone width, Settings and Keyboard shortcuts rise to three fifths of the window rather than nearly all of it, their pages scrolling within; a short page no longer leaves most of the sheet empty.
- Sheets span the window's width again, with no outline: the window's own colour, a soft shadow above, rounder top corners and the handle. The inset, floating sheets are gone.

# Sheets float clear of the window's edges

- At phone width, a sheet sits 8 points in from the window's sides and bottom, every corner rounded, with a faint edge of its own, the soft shadow and the handle. Across the window's full width, the window's outline ran down the sheet's sides while its top corners curved away from it, leaving a dark wedge at each.

# Sheets without outlines

- At phone width, sheets have no outline. Each is the window's own colour, lifted off the page dimmed above it by a soft shadow cast upward, with rounder top corners (20 points) and a handle centred on top, as a phone's sheets are. Outlined, a sheet's edge ran into the window's own and it read as a box inside a frame. (Briefly a shade lighter instead, it matched a dark desktop's grey around the window, which then seemed to end where the sheet began.)

# Sheets at phone width, for every panel and form

- At phone width, Properties, Compress, renaming several items and signing in to a server rise from the bottom as sheets across the window, as Settings and Keyboard shortcuts do. One rule decides it (`Surface::is_sheet`): panels and forms are sheets; questions and alerts, such as Empty Trash or a new folder's name, stay dialogs in the middle.

# HEIC photos from phones get thumbnails

- A 24 megapixel HEIC, as a phone takes, showed no thumbnail: its decoder refused anything over 24 million pixels, and the whole photo took the sandboxed decoder past its two seconds and its memory. A tile's picture now comes from the small preview the camera stores beside the photo, decoded in a few milliseconds and 10 MB rather than two seconds and 180 MB, so folders of phone photos fill in quickly too.
- Quick look and large tiles decode the photo itself, up to 32 megapixels, with 5 seconds and 512 MiB, as a video's poster has; a bigger photo shows its preview.

# A click between Recent's cards lets the choice go

- Recent's cards are as wide as their pictures, each in the middle of its share of the row as a tile is in its lane, so the space between two cards is the page's: a click there lets the chosen items go, as between tiles in a folder. Stretched across their shares, nearly all that space was a card's own, and a click between two pictures chose or kept the card under it. Names under a card are cut to its picture's width, as a tile's are.

# Undo reaches only this session

- Ctrl+Z undoes only what was done since Aera opened, as in other file managers. The history was kept across restarts, so pressing Ctrl+Z on a fresh start undid something from an earlier session, such as a file made or moved in a folder not in view, with a card that didn't say what. It's no longer saved to `~/.local/state/aera/undo`.
- An undo's or redo's card names no item: it named whatever was chosen at the time, which wasn't what was undone.

# Corner cards that move

- Cards in the bottom-right corner rise into place, a little past and back, and a finished one slides away to the side rather than vanishing, after its time or when closed.
- A finished card shows how long it will stay: a line along its bottom drains over four seconds. With the pointer on the card the line stops, and the card stays as long as it's there.
- On the item's picture, a green tick pops in when the job is done, or a red mark when it failed; a failed card now shows the item's picture too. Without a picture, the tick is green.
- A finished job's card doesn't rise in again over the progress card it replaces: its words fade in, in place.
- Cards have a hairline edge, as other floating surfaces do.

# Undo with nothing left to undo says nothing

- An undo or redo whose items have gone since, or have other items in their place (as after files were tidied away between sessions), skips them quietly instead of stopping with "Couldn't finish undoing". When nothing at all was left to undo, Ctrl+Z does nothing and shows no notice, and the stale entry is dropped instead of stopping every undo after it. An undo that would overwrite something still stops and says so.

# Selection mode at phone width

- At phone width, selection mode's done button, count and Select all take the header's place, the page title and search field folding away, and Copy, Cut, Trash and the item menu take the tab bar's place along the bottom. Before, the count was a row of its own under the header, above the search field, and the actions floated over the files just above the tabs.

# Smoother circles in selection mode

- Leaving selection mode, the circles fade as they shrink a little, rather than shrinking to nothing: their ring filled them as they went, leaving a white dot. Ticked ones stay ticked while they fade.
- Ticking an item, its circle pops a little and the tick fades in at its full size. The tick used to grow, and an icon is drawn a whole number of pixels wide, so it stepped from size to size.
- A circle stays centred as it grows and shrinks, in a box placed on whole pixels; placed on whole pixels itself as it changed size, it wobbled.

# The countdown fill keeps inside, and an even circle

- The fill that rises in a folder or sidebar place while a drag rests on it stays inside its rounded outline. It was a shape of its own, rounded only as much as its own height allowed, so its corners stood out past the curve while it was low; it's now the whole outline, cut off at the fill's level.
- Selection mode's circles sit on whole pixels, so an empty one's ring is as thick at the sides as at the top and bottom.

# A lighter empty circle in selection mode

- An item not yet picked shows a white ring, barely filled, with a soft shadow so it still shows on a light picture. Filled dark, it read as a hole punched in a folder.

# A plainer close dialog

- Closing during a file operation asks only "A file operation is still running.", with its three choices side by side in one row reaching both edges of the dialog, each growing from its label's width: **Keep open**, **Stop and close** and **Close when done**. The dialog is a little wider to fit them; in a window too narrow for that they stack, all one width. Before, they wrapped unevenly, two in one row and one below.
- The record of folders copies build in is readable by the user alone, as the undo history is.

# Closing, logging out or stopping during a copy

- Closing the window during a file operation now asks instead of only saying to wait: **Close when done** closes once every job has finished, **Stop and close** stops them (removing anything half copied) and closes, and **Keep open** carries on.
- While a file operation runs, GNOME asks before logging out or switching user, naming Aera's copy.
- If Aera stops partway anyway (killed, crashed or the session ended), the hidden half-built copy or extraction it left is removed on the next start. Aera notes each folder it builds in and which run of Aera it was, and removes only its own unfinished items from runs that have ended.

# The selection bar never covers the last item

- While selection mode's bar is up, folders, search results and Recent leave room for it under their last item, so the last item can always be scrolled into view and picked. Going to an item with the keyboard keeps it above the bar too. The room opens and closes as the bar rises and falls.

# Every view's items work the same

- Items in a folder, in search results and in Recent are now drawn from one piece of code for what an item does: the press and its tap, holding to start selection mode, picking with Ctrl, Shift or the mode, opening, the menu and dragging. A change to items now reaches all three views at once; before, each had its own copy, and Recent and search fell behind.
- Recent gains selection mode: hold a card or row to start it, with circles, the count and Select all, and the bar's Copy, Cut and Trash.
- In Recent, Ctrl+C and Ctrl+X copy and cut the picked items.
- With double-click to open, a single click in Recent now chooses the item, as in a folder.
- In selection mode, a press on empty space keeps the picks, and a rectangle adds to them.

# Selection mode in search results

- Holding a search result starts selection mode there as in a folder: circles on the results, a click picks rather than opens, and the header counts the picked results. Copy, Cut and Trash in the bar act on them wherever they are, and **…** opens the result's menu. A new search ends the mode.

# Hold an item to start selection mode

- Pressing and holding an item for half a second starts selection mode with it picked, as on a phone. The item presses in while a ring fills around it in the accent colour, then its tick pops in.
- In the mode every item has a circle in its corner (in list view, at the row's start, the rows sliding over to make room). A click picks or lets go of an item instead of opening it, and its tick pops in or out.
- The header shows how many are picked, with a button to leave and **Select all**. A bar of pills rises from the bottom: Copy, Cut, Trash and **…** for the item menu.
- The mode ends with the ×, Escape, letting go of the last item, acting on the items, or going to another folder. A hold that moves off is a drag as before.

# No Select items mode

- The folder menu's **Select items** mode is gone, with its **Finish selection** button and the check circles it put on items. Several items are still picked with Ctrl+click, Shift+click, a selection rectangle, or Ctrl+A.

# Empty Trash takes anything

- Emptying the Trash failed with "Trash removal budget exhausted" on an item with more than 100,000 files or folders nested more than 64 deep, as a build folder such as `.gnome-builder` is, and removed none of it. Those limits are gone, as in Nautilus: it removes everything, walking down without recursion so depth can't run it out of stack. Every safety check is kept.

# No stray corner as a drag starts

- Starting a drag could show a second, differently placed card corner beside the one lifting off its tile, now and then, in list views and Recent. For the drag's first frame, before Aera's own card was drawn, Aera showed the compositor's drag icon, which has its own size, place and rounding. It stayed up for as long as GNOME took to start the drag, which on a real desktop was sometimes close to 200 ms. Over the window the icon now stays hidden; it only shows once the card would cross the window's edge. Found by logging the card and icon on the desktop where it happened.

# A drag's card has an edge

- A dragged picture now has a floating surface's one-point edge and shadow, as menus and dialogs do. Its corners were always rounded, but a picture dark in a corner, against the dark window, hid the rounding, so the corner looked square or cut off. Checked with the real pictures that showed it.

# Drag cards on whole pixels

- A dragged item's card, and the cards gliding back or flying into a folder, are now placed on whole device pixels. Following the pointer, a card sat between pixels, and at fractional display scales its picture and the backing under it rounded to different pixels: a sliver of one showed past the other, as a square-looking corner or a dark line along an edge, now and then. Seen in list views and Recent; reproduced in headless sway at 150%.

# Job cards: the item, Undo, and failures in the corner

- A finished job's card shows a small picture of the item it acted on, the message, **Undo** and a close button. It leaves after about 4 seconds, or stays while the pointer is on it.
- A failed job reports in the same corner, with an alert, what failed and the error's first line, and stays until closed; **Details** opens the error in full. Before, it opened a dialog.
- Running jobs' cards share the look: the item's picture, title, detail, bar and Cancel.
- Plain messages ("Copied path") use the same card, with a check.

# Recent: a click between items lets the choice go

- In Recent, a plain click on the page between items clears the chosen items, as in a folder.

# Recent's list zooms; a cancelled drag takes every item home

- Ctrl+plus and minus size Recent's list rows along with its cards; at 100% they're the standard 56 points.
- A cancelled drag of several items glides each of them back to its own tile, not only the one in front.
- In Recent, a cancelled drag glides back to its row or card as in a folder; it had faded where it was let go.

# A drag names how many items it carries

- A drag of several items names its count under the stack, "3 items", in a soft dark pill (white in the light theme), instead of an accent badge ringed in the window's colour on its corner. The compositor's drag image shows the same.
- A copy's green "+" moves to the stack's top left corner, clear of the label.

# A folder lifts to a drag

- Over a folder that will take the drop, the folder now lifts, a little bigger and higher with a soft shadow under it, instead of opening its mouth with papers rising out of it, which looked broken. The ring and the filling background stay.

# The stack's back cards are solid

- The items behind the dragged one are dimmed by colour, a folder's palette blended toward the window and a picture shaded, instead of being made see-through.
- A dragged folder keeps the pictures in its tray when the drag opens another folder or its own leaves the listing; it showed a placeholder.

# Dragging into a folder feels alive

- Picking up several items, the others fly from their tiles into the stack and the count pops in; the tiles they left stay, faded, until the drop.
- Over a folder that will take the drop, it's ringed in the accent and opens its mouth, its back and two sheets rising above it, while the stack shrinks toward its corner so the opening shows. Over a file, the stack dims.
- Resting on a folder, in the view or the sidebar, its highlight fills from the bottom and blinks twice before it opens.
- Ctrl now switches between copy and move mid-drag, as in GNOME Files, and a green "+" shows a copy.
- Dropped on a folder, the stack flies into its mouth and the folder bounces as it closes. Where the items came from, the rest glide together.
- Fixed along the way: after a drag opened a folder, it kept its pictures (it showed placeholders), it could drop on the new folder's empty space (it was refused), and cancelled, it fades where it is instead of gliding to a tile that's no longer shown.
- Motion lives in `view/drop_motion.rs`, with unit tests for the countdown, the fly-in path, the count's pop and the folder's open, close and bounce.

# Recent's list grouped by day

- The list under Recent's cards is grouped under Today, Yesterday, Past week and Earlier. Rows are compact (56 points, the picture 52 wide) with the folder under the name, and the time at the end: the time for today and yesterday, the weekday and time in the past week, the date before.
- Rows are 4 points apart, so chosen rows next to each other no longer run together.
- Only the headings and rows in view are built, as before.
- The cards behind a multi-item drag peek out 8 points instead of 6, to read more clearly.

# Dragging several items looks like several

- A drag of several items shows as a stack: the item dragged in front, up to two more behind it, dimmed and up and to the right, and how many go in an accent pill on its corner. Before, only the dragged item showed (the count only appeared in GPUI's fallback drag view, which a real drag hides).
- The compositor's drag image, shown outside the window, is the same stack, composed in `jobs::stack_drag_picture`, with the count rendered from SVG.

# A drag resting on a folder opens it

- Hold a drag over a folder in the view, among search results, or on a place in the sidebar (Home, the folders, Filesystem, a mounted drive) for 1.2 seconds and it opens, the drag carrying on, so it can drop deeper in. Passing over doesn't open anything.
- A drop on a folder of items from another folder, as after a drag opened this one, now copies or moves them; before, it was ignored.

# Dragging several items, in search results and Recent too

- Dragging one of several chosen search results drags them all, from whichever folders they're in. Before, only the one under the pointer went.
- Recent's items can be chosen: Ctrl+click toggles, Shift+click chooses a range, Ctrl+A all, Escape none. Dragging one of them drags them all; dragging another drags it alone and chooses it.
- A drag's items are described relative to the view's folder when they're all inside it, otherwise to the deepest folder they share. Items from subfolders dropped onto a folder now go through the usual copy or move. The quick move-by-name is kept for items that sit directly in the view's folder.
- Tests cover dragging several selected items in a folder, in search results (dropped onto a folder, they move there) and in Recent.

# Recent scrolls faster, and loads thumbnails as the file view does

- Recent builds only the rows in view, plus a few either side, instead of all of its up to 100 items every frame. With 100 files in headless GNOME, scrolling takes about a third of the main-thread time it did, and opening Recent about a seventh.
- Recent asks for thumbnails only for what it shows, keeps those from being evicted, and drops queued work for rows scrolled away, sharing the file view's code for it (`keep_previews`).
- A folder in Recent shows its miniatures' pictures, as in the file view; they weren't requested before.
- The keyboard still reaches every item: moving to a row that isn't built works out where it is and scrolls there.

# Recent: files moving between the cards and the list fade in place

- A file moving up from the list into the cards, or a card pushed down into the list, now fades in at its new place. Sliding from its old place drew it in its new shape where the other had been: a card where the row was, and a row hanging off the page from where the card was. Items that keep their shape still slide.

# Recent no longer slows the app down

- Every frame, each shortened label ("…") was laid out by the font shaper again, twice, bypassing GPUI's caches. Recent's long file names and folder paths made each frame slow, so hovering and animations lagged. GPUI's line wrapper now remembers where it cut each label.
- Measured in headless GNOME with an empty thumbnail cache: opening Recent takes about a third of the main-thread time it did, and hovering over it 3 to 7 times less.

# Cleanup

- The media and poster workers read their input through one unbuffered reader instead of two copies.
- The tests that read Aera's own source share one walk of `src`.
- The kbvm fix is written up for upstream, with a reproduction, in `vendor/upstream/kbvm.md`. It hasn't been sent.

# Screen readers: every control named, with its role and state

- Icon-only buttons are named, the window buttons included (Close, Minimize, Maximize or Restore). Search says whether it's on, and Sort and Menu whether their menu is open.
- Settings' switches read as switches, on or off; segmented choices as radio buttons in a group, one chosen; the default sort order row as a button naming the order.
- The sidebar is a "Places" landmark with its headings as headings, each place saying whether it's shown. Breadcrumbs are named buttons. Settings' and Shortcuts' pages and the phone layout's Recent and Browse are tabs, the shown one selected.
- GPUI's test platform keeps the accessibility tree, and a UI test checks every control in it has a name and the right state. GPUI no longer logs a warning every frame about the tree having nodes.

# Frames in the GPU's own tiled layout

- A dma-buf frame is laid out the way the GPU draws fastest, in a tiled layout (a DRM format modifier) that both the GPU and the compositor take, instead of row by row. Only single-plane layouts are used; with none in common, frames stay linear. `AERA_LINEAR_FRAMES=1` forces linear, for comparison.
- Aera reads the layouts the compositor takes before its first window opens (one Wayland roundtrip at start).
- Checked in headless mutter and sway on an AMD GPU: both settle on the same tiled layout, and frames, the menu popup and scrolling draw exactly as before.

# Frames handed over without waiting on the GPU

- A dma-buf frame now carries its drawing's completion: Vulkan exports it as a sync file when the frame is submitted, and Aera attaches it to the frame's dma-buf (`DMA_BUF_IOCTL_IMPORT_SYNC_FILE`), so the compositor waits for the GPU itself, as with a Vulkan swapchain. Aera's main thread no longer waits for each frame to finish: in headless mutter, the time a frame holds it fell from 719 to 118 µs at the median (p90 811 to 203 µs). Shared-memory frames, and kernels before 6.0, still wait.
- blade-graphics exports a submission's completion as a sync file (`submit_with_sync_file`, via `VK_KHR_external_semaphore_fd`).

# Touchscreens

- Aera reads a touchscreen. A tap clicks and two quick taps double-click; dragging a finger scrolls what's under it, coasting when let go mid-swipe; holding a finger still for half a second opens the item's menu. GPUI has no touch events, so `wl_touch` is turned into the pointer input it understands (`platform/linux/touch.rs`, with tests). A finger leaves nothing hovered.
- A touchscreen that goes away and comes back is picked up again.
- A menu opened by touch takes no popup grab: GNOME's mutter 51 crashes granting one for a touch, which on a real desktop would take the session down. Aera still closes it on any press in its window.
- Checked in headless mutter with injected touches: tapping a place opens it, a swipe scrolls 300 files, holding opens the native menu where the finger is, a tap elsewhere closes it, and mutter stays up.
- Also checked, with no change needed: fractional scales of 125%, 150% and 175% and a window moved between monitors at 150% and 100% stay sharp, with edges on whole pixels.

# The vendored crates' own tests run

- GPUI, blade-graphics and mp4 are workspace members, so `cargo test -p gpui --lib --features test-support` and `cargo test -p mp4 --lib` run their tests; plain `cargo` commands still act on Aera alone. kbvm's tests need files its published crate doesn't ship, so it stays out.
- GPUI's default features are Wayland alone, as Aera builds it.
- New GPUI tests: the keyboard adapter against real US and German keymaps (characters, Shift, Caps Lock, Ctrl, the second layout and its name, a dead key composing é), and the frame rotation (images held until the compositor releases them, a skipped frame redrawn on release, releases from an old set ignored).

# Pure Rust: the Wayland protocol and frames without libwayland

- Aera speaks Wayland through wayland-rs's Rust backend; `libwayland-client` is no longer used. Vulkan's window surface works only through libwayland, so windows don't use one: each draws into three images and hands the finished one to the compositor as a dma-buf, or copies it into shared memory where the GPU or compositor can't share one (`AERA_SHM_FRAMES=1` forces this). Checked under headless sway and GNOME's mutter: colours match the old build pixel for pixel, and menus, typing, resizing, transparency and fast scrolling all work.
- Portal dialogs get Aera's window as their parent over `xdg_foreign`, in Rust.
- blade-graphics is vendored to export images as dma-bufs.
- The build needs no development headers, only a linker.

# No C in the build, linking only the C library (steps 1 and 2 of pure Rust)

- GPUI's HTTP client is gone, and `ring`, `reqwest`, `rustls`, `tokio` with it: Aera never loads anything over the network. The vendored `xattr` patch, needed only by that client's tar code, is gone too.
- GPUI's stack guard (`psm` and `stacker`, assembly) is gone.
- Fonts in a family are matched by the CSS rules in Rust (`best_font_match`), so `font-kit`, FreeType and fontconfig are gone.
- The keyboard is `kbvm`, a Rust implementation of XKB, instead of `libxkbcommon`: keymaps, typed characters, modifiers and dead keys, checked by typing into Aera under sway on a US International layout.
- The build compiles no C or C++, and the binary links only glibc (`libc`, `libm`, `libgcc_s`). `libwayland-client` and the Vulkan driver are still loaded when Aera starts.

# Rename numbering in the folder's order; previews budgeted right; fixes from the audit

- Renaming several items **by name** numbers them in the folder's own order. It sorted with a comparator of its own, so names that differ only in case (or in non-ASCII letters) could be numbered out of the order the folder shows.
- A high-resolution preview being decoded reserves its full size against the preview memory budget. Every pending preview reserved the ordinary size, so at large tile sizes the budget was understated.
- A folder's miniatures prefer files Aera can actually show. TIFF, PSD, BMP, ICO, JXL, AI, EPS, generic RAW and AVI counted as having a thumbnail, so a folder could pick them and show type tiles instead of its photos; they also no longer start a decoder that can't read them.
- A pasted file whose name is taken becomes "Pasted text (2).txt", numbered as every other clash, not "(1)".
- One click-versus-drag limit, 4 points, for controls and files alike (files used 6).
- The in-window menus, used where native popups aren't, size to their rows as popups do, instead of a fixed 240 or 260 points.
- One helper each, where code was written several times: the menu check, menu height, window buttons, GNOME settings reads, the "item"/"items" wording, closing the window, single-name checks, hex-encoded paths, extraction's folder name, popup clean-up and context menus. "Copied 3 file(s)" now reads "Copied 3 items".

# Switches answer hover; one style for shortcut hints; cleanup and docs

- A Settings switch takes a faint tint while the pointer is anywhere on its row, the whole row being what you click. The row itself stays plain.
- Menus write shortcuts as plain text, and a test now holds every hint to the Keyboard shortcuts dialog's list. **Move to Trash** shows its key, Delete.
- Removed what nothing used: an animation set that a constant had switched off for good (folder slides, view and loading fades, a drop glow) with its fields and branches; six icons; unused editor actions; dead branches, parameters and a field; screen-reader names for controls that no longer exist; 7z and xz writing in the release build (tests only now).
- Stale comments corrected throughout (F keys, tabs, hover fades, popup fades, scrollbar presses).
- Docs rewritten to be short and current. `usage.md` is a user guide; `design.md` gains a table of decisions and their reasons; `engineering.md` describes the code as it is (modules, threads, sandbox, file safety, desktop integration, testing on headless sway and mutter) instead of a dated log. The desktop-integration, file-type and Trash-verification notes are folded in, and the README and the vendored-patch notes are current. The GPUI patch file is regenerated to match the vendored source.

# Whole menu labels; Keyboard shortcuts as a sheet; dialog scrollbars

- Menus no longer cut labels that fit, such as "Keyboard shortcuts" or "Date modified, newest first". Truncation measured a label one letter at a time, and each letter alone took a whole pixel more than it does on the line. It now measures the line as laid out. A menu popup is also as wide as its longest row needs, up to 420 points.
- At phone width, Keyboard shortcuts rises from the window's bottom as a sheet, as Settings does, with its pages as tabs along its bottom.
- The scrollbars in Settings and Keyboard shortcuts sit inside the dialog's edge, as the file view's sits inside the window's, rather than on the edge.

# Window keys at phone width

- Ctrl+W, Ctrl+Q and the other window keys work on the Browse list a phone-width window starts on. Nothing there held the keyboard, as the file view and Recent do, so the keys went nowhere.

# Hover without lag; plain Settings rows; opened captures

- Hover shows and clears the moment the pointer arrives or leaves, on files, rows, menus and the window's buttons. Fading in over 160 ms, it trailed behind the pointer. Selecting, deselecting and pressing still fade.
- Settings' rows no longer light up as a whole under the pointer. The default sort order button lights up itself, as the other pill buttons there do.
- A screenshot or screencast opened from Aera reads "Opened" in Recent, not "Captured". Opening a file already in the history updated its visit but left the screenshot tool as the last app to use it; Aera now names itself there too.

# Menus close on a click anywhere else

- A dropdown or menu now closes on a click anywhere that isn't it. Settings' sort order menu stayed open when the click landed inside the Settings dialog: the check for a click outside a menu sat on the window's root, which the dialog covers. It now watches the whole window.

# Menus round with their rows; no clipped letters; folder emblems steady

- Every menu (the in-window ones, the right-click menu, Settings' sort menu) and Browse's sections round their corners with their pill rows: the rows' curve plus the padding, so the two run parallel.
- A label clipped to its text no longer cuts its last letter, as Browse's "e" was: a line takes room for its letters landing on whole pixels.
- The emblem on a special folder (Public and the like) no longer jumps a pixel when pressed. The folder's centre, which a press scales it about, wasn't recorded on folders, so the emblem scaled about its own centre.

# Steady special-folder emblems; Browse returns to its list

- The emblem on a special folder without contents to show (Public, Templates and the like) no longer jumps a pixel as the folder is pressed and released. Resting exactly halfway between pixels, its place worked back during a press rounded the other way from GPUI's at rest.
- At phone width, the Browse tab returns to what Recent was opened over: Browse's list, where it had opened the Home folder underneath, or the folder.
- The back button's arrow and label sit evenly in its highlight: the left padding now allows for the blank either side of the arrow in its icon.

# Keyboard shortcuts in pages; no F keys

- Keyboard shortcuts is laid out as Settings is: Browsing, Files and Window down its side, each page's rows naming an action and drawing its keys as keycaps. It closes from its header, Escape or a click beside it.
- Nothing needs an F key. Rename is Ctrl+R, split view Ctrl+\\ and the context menu Ctrl+M (or the Menu key); F2, F3 and Shift+F10 no longer do anything. A test checks no listed shortcut uses an F key.

# Browse in panels, first at phone width

- At phone width Browse's places sit in a panel for each section (Folders, Storage, Drives, Network) under its heading, with the free space on the filesystem and each drive on the right, or that a drive isn't mounted. No place is marked as current there.
- Opened at phone width, Aera starts on Browse's list of places.

# A narrow resize edge

- Only a band 8 points wide just outside the window resizes it, with a slightly larger square at each corner. The whole 18 points of shadow had taken the resize pointer; the rest of the shadow now passes presses to whatever is behind the window, as GTK's windows do.

# Pills, and the design kept to

- Every control, field and highlight is a pill, round at its ends, or a circle when it's an icon alone: buttons, dialog buttons, path crumbs, the location bar and text fields, the search field, sidebar places, menu rows, two-way choices, the phone's tabs and Settings' side list. Windows, dialogs, menus and sheets keep their rounded corners, as do list view rows, Settings rows and files' pictures.
- Dialogs and menus are outlined in the window's own faint edge colour, where they had a grey frame of their own.
- Progress details read "2 of 5, 1.2 of 3.4 GB, about 30 s left", without dot separators.
- Spacing, heights and durations all keep to the design's scales (docs/design.md): Settings' side list rows are as tall as every other control on a touch screen, and movement takes one of three durations. A test now fails on spacing off the scale, a colour outside the tokens or a dot separator.

# Search at phone width, in place

- At phone width the folder's search field is where the search is typed: the title folds away above it and Cancel slides in beside it, and the results take the page. Tapping it had hidden it and opened the wide window's search bar below, which grew in with a different look and pushed the page down.

# Captured in Recent; header edges clear of the outline

- Screenshots and screencasts in Recent say "Captured", not "Opened", until an app opens them; handing one to an app through the desktop's portal, as when attaching it to a message, doesn't count as opening it.
- A header's edge stops a point short of the window's sides (and a dialog's), where it ran under their outline and darkened it.

# Properties of several items

- With several items chosen, Properties is of them all: how many folders and files, where, their combined size counted through every folder as it goes, and the room free there. It had shown the first item alone.

# Scrollbar track presses go where you press

- A press on a scrollbar's track brings the thumb to where it was pressed, gliding there over 220 ms, quick to start and easing in, however far it is; held, the thumb then drags on from there. It had moved a page toward the press at once, landing somewhere near it that depended on where the thumb started.

# File operations outlive the split view

- Closing the split view no longer waits for a file operation running in the second pane, nor refuses with a notice: by F3, Ctrl+W, the menu or narrowing the window to phone width, the pane closes at once. The operation carries on, its progress card moving to the pane that stays, which reports and refreshes when it's done.

# Posters for phone and web videos

- H.264 video recorded full range, as phones and many cameras record it, gets a poster: it was refused outright, so such videos showed only their type. Its levels are kept, not squeezed.
- H.264 in MPEG transport streams gets a poster: .m2ts and .mts, and the .mpeg or .mpg a web video is often saved as, now count as video. A picture comes from a few places through the file, as for other containers. (.ts stays TypeScript.)
- A preview worker that fails now says why on its error output, which Aera keeps for diagnosis; the containment allows that one more write.

# No split view at phone width

- At phone width the menu doesn't offer Split view and F3 does nothing; a split window narrowed to that width closes its second pane, once any file operation in it is done. A split had squeezed both panes, without the phone layout.

# Round window shadow; Settings in the window's edge colour

- A floating window's shadow fades out fully around it, its corners round. With 6 points of room it was cut off while still showing, a faint rectangle with square corners around the window.
- Settings' outline is the window's own edge colour, where it was a brighter grey.
- The Settings sheet's top corners stop just short of the window's edge, where they drew over it a second time: a brighter stub at each side.

# Recent moves; back stays in Browse

- Recent's items glide to their new places when they move, as a new file arrives in front or one opened again moves up, and a new one fades in. An archive being extracted shows at the front of Recent with its zip opening as it goes, and its folder takes that place when it's done.
- At phone width, back from a folder never leads to Recent: a folder reached from Recent, or the first opened from Browse's list, goes back to the list.
- Header edges start fading at once and ease out over 240 ms. Eased in as well, they had been slow to start.

# Header edges fade visibly

- Every header's edge, and the one along the phone tab bar, fades in and out over 220 ms, eased at both ends. It took 140 ms, nearly all of it at the start, so where a short list such as Browse's reaches its end in one step, the edge popped in and out instead of fading.

# Even dialog outlines; Recent cards at phone width

- A dialog centred in the window is placed on whole pixels. At some window sizes it fell half a pixel down or across, and its outline's top and bottom (or sides) spread soft over two rows of pixels beside the crisp others, so its corners looked uneven.
- Recent's cards at phone width show their picture and name alone, without the folder and the date.

# Phone pages slide cleanly; extracted folders in Recent

- Pages slide in 300 ms, the page underneath fading as it drifts rather than darkening: the darkening drew a band down the window beside the page on top.
- Browse's scrollbar at phone width sits in the margin at the window's edge, as Recent's does, where it stuck out past it. A test checks the edge along the tabs fades in and out on Browse.
- An archive opened in Aera, from Recent or anywhere, puts the folder it becomes in Recent. Folders other apps record, such as ones they make, no longer appear there.

# Phone width: pages push like a phone's, Recent as a grid

- Pages come and go as a phone's do: the new page slides across the window over the one before, which drifts left and darkens; going back reverses it. They had slid a short way and faded, and slid past the window's edges.
- Recent at phone width is a grid of cards, newest first.
- Settings' sheet leaves more of the window above it, and a tap there, or a click beside Settings in a wider window, closes it. Its outline is its top edge and corners, in the window's own faint edge colour; its sides had ended in broken tips near the bottom, and it was brighter than the window's edge.
- The Grey folder colour choice shows its whole name.
- The edge along the phone tab bar is covered by a test that checks it fades in and out.

# Crisp, even text

- Every letter is drawn on a whole pixel, its spacing rounded to whole pixels, whatever the desktop's font settings. Letters had been placed at quarter pixels: one landing on a whole pixel drew crisp and dark, the rest softer and lighter, so words came out partly bold. Each letter now looks the same wherever it falls, and a pair of letters is always the same distance apart.

# Phone width polish: back chevron, sliding pages, Settings as a sheet

- The back button at phone width shows its chevron: the icon wasn't among Aera's, so nothing was drawn. A test now checks that every icon Aera names ships.
- Pages slide in at phone width, a short way from the side they come from, fading in with the header's back and sort buttons; changing tabs fades the page in where it is.
- The tab bar has the page's colour instead of the sidebar's, and the header's edge eases in along its top while the page runs on under it.
- Settings at phone width is a sheet rising from the window's bottom edge, its pages as tabs along its bottom. Its folder colour choices narrow to fit, where they were cut off.
- Settings' outline is drawn over the dialog, so its corner over the side list is the same curve and colour as elsewhere; the side list's corner sat inside it and didn't match.
- A chosen option in Settings' two- and three-way choices keeps the weight of the rest, marked by its pill alone.
- Quick look opened from Recent no longer shows the card's focus ring through it: a ring under an open dialog or menu isn't drawn.

# Phone width in Aera's look; folder icons stay put

- At phone width the pages look like the rest of Aera. Browse lists the places with the sidebar's own rows and section headings, where it had grouped cards with chevrons and ruled lines; the back button and the tabs use the text colours instead of the accent, the tab shown marked like the sidebar's current place; the large title is semibold like Aera's other titles; the search field has a control's height and corners; and the header's edge appears as Browse scrolls under it.
- A pressed folder's icons no longer shift by a pixel as it shrinks: they now scale about the folder's centre from a resting place on whole pixels, rather than about their own, rounded, centre.

# Folder icons scale with their folder

- The icons on folders (the emblem on Desktop, Downloads and the like, the band's icon, and the miniatures inside) no longer jitter when a folder is pressed. Drawn as icons a whole number of pixels wide on whole pixels, they stepped a pixel at a time while the folder shrank smoothly; they're now drawn at their resting size and scaled with the folder.

# Phone width: pages and tabs

- Narrower than 600 points, Aera is a stack of pages with Recent and Browse tabs along the bottom, as a phone's file app is. Browse starts on a list of the places; a folder fills the window with a back button named for where it leads, its name as a large title, and a field to search it. It replaces the header squeezed down and the floating panel of places, which is gone.

# Double-clicking the header maximizes

- Double-clicking the header does what GNOME's title bar setting says: maximize or restore by default, or minimize, open the window menu, or nothing. It did nothing: an app drawing its own header carries the action out itself, and GPUI does nothing with it on Linux.

# Drags leave the window cleanly; Settings highlights clear the lines

- Dragged slowly out of the window, a file's card no longer gets cut off by the window's edge and then jumps to the desktop's drag icon: the icon takes over at the same place as soon as the card would cross the edge.
- A Settings row's highlight stops a few points short of the hairlines above and below it, rather than running its round corners into their straight line.

# Highlights follow the pointer

- A highlight is drawn again whenever the pointer comes onto or leaves it. In Settings, and anywhere a highlight had no text-colour hover alongside it, it followed the pointer only while something else was animating, as when the dialog opened, then stopped.

# One hover everywhere

- Every hover fades in and out over 160 ms, the same faint highlight throughout. Settings' switch rows and the default sort order row highlight again, as one, their controls keeping their own fill and edge; the sort button no longer lights up separately inside its row. Settings' two- and three-way choices and the list view's column titles highlight like any control, where they only brightened their text. Dialog buttons, batch rename's tokens and the window's buttons fade to their hover colour instead of switching at once, and the window buttons' hover is now visible: their disc lightens, where it barely changed.

# Downloads say Downloaded

- Recent marks a file "Downloaded" when a web browser recorded it last: browsers such as Firefox record what they download in the shared history, which Recent read as an open. Opened since in another app, it says "Opened".

# No Refresh

- Refresh is gone from the menus, with F5 and Ctrl+R: the view is live. A folder on a network filesystem (GVfs mounts, NFS, SMB, 9p, Ceph, AFS), where the system doesn't report changes made on the server, is now checked every 3 seconds, where Refresh was the only way to see them.

# No tabs

- Tabs are gone: the tab strip, the New tab button, Ctrl+T, Ctrl+Tab, All tabs in the menu, and dropping on a tab. Ctrl+W closes split view's second pane, gives the window to it from the first, or closes the window.

# Settings' side list as a sidebar

- Settings' side list is a panel along the dialog's left edge, in the window's sidebar colour and width, titled Settings where the sidebar has Places; the page beside it has its own title, level with the close button. It used to share the page's colour.

# Arrow keys stop on Recent

- Up and Down in the sidebar stop on Recent, between Home and the folders, rather than skipping it.

# Settings in pages

- Settings lists its pages, Display, Behavior, Sorting, Sidebar and Privacy, down its side, showing the chosen one beside them, in a 720-point dialog that keeps one height as pages change. It reopens on the page it was last on; in a narrow window the side list shows icons alone.
- Rows sit flat on the page with hairlines between them and no longer highlight; the controls do, each with its own fill and edge. A highlighted row used to turn the same grey as the sort order button on it, which then vanished into it.
- A place hidden from Recent shows its path under its name, without the "Hidden from Recent" prefix and its dot.

# Location bar of folder buttons

- The header shows the location as the folders on the way to the one shown, each a button with the standard highlight, chevrons between them and the folder shown last, in bold. Within home it starts from a house labelled Home, on a mounted drive from the drive, and elsewhere from `/`; Recent shows a clock. A click on a folder goes there; a click on the folder shown, or the bar after it, opens the location to type in. It replaces the path drawn as text with highlights behind its parts.
- Buttons keep the normal arrow cursor everywhere, the location's folders, the sidebar's places and Settings' rows included, as GNOME's do; their highlight shows they can be clicked.
- The Up button is gone: the folder before the last in the location goes up, as does Alt+Up.

# Path highlight, Recent's header edge and steadier play marks

- Moving the pointer from one folder in the header path to the next highlights the new one; the highlight used to stay where it first appeared until the pointer left the bar.
- Recent shows the header's edge when scrolled, as a folder does.
- A video's play mark is drawn as a shape rather than an icon, so it scales smoothly with its circle when a tile or card is pressed. As an icon it was drawn a whole number of pixels wide, on whole pixels, so it stepped a pixel at a time inside the smoothly shrinking circle: a jitter that showed most on small tiles. Pictures in Recent also sit on whole pixels, as a folder's tiles do.

# Split view and the sidebar appear at once

- Split view's second pane appears and goes at once, without its divider sweeping across, and F3 no longer waits for a motion to finish.
- The sidebar goes and comes back at once as the window crosses the width it needs, rather than sliding.

# Smoother resizing

- Each grid tile sits on a whole device pixel. The columns share out the width, so a tile usually falls between pixels, by an amount that changes as the window is resized: its frame was placed on whole pixels and its name and backing weren't, so they shuffled a pixel apart at every step. Now each tile moves as one.
- Split view's divider is the first pane's edge as it sweeps in or out, just as the window's edge is when resized. The first pane no longer keeps its columns through the motion and then slides its items into new ones.

# Click a folder in the path to go there

- Clicking a folder in the header path goes to it, as in Files' path bar. Clicking anywhere else on the path, the folder shown included, or Ctrl+L, opens it to type in; a click anywhere used to. The folder under the pointer highlights by itself, and elsewhere the whole bar does.

# Open with… keeps the search; Recent's menu icons

- Open with… on a search result asks for an app and leaves the search as it was. It used to close the search, which went back to the folder with the item selected, as though Open item location had been chosen too.
- Hide from Recent shows a closed eye in menus, and Show in Recent an open one, in place of the generic menu icon.

# Thumbnails for raws and long videos, and a cache that keeps up

- Camera raw files built on TIFF (DNG, CR2, NEF, NRW, ARW, SR2, PEF, SRW, ERF and 3FR) show the JPEG preview stored in them, turned as the camera was held. Only the preview is read, so large raws are no slower than their preview.
- Long videos get posters: a movie's index of up to 32 MB is read, where more than 2 MB was refused. An hour of iPhone video indexes in about 5 MB, so recordings of more than about 25 minutes showed no poster.
- The thumbnail cache makes room once it reaches 512 MB, removing those seen longest ago. Before, it stopped storing at its limit, so after that every folder's thumbnails were decoded again on each visit.
- Up to half the processor's threads decode thumbnails at once (between 2 and 8), where a quarter did (between 2 and 4).

# Narrowing never adds a column

- Narrowing the window past the point where the sidebar becomes an overlay no longer gives the grid an extra column for a moment (2, then 3, then 2 again): below that width it keeps at most the columns it had beside the sidebar.

# Closing Open with… stays quiet

- Closing the app chooser of Open with… no longer shows "Portal request didn't succeed: Cancelled", and no longer adds the file to Recent, since nothing was opened.

# Resizing reflows at once

- Resizing the window, the grid takes its new column count at once, keeping up with the window's edge, as Files' does. Items moving on top of the edge's own motion looked unsettled however they went: glided from their old places, each row moved a different distance and the grid sheared into a staircase.
- When split view opens or closes and the first pane's column count changes, every item that changes place arrives the same way, sliding in a short way from one side as it fades in, so the grid moves as one.

# A drive's space in fewer words

- At the top of a drive, Properties' Space row reads as what's free of the drive's size, over the bar. The used figure under it is gone: the bar shows it, and it was the difference of the other two.

# Open item location shows the item

- Open item location, from search results or Recent, brings the item to the middle of the view in its folder, rather than selecting it wherever it lies, out of sight down a long folder.

# A drive's space as a bar

- At the top of a drive, Properties shows one Space row instead of Used and Free: the drive's size, a bar filled to how much is used, and what's used and free under its ends.

# A drive's contents are counted, not sized

- At the top of a drive, Properties' Contents gives only how many items it holds; the space they take is Used. Their added-up size could exceed the drive's own usage on btrfs, where copies share data.

# Properties show used and free space

- Properties shows how much is free on an item's drive, and at the top of a drive how much of it is used, from the filesystem itself. There the added-up size of the files is labelled Contents: on btrfs, shared and compressed data made a 2 TB drive's files add up to 2.2 TB, which read as the space used.

# Hide places from Recent

- Folders, sidebar places, mounted drives and network locations can be hidden from Recent from their right-click menu. Their files then stay out of Recent, and Aera doesn't record files opened there in the shared history. Settings lists hidden places under Privacy, each with Show to bring it back; the list is kept in the settings file (now version 14; older files still load).

# Recent's list names end with their extension

- The Earlier list always shows names with their extension: its pictures carry no type pill and it has no type column, so with extensions hidden in Settings a file's type wasn't shown anywhere. The cards, whose pictures wear the pill, still follow the setting.

# Recent scrolls to the keyboard's item eased

- Moving through Recent with the keyboard scrolls the chosen item into view along the same eased motion as the file view's, instead of jumping; at once with animations off.

# Cancelled drags glide all the way home

- A cancelled or declined drag's card now glides the full 280 ms back onto its tile, in the file view and in Recent. A leftover limit from an older, shorter glide had removed it at 180 ms, still mostly opaque and short of the tile, which showed as a flicker.

# Long names in Recent read as in the file view

- Recent writes names as tiles do: the extension follows the File extensions setting, and a long name is cut with an ellipsis that keeps the extension, in cards and list rows alike, instead of being clipped mid-letter.
- A GPUI fix underneath: text cut to fit kept the layout from its first measurement, made before its width was known, so it could stay uncut and clipped; the cut now follows the width it is given.

# Recent updates live; its drags glide back

- Recent watches its histories and Downloads while it shows, and reads them again a moment after they change, so files opened elsewhere and new downloads appear without reopening it.
- A drag let go over Recent is declined and glides back to its place, as in the other views; Recent's items had been taken for drop targets, so the drag ended where it was.

# Recent's list pictures are drag-sized

- The Earlier list draws each item as the grid does, at the size a drag shows (96 by 78 points, without the pill), so dragging one lifts it as it is instead of growing it.

# Drag from Recent

- Recent's items drag as tiles do, each from its own folder: into other apps, onto a folder in split view's other pane, onto a tab or onto the sidebar, with the same drag picture, and gliding back when dropped nowhere.

# Recent highlights as tiles do; larger list

- Recent's cards and rows now use the file view's own highlight, fading on hover, keyboard choice and an open menu with its colours and timing, instead of an instant hover colour. The Earlier list's pictures are larger than the list view's (1.6 times), and its rows taller, so a press reads as one.

# The sidebar slides; Recent scrolls smoothly; corners stay round

- The sidebar slides away as the window narrows past the width that has room for it, and back as it widens, staying against the window's edge; the file grid keeps its columns until it has gone, then glides to the new count.
- Recent scrolls with the same eased scrolling and overlay scrollbar as the file view and the sidebar.
- No more square corners past the window's curve: at the very start and end of split view's motion the first pane keeps the right-hand corners and the divider waits until the pane can hold them, and without a sidebar the folder view and Recent round the bottom-left corner.

# Recent fits narrow windows

- Recent shows only as many cards as fit at full size, from three down to one, instead of squeezing three until their pictures overlapped; the others join the list. Narrow, the list leaves out its folder column, so file names no longer vanish.

# Recent shows downloads and answers the keyboard

- Recent also shows files that arrived in Downloads in the last 30 days, marked "Downloaded", and reads the histories Flatpak apps keep in their sandboxes, where a Flatpak browser records its downloads. Each file shows once, at its latest use.
- Recent goes through the same key handling as the file view: window and view keys such as F3, F5 and zoom now work there, and the arrows, Enter, Space, Alt+Enter and the Menu key act on Recent's own items, with a focus ring. Keys for a folder's own items do nothing in Recent.

# Recent lists what Aera opens

- Files opened in Aera are added to the shared history, as GNOME Files adds them, so they appear in Recent and in other apps' recent lists; not while file history is off. A file opened again is a new visit to its entry.
- Recent holds the keyboard, so Ctrl+W, Ctrl+Q and the other window keys work there, and its cards and rows sink when pressed and tap when opened, as tiles do.

# F3 waits for split view to settle

- While split view is opening or closing, F3 and Split view in the menu are ignored, so pressing them repeatedly no longer turns the motion round mid-way. With animations off, there is no motion to wait for.

# Split view keeps its corners while it moves; closing is quicker

- Opening or closing split view, the divider sweeps across while the second pane stays against the window's right edge, so its rounded corners stay on the window's instead of showing square mid-way. Closing takes 180 ms, starting at speed and settling, so the first pane's folder has its room back sooner.

# Items glide to new columns; the sidebar scrollbar

- When the column count changes, as split view opens or closes or the window is resized, items glide from their old places to their new ones instead of snapping there. While split view slides, the first pane keeps its split columns, so its items no longer jitter as the pane passes column boundaries.
- The sidebar's places show the overlay scrollbar the file view and Settings have, in the sidebar's right-hand padding.

# Screen readers see Aera's controls

- Aera now speaks to screen readers such as Orca through AccessKit, backported from upstream GPUI (Wayland). The sidebar places and header controls are named buttons, including the icon-only ones (Back, Forward, Up, Sort, Search, New tab, Menu). The file view, dialogs and menus follow. Set AERA_NO_A11Y to turn it off.

# Split view slides; its corner curves

- The second pane slides in from the right as split view opens and back out as it closes, over 240 ms, its folder riding along with the divider; with animations off it comes and goes at once. Its top-right corner now follows the window's curve instead of squaring it off.

# Split view

- F3, or Split view in the menu, shows a second folder beside the first. Each pane is a full browser with its own header, tabs, history and selection; the one last pressed in is in use and the other's location dims. The sidebar acts on and marks the pane in use, items dragged between panes move (or copy) as onto any folder, and settings and undo are shared.

# Connect by typing the address

- Network locations connect by typing their address in the location bar; the sidebar no longer has a Connect to server… row, and its Network section shows only while a location is connected.

# Smaller source files

- No change in behaviour: the window's 5,900-line view module is split by topic (keys, menus, drag, pointer, scroll, tiles, list, overlay, transition and controls), and its 6,000-line UI tests by area, so each part can be read and changed on its own.

# Network locations

- A Network section in the sidebar lists the network locations connected now and offers Connect to server…. Addresses such as smb://server/share, sftp:// (or ssh://), ftp:// and davs:// connect through GVfs, from that dialog or the location bar, and open like any folder. Logins are asked for in a dialog and passed to GVfs on its input, never its arguments; questions such as trusting an unknown host are shown with their choices. Locations can be copied or disconnected from their right-click menu.

# Rename several items at once

- F2 or Rename items… on a selection opens a rename for all of it: Replace changes text in the names before their extensions, and Pattern builds new names from text, a number, the current name and the modified date, numbered as shown, by name or by date. Every new name is previewed as you type; empty, slashed, repeated or already taken names are refused. Swapped names never overwrite anything, the renamed items stay selected, and one undo reverses it all.

# Drop files on a tab

- Dragging items over a tab lights it, and dropping puts them in the folder that tab shows: Aera's own items move as on a folder (copied across drives, Ctrl for a copy), and files from other apps are copied in. Tabs showing Recent or Trash take nothing.

# Recent

- A Recent place, under Home, shows the files opened lately from the desktop's shared history: the three newest as cards with a preview, their folder and when they were opened, and the rest listed under Earlier with their folder and date. Items open with a click and offer Open with…, Open item location, Properties and Copy path; Back and Forward move between Recent and folders.
- Recent follows GNOME's file history: off, it leaves the sidebar. Settings has a Privacy switch for it, which changes GNOME's own setting.

# Undo outlasts a restart

- The undo and redo history is saved in `~/.local/state/aera/undo` after every change and read back at start, so Ctrl+Z still reverses a move made before Aera was closed. Every step keeps checking that the item is the one it moved, so anything changed meanwhile stops undo instead of being touched. It is written off the window's thread, replaced whole so a crash leaves either version, and an unreadable file starts an empty history.

# Redo

- Ctrl+Shift+Z or Ctrl+Y redoes what Ctrl+Z undid, batch by batch in the order it was first done, with the same checks as undo: nothing occupied is overwritten and a replaced item stops it. Doing something new forgets what could have been redone.

# One header bar across the window

- The sidebar and the file view start with the same header bar, built in one place, so they always share its height and read as one bar. Content on both sides now begins right under it, and once scrolled their edges run level along its bottom, where the sidebar's used to sit 8 points lower.

# Clearer SD card and USB stick icons

- The SD card icon is the card with its clipped corner and three dot contacts, which stay distinct at 16 pixels where the three bars ran together. The USB stick loses the two holes in its plug, which blurred into a smudge at sidebar size.

# Distribution logos; one icon for the other BSDs

- Linux volumes show their distribution's logo for Ubuntu, Fedora, Arch, Debian, openSUSE and Red Hat Enterprise Linux, recognised from a mounted volume's os-release or a distribution named in a Linux filesystem's label; any other distribution shows the penguin. Logos are from Simple Icons (CC0).
- OpenBSD, NetBSD and the other BSDs share a generic trident icon; FreeBSD keeps its logo. The pufferfish and flag are gone.

# Every system family shown

- Installed operating systems beyond Windows are recognised from their partition types, without mounting: macOS (APFS or HFS+) with the Apple logo, Linux with a penguin, FreeBSD with its logo, and other BSDs with a window icon. A mounted Linux volume without a label is named after its distribution ("Fedora Linux"). The Apple and FreeBSD logos are from Simple Icons (CC0); the penguin was drawn for Aera as a solid silhouette, as the outlined one vanished at 16 pixels.

# Sidebar header edge; a sharper Windows logo

- The sidebar's header has the edge every header has: scrolled, the places pass under "Places" with the same shadow as the file view's and Settings' headers, fading in over the first 24 points. All three now share one definition of it.
- The Windows logo is aligned to whole pixels at 16 and 32 pixels, so its squares and the gap between them are crisp instead of edged in half-lit grey.

# Unmounted drives dimmed

- Drives that aren't mounted (unmounted, locked, or without a filesystem) show dimmed in the sidebar, icon and name, and brighten on hover like any control, so mounted ones stand out at a glance now the label no longer spells out the state.

# Installed systems shown as such

- A volume holding an installed operating system shows it: the Windows logo and the name "Windows" for a Windows partition, recognised from the Windows recovery or reserved partition beside it, and a window icon for Linux, from its root partition type, with no mounting needed. Mounted volumes are also recognised by their files.
- The sidebar shows each drive's name alone, without its state, so names like "512 GB Volume" no longer run past the edge.

# Internal disks' spare volumes

- Drives lists the volumes on internal disks that the system isn't using, as GNOME's Files does, such as Windows on a second NVMe drive; internal disks were left out entirely. The running system's own volumes, mounted elsewhere, stay hidden, as do EFI, reserved and recovery partitions. Unlabelled volumes are named by their size ("512 GB Volume"), and an internal one offers Unmount, which unmounts it alone, instead of Eject.

# Drives show what they are

- Drives in the sidebar and menus have icons for what they are: a disc, an SD card, a USB stick, a solid-state drive, a disk image, or a hard drive, instead of a hard drive for everything. A portable SSD (fixed media that doesn't spin) shows the SSD icon, the hard drive's shape with one long light in place of its two and a thumb drive (removable media) the stick; UDisks calls every USB drive removable, so that alone isn't used.

# Files open in your default apps

- Opening a file uses the desktop's default app for its type, the one chosen in GNOME Settings → Default Apps, as GNOME's Files does, through GIO. Photos, videos and everything else went through the Open URI portal, made for sandboxed apps, which can ask which app to use instead of using the default. Open With still shows the chooser, and a file with no default app, or a desktop without GIO, still opens through the portal.

# Every drag looks the same

- Every item drags as its frame at one drag size, 96 by 78 points (two thirds of the grid's frame), opaque with rounded corners and without its type pill, inside and outside the window alike. Picked up, it eases from its tile down to that size under the pointer. A file without a picture drags on a backing of the window's background, as its placeholder tint is translucent, so other tiles no longer show through it. Gliding back after a cancelled drag, that backing turns into the tile's own highlight colour as it goes, so a placeholder lands looking exactly like its selected tile and merges into it, instead of changing shade at the last moment. Programs and other icons dragged as the bare icon, smaller and on transparency; photos as their stored tile, twice the size when the sharp rendition was in use, with square corners; videos lost their play marker; and the card inside the window took whichever size that was and showed a pill the picture outside it didn't.

# Selection everywhere, to the edge

- The drag selection rectangle reaches the pane's edges, past the grid's margins and under the scrollbar, as Nautilus's does; it used to stop at the grid's edge.
- Search results select like the folder's items, in both the current folder's search and the search of its subfolders: drag a rectangle from empty space, Ctrl+click to add or remove a result, Shift+click for a range. Dragging was blocked while searching, and clicking a result with Ctrl or Shift opened it.

# Sidebar runs to the bottom edge

- The places list runs to the bottom of the sidebar, with no padding below it, so a row scrolling out of view meets the window's edge instead of being cut off above a gap. The last place keeps its spacing once scrolled to the end.

# Disk images and hand-mounted drives

- Opening a `.img` disk image attaches it read-only and mounts it, as GNOME's Disk Image Mounter does, then opens it. It shows under Drives named after its file, and Eject unmounts and detaches it.
- An encrypted `.img` (a LUKS container, with or without partitions) asks for its passphrase, as a locked drive does, then mounts and opens. It used to be detached with "This image has nothing Aera can open."
- A filesystem that wasn't closed cleanly, on a read-only device such as an image on a drive mounted read-only, opens without replaying its journal (ext3/ext4 `noload`, btrfs `rescue=nologreplay`, XFS `norecovery`) instead of failing with "cannot mount … read-only". If even that is refused, the message explains why.
- Drives mounted under `/run/media/` or `/media/` show under Drives even when the system marks their volume to be hidden, as GNOME's Files shows them. A drive unlocked and mounted by hand carries that mark, so it was missing.

# Tiles stay clickable beside the scrollbar

- The strip along the edge that takes the pointer for the scrollbar is 12 points wide, the 4-point thumb with 4 points either side, in the file view and in panels alike. At 24 points in the file view (16 in panels) it lay over the edge of the tiles next to it, so clicks there went to the scrollbar.

# Rounded drag selection

- The rectangle you drag to select files has rounded corners (10 points, less for one too small to hold them), like the tiles it selects, instead of square ones. It is drawn with every edge on a whole device pixel, so its outline stays steady as it moves instead of shimmering between pixels.

# Folder previews follow the folder's order

- A folder's preview follows the order the folder is sorted by, its own order or the default. Items with a picture of their own are still chosen first, then other files, and subfolders only fill what is left, but within each the folder's first items win and the six are shown in the folder's order; they used to be newest first whatever the folder's order. Changing the order lists the preview again, easing to the new items when the folder is in view.

# Bolder, sharper icons

- Every outline icon (toolbar, sidebar, menus, folders and their contents) is drawn with a 2.25 stroke instead of 1.75, so they hold their own beside the text at small sizes. The window buttons keep GNOME's weight.
- Icons are rasterized at exactly their size in device pixels and placed on whole pixels. They used to be drawn at twice the size and scaled back down through a linear filter, often between pixels, which blurred their edges a second time; at 1x, diagonal and curved icons such as the document and trash lose about a quarter of their half-lit edge pixels.

# Grey folders by default

- New installs start with grey folders and **Accent folders** off; the accent is a switch away in Settings. Saved choices are kept.

# The original folder shape returns, in colour

- Folders are back to Aera's original shape: one continuous outline, a tab with round shoulders rising from the left of a body with round corners, the tab a shade darker. It takes the accent, Manila or Blue like the layered folder did, which it replaces; there are no papers or flap. Contents sit straight on the body, fitted to what is there, and standard folders keep their icon and band.
- **Grey** joins the folder colours in Settings, as the folders first looked: a lighter tab over a darker body on the dark theme, mid greys on the light one. The choice slides between three options.
- Archives take the same shape, with the zip across the top of the body; on the dark grey the pull is lighter than the body so it stays visible. Drag images match.

# Drag returns are back, without the flicker

- A drag let go where it would do nothing, or cancelled with Escape, glides back to its tile again, now on any desktop. Over its own window Aera draws the drag itself where the compositor's icon would be and hides the icon, so the return starts from what is already on screen; the icon used to vanish on release and Aera's return appeared a frame later. Outside the window the compositor's icon carries the drag as before.
- The return takes 280 ms instead of 180, decelerating, and stays solid while it travels, fading only as it settles onto its tile rather than dissolving on the way.

# Dropped drags glide back without flicker

- A drag let go where it would do nothing (back on the dragged item, on a file, between tiles) glides back to where it began and fades out, as GNOME animates a failed drag, with no flicker. Aera now tells the compositor while the pointer moves whether a drop there would be taken, instead of accepting every drop and turning it down afterwards, when the icon had already gone and its own return appeared a frame late.

# No flicker after short drags; cut folders fade as one

- A short drag dropped back on the item itself, or anywhere Aera turns it down, no longer flickers. The compositor takes the drag icon away when the drop lands, and Aera then drew its own copy easing back a frame later, so the item vanished and reappeared; the drop now just ends.
- Cut folders and archives fade as one solid shape instead of through layered opacity, where the back, papers and band showed through the flap. Their colours are blended halfway into the tile's background, and only their tray pictures and pill fade by opacity. Items arriving in a folder are drawn the same way.

# Window buttons stay lit while dragging files

- Dragging files or folders no longer dims the window's buttons as if the window were in the background. A drag takes the keyboard from the window, as a popup or a window move does, and those already kept the buttons lit.

# Plain pointer while dragging

- Dragging files keeps the normal pointer instead of GNOME's copy cursor with a plus. The drag now offers moving as well as copying and, dropped on Aera, settles on a move; Aera still decides itself whether items move or copy, so Ctrl still copies. Drags from other applications are still taken as copies, and another file manager receiving Aera's drag now chooses between moving and copying itself.

# Current behind other windows; prompt tray changes

- Aera keeps drawing while it is in the background. GNOME stops asking a covered window, one on another workspace, or one shown only in the overview for frames, and Aera drew only when asked, so a theme change or finished job waited until the window was uncovered and then flickered into place. A window that needs drawing now draws on a timer while its frames are held back.
- A folder's tray eases to its new contents as soon as a paste, undo or other change in the open folder finishes, instead of up to three seconds later. Listings carry no folder versions to tell which folder changed, so the folders whose trays show list again; each takes microseconds.

# Trays ease only for changes in view

- A folder's tray eases to new contents only when the change happens while its tile is in view. Coming back up from a folder you pasted into or emptied, its tile shows the new contents at once instead of replaying the change.

# Drags move; trays ease after pastes and undos; a gliding zip

- Dragging items onto a folder moves them, as GNOME does, instead of copying; Ctrl makes it a copy, and across drives it copies unless Shift forces a move. In the running app every drag is native and came back as an import, which always copied, folders included.
- A folder's tray eases to its new contents when items are pasted out of it, undone back into it, or otherwise change while its parent is open. A change seen by the file watcher cleared the previews and listed the folder from scratch, so it snapped; the old tray now stays until the new one eases in, and folders whose contents changed refresh at once rather than a few seconds later.
- The zip pull glides again. Progress now follows the job through two easing stages, so its speed changes gradually instead of catching up with each report and stopping, the stop-and-go that read as a wobble; the pull moves at exact positions as one rigid shape.

# Pasted items selected; clearer placeholders; a steadier zip

- When a copy, cut-and-paste or drop finishes, the items it brought into the open folder are selected together, the first one focused and in view.
- A file without a preview keeps its placeholder distinct from the selection. The placeholder's tint is now laid over the tile's highlight rather than opaque, so it looks the same on the window's background but lifts above a dark selection and sits below a light one; it used to match the dark selection's grey.
- The zip's pull moves a device pixel at a time as one rigid shape, instead of at fractions of a pixel where its edges and width shimmered against the teeth.

# Folders fill and empty smoothly

- A folder that gains its first item fills over 240 ms: its papers rise from behind the flap, the tray fades in and a standard folder's icon passes from the centre to its band. Losing its last item, it empties the same way in reverse. It used to switch between the empty and full art at once.

# Zip teeth back; folder trays in their own lane

- The zip has its individual teeth again, interlocked behind the pull and parted ahead of it, each on whole points; the pull keeps its smooth movement.
- Folder previews have a worker of their own, so a folder's tray never waits behind pictures being decoded. Measured on real folders, listing takes microseconds and a date sort under a millisecond, so contents already appear on the first frame; trays were the part that could queue.

# Consistent zip, steady progress, a gentler empty folder

- An archive's zip ends a little in from the folder's edge, its pull resting at that end, the same at rest and as it zips or unzips; the track no longer runs on past the pull at the end of a job.
- Progress bars and zips move at the job's measured pace between reports, trailing them slightly, so slow jobs glide instead of starting and stopping. They never pass the real progress.
- When a folder's last item goes, "This folder is empty" fades in with a slight rise instead of appearing at once.

# Smoother zips; focus after extracting

- The extracted folder, or a newly made archive, takes the focus and selection when its job finishes.
- A closed archive's zip pull rests at the right end, where zipping ends and unzipping starts, instead of further left; the pull no longer jumps back when a job finishes.
- The pull moves exactly with the work instead of a point at a time, and the teeth are a single strip when closed and two thin rails when open, instead of single teeth that showed as uneven dots.

# Folder trays ease to new contents

- When a folder's preview changes (as showing or hiding hidden files changes what it holds), its tray eases from the old layout to the new one over 240 ms, files it didn't show before fading in; a tray that wasn't there fades in whole. They used to swap at once.

# Sorting and hidden files animate

- Changing the sort order animates: items glide to their new places, those moving far starting just past the visible rows and fading in. A pure reorder didn't animate at all, and items moving more than two rows only faded.
- Showing or hiding hidden files updates in place instead of reloading the folder, so the view doesn't flicker: hidden items fold away or fade in while the rest glide. Folder previews refresh in place for the new setting.

# The view follows the selection when sorting

- Changing the sort with an item selected scrolls just enough to show that item in its new place (the focused one, or the first selected), instead of leaving the view where it was.

# Zipping and unzipping

- Compressing shows the new archive's zip closing in the grid as the work goes, its pull travelling left to right with the teeth behind it interlocking. Extracting shows the zip opening, the pull travelling back right to left with the teeth behind it parting. They replace the dimmed tile and bar; the list keeps its bar.

# Settings' header moves the window

- Dragging Settings' header moves the window, as a header bar does, and double-clicking it maximizes; the close button over it keeps its clicks.

# Close button in the corner; buttons stay lit

- Settings' close button sits 8 points from the dialog's top-right corner, as GNOME's dialogs have it, with the title level beside it.
- The window's buttons, and a dialog's close button, no longer dim while a menu of Aera's own is open or the window is being moved: the popup or the move takes the keyboard, but the window is still in use.

# Archives in the folders' colours

- Archives take the folders' colours, Manila, Blue or the accent, instead of amber, with the zip shaded from the front.

# Archives look like archives

- Compressed archives are drawn as closed amber folders with a fine zip across the top, its pull hanging down, keeping their type pill; the tab meets the front on a shared square edge. Packages, disk images and comic books keep their type tiles. Their drag image matches.

# Settings in the grid's colours

- Settings has the file grid's background instead of the panels' lighter one.
- The wheel anywhere in Settings scrolls its list, its margins and title included; at its right edge, beside the scrollbar, it did nothing.

# Standard scrollbars

- Scrollbars linger 1.5 s after the pointer leaves them before they fade, instead of fading at once.
- The wheel scrolls Settings, menus and dialogs while the pointer is on their scrollbar, which sits beside their content and so didn't pass the wheel on.
- The file view's scrollbar and every other one now share one definition: the same thumb, colour, opacities, insets and timings, showing 800 ms after scrolling (the file view's was 550 ms).

# Flat folders

- Folders are flat: the back and the front flap are each one solid colour, without their top-to-bottom gradients or the lit line along the flap's top. The papers, preview tray and standard-folder band stay. This applies to Manila, Blue, accent folders and the drag image.

# Settings closes from its header; softer header shadows

- Settings has no footer: the Done button is gone, and Settings closes from a close button in its header, the window's own, or with Escape. Its list runs to the dialog's bottom edge, with the dialog's spacing after the last group.
- The shadow under headers, where content scrolls beneath, is a little softer: 42% black at most in the dark theme (was 52%), 11% in the light one (was 14%).

# Clean selection corners; tinted switch knobs

- The text selection in fields stops a whole pixel inside the field's clip. The field's box can end halfway through a pixel, and a selection reaching that edge kept or lost the row there triangle by triangle, leaving a tab at one corner.
- A switch that's on has a knob of white with a little of the accent, as a busy folder's papers take a little of the folder's colour.

# Square fills stop at their edges

- Fills with square corners and no border (text selections, dividers, bars) no longer paint a pixel past their edges. GPUI (vendored) draws every rectangle a pixel larger so its edges can be antialiased, but square, borderless ones skipped the edge calculation and filled that margin solid; clipped, it showed as tabs at a selection's corners. They now fade out at their edges like rounded ones.

# Level text selection

- Selected text in fields (renaming, new folders, the location bar) is highlighted by a crisp, level rectangle, as is the caret. Their edges fell between pixels, so the selection's corners antialiased unevenly and it looked tilted.

# One Escape closes header menus

- Escape, or choosing an item, closes the overflow (…) and header sort menus at once. Closing their popup cleared only right-click menus, so the menu's in-window copy took its place and needed a second Escape.

# Neutral highlights with the accent

- Highlights no longer take the accent colour: the sidebar's current place, menu rows, the open tab and the chosen segment of a two-way choice are neutral grey again, like selected files. The accent stays on main buttons, switches and (by default) folders.

# Accent colour

- Aera follows the desktop's accent colour (XDG portal `accent-color`), read before the first frame and followed live, falling back to GNOME's blue.
- Highlights other than file selection take a tint of it: the sidebar's current place, menu rows, the open tab and the chosen segment of a two-way choice. Selected files and hover stay neutral.
- Dialogs' main buttons and switches that are on take the accent, with white text.
- Folders take the accent by default, shaded for the back, flap, tray and band. **Settings → Display → Accent folders** turns that off and brings back the Manila or Blue choice.
- Settings file version 13 adds `accent_folders`; older files keep accent folders on.

# Steady type pills in a press

- A file's type pill moves smoothly with its picture when pressed. Its background snapped both ends to whole pixels on every frame, so it jumped and flickered a pixel at a time against the text and picture; on a file's frame it now keeps its exact place with a whole-pixel size. Pills that don't move (the list's type column, search results) still snap.

# Native menus without their own motion

- Native menus (right-click, the header's sort and … menus, and Settings' sort menu) appear and close at once, as GNOME's own menus do, leaving any animation to the desktop. The spring, the right-click pop and the fade are gone from them.
- The in-window menus are back to their original spring (210 ms, damping 0.7).

# Calmer right-click pop

- Right-click menus bounce less: from 90% to about 101.6% at a damping of 0.5 (was 85% to 104% at 0.4).
- Their text no longer shimmers as they pop: only the panel scales and bounces, while the rows stay at full size and fade in as it settles. Text redrawn at each passing size, even in half-pixel steps, shimmered.

# Livelier menus

- Menus open with a livelier spring: from half their height over 280 ms, damping 0.55, with a visible settle and no wobble (was 210 ms at 0.7, from 60%).
- Right-click menus pop from their corner instead of sliding: the whole menu, text and icons too, scales from 85% and bounces just past full size (about 104%) over 340 ms, damping 0.4, and shrinks a little as it fades out.

# Reliable native menus

- Native menus spring as the in-window ones do: the motion starts on the popup's first frame, so none of it passes before the popup is on screen, and the window has room below for the spring's overshoot.
- Menus open and close as fast as you press. Opening one while another is still folding away removes the old popup first and opens the new one on the next frame: the old one's grab made Wayland dismiss the new one. The Settings sort button no longer ignores a press soon after closing its menu.

# Native menus spring, and the sort button toggles

- Native popup menus (right-click, header and Settings' sort menu) open and close with the in-window menus' spring: sliding in as their height opens, folding away as they close, instead of only fading.
- Pressing **Default sort order** while its menu is open closes the menu and leaves Settings open. Aera's window still takes presses during a popup's grab, so the press had tried to open a second menu over the first.

# Settings stays under its sort menu

- Opening **Default sort order** no longer closes Settings. The window hid every dialog while a native popup was open, a rule meant for the right-click and header menus a popup replaces; a popup opened from a dialog now leaves it in place, and dismissing the popup keeps it.

# Folders drag as they look

- A folder dragged out of the window looks as it does in the grid: papers when it has contents, a standard folder's band and icon, and the tray of miniatures with the contents' pictures set in with rounded corners. An empty plain folder no longer shows a folder symbol on its front.

# Quicker theme switches

- Switching between light and dark remakes only icon glows, which are drawn on the tile colour; photos, video posters and folder previews stay, so large folders don't reload every thumbnail.

# Whole-point frames at every zoom

- A file's frame is a whole number of points at every grid and list size (at 75% the grid frame is 108 x 88, not 108 x 87.75). The fractional heights at 75%, 125% and 150% put names and everything below them half a pixel off.

# Header menus as native popups

- The header's sort and overflow (…) menus are native popups anchored to their buttons, opening on the press like the Settings sort menu: free to pass the window's edge, flipped above only when the screen has no room. The two buttons no longer start a window drag. The in-window menus remain as the fallback.

# Sort menu as a native popup

- Settings' **Default sort order** menu is a native popup that opens on the press: always below its button, free to extend past the window, and flipped above only when the screen has no room. The in-window menu remains where popups are unavailable.
- GPUI (vendored) gains `WindowOptions::popup_anchor`, the rectangle a Wayland popup opens from, right-aligned below it with the compositor's flip.

# Manila's lit edge is back

- Manila folders draw their lit line along the flap's top again (#cfb181). The green line it was removed for was the monitor's colour fringing on light top edges, not the folder.

# Folder shapes on whole points

- A folder's corners, papers, lit edge and band fall on whole points at every zoom, and a press scales them from there. At 125% the right of the back's top edge fell at 17.5 points, and at 75% the flap's top at 20.25, each drawing a faint dark line across the folder's top.

# Folders on whole pixels

- A file or folder's frame is drawn on whole device pixels, wherever the grid's shared column widths or scrolling put its tile. Halfway across a pixel, a folder's straight top edge drew as a faint dark, olive-looking line. The frame keeps a fixed slot of its resting size that a press shrinks it within, so the snap never changes during a press and nothing jumps.

# No lit edge on manila

- Manila folders no longer draw a lit line along the flap's top: pale over the darker flap, it read as a green outline. Blue keeps its edge.

# One manila hue, icons that stay put

- Icons on tiles are always placed exactly. Snapped to whole pixels at rest but exact while pressed, they jumped about a pixel a few frames after each press settled, and again as the next began.
- Manila is one warm hue throughout (about 35°): the flap (#c3a374 to #b6915d), its lit edge (#cfb181) and the papers now match the warmer back, tray and band. At the old, yellower hue the flap's pale top read as khaki green.

# Clean moving icons, brown manila

- Icons and glyphs no longer pick up stray marks from their neighbours. GPUI's monochrome sprite shader sampled past its own atlas tile at fractional positions, which showed as faint dashes above icons on a pressed tile; it now clamps to the tile, as the image shader already did. Icons on a pressed tile move exactly with it.
- Manila's darker parts (the back and its tab, the tray and the band) lean slightly toward orange: at the flap's own hue they read as olive green along the folder's top.

# Steady folder icons, softer folder edge

- Icons on a pressed tile move exactly with it: a standard folder's icon (on an empty folder or on its band), the symbols in a folder's tray, and a file's type symbol. They were snapped to whole device pixels on every frame, so during a press they stepped a pixel at a time against the smoothly scaling tile. At rest they still sit on whole pixels, for crisp strokes.
- Manila's lit edge along the flap's top is warmer and closer to the flap (#cfb481 instead of #d2bb8c); paler and greyer, it read as a green line at large zooms.

# Steady folder trays

- A folder's miniatures no longer jump when it is pressed. The tray was moved onto whole device pixels at rest and let go during a press, so it shifted about a pixel each way; at zooms other than 100% its rounded cells also changed size at the press's start. The tray is now laid out in whole points at the resting size and scales with the folder as one piece, without the device-pixel snapping.

# Steady folder presses

- A pressed folder's tray scales smoothly with the folder again. Its sizes and position were rounded to whole points on every frame, so during a press the tray stepped a point at a time against the folder and wobbled; they are now rounded only at rest.

# Quieter folder trays

- Files without a picture in a folder's tray take the folder's colours, as subfolders do, instead of their type colour; pictures, video stills and program icons keep theirs. File tiles in the grid keep their type colours.

# Tinted papers

- The papers in a folder with contents are the folder's own colour lightened (cream on manila, pale blue on blue) instead of near-white, so they no longer glare.

# Soft manila

- Manila is toned down to about blue's brightness (front #c4a874 to #b2945f), so it rests as easily on the dark window.

# Sharp folder trays

- Folder trays and their miniatures sit on whole device pixels at rest. Grid columns and scrolling had put them on fractional ones, which softened and roughened their edges.
- The tray is a flat shade, without the shaded top edge, and miniatures lose their outlines: both rendered roughly at small sizes.

# Readable pills in the light theme

- Extension pills keep light text in both themes. The pill is a dark tint over pictures and tiles alike, and in the light theme its text had taken the theme's near-black text colour.

# Folder preview trays

- A folder's miniatures sit in a tray pressed into its flap, sized to the contents: no empty placeholder cells. One or two show larger; three to six in rows of three.
- Each miniature has a faint outline, and subfolders inside take the folder's colours instead of the app grey.
- Carbon folders are gone; Manila and Blue remain.

# Light theme

- Aera follows the desktop's colour scheme from the XDG settings portal: light unless the desktop prefers dark, read before the first frame and followed live.
- The light theme is neutral: near-white surfaces, #1f1f1f text, grey selection and hover, white settings groups, a 12% black window outline, a dark switch track when on, and lighter dialog edge shadows.
- Icon glows are a pale wash of the icon's colours on light tiles; they are made again when the theme changes.

# Manila and blue folders

- Manila is a step darker, so it doesn't glare on the dark window.
- The window's outline is a faint 7% white edge instead of a #303030 line.
- Folders are drawn like paper folders: a back with a sloped tab, a front flap lighter at the top with a lit edge, and papers tucked behind it when the folder has contents. Manila by default; **Settings → Display → Folder colour** switches to blue. Standard folders' icons and bands take the folder's colours, and so do folder drag images.
- The Single click / Double click pill is now a reusable two-way choice, also used for the folder colour.
- Settings file version 12 adds `folder_colour`.

# Standard folder icons

- Desktop, Documents, Downloads, Pictures, Music, Videos, Public, Templates and Projects show their sidebar icon on the folder: muted and centred when empty; with contents, on a band along the folder's bottom, the miniatures fitted above it at full strength.

# Enter taps too

- Opening a file with Enter, in a folder or in search results, plays the same tap a quick click does; folders open at once.

# Sharp thumbnails at high zoom

- When tiles show beyond 2 device pixels per point (above 100% on a 2x display), pictures get sharp renditions: decoded up to 1024 px and tiled at twice the size, swapped in place while the standard one stays on screen. The source is kept at 512 px afterwards; the preview budget grows to 96 MiB.

# Zoom anchoring, settings scrollbar, corner and caption fixes

- Thumbnail frames no longer paint a background of their own (#1c1c1c) under the picture. Exposed by a picture's whole-pixel edge, it showed as a dark grey line along the top and right at some zooms.
- Changing the grid or list size keeps the focused item (or the first in view) where it was on screen.
- File names stay within their tiles at small grid sizes: the caption width follows the zoom instead of staying 144 px.
- Settings has an overlay scrollbar like the file view's, in the dialog's side gutter; it fades, drags and pages. It is a reusable part of every smooth scroll area.
- The file area rounds the window's bottom-right corner, so its square background no longer shows past the window's rounded edge.

# Clean presses and thumbnail edges

- Rounded rectangles and pictures no longer look clipped on their right and bottom edges at in-between pixel positions (shrinking, zooming, small grid sizes). GPUI drew only the pixels inside a shape's exact bounds, so the half-covered pixels just past those edges were never shaded; its quad and image shaders now cover one device pixel more on every side and let the edge's distance field fade it.
- A pressed item springs back critically damped, without overshoot: the release no longer wobbles a picture by a pixel up and down.
- Thumbnails no longer show a thin coloured line at their rounded edges: the type colour under a picture is dropped once the picture has faded in.

# Pressed-state delay

- Files open at once on a quick click; the tap plays while the file's app starts, instead of holding the open back by up to 70 ms.
- A quick click on a folder opens it at once, without the tap; holding it long enough to show still presses it.
- Presses decide click from drag the way touch toolkits do, instead of guessing from the pointer's speed beforehand: the press shows after 90 ms, and if the pointer travels past 2 px first it is a drag and the press never shows. A pause followed by a sudden drag now shows nothing. A release inside the delay plays the standard tap.

# Press prediction and settings edge fades

- Presses predict clicks from drags by the pointer's speed: still, the press starts at once; moving fast, it waits 90 ms so a quick drag shows nothing. Every click presses in for at least 70 ms before springing back, so taps look the same however brief, and the item opens as it springs back.
- The Settings edges under the title and above the footer fade in and out like the file view's header edge.
- Reverted: clicking an item no longer highlights it; dragging still does.

# One bounce, visible taps, sort menu placement

- One shared spring (damping 0.7) for switches, the click choice and press releases, matching the menus' curve. The spring-out after holding and dragging is calmer.
- A quick click's tap is now visible: the item opens once the tap has pressed in (about 60 ms), instead of opening at once and hiding it.
- The default sort order menu stays inside the window: below its button when it fits, above when only that fits, scrolling otherwise, on a lighter surface than the dialog.
- Switches are drawn on whole device pixels, so the right end is no longer clipped.

# Firmer motion, standard menus and highlights, richer type

- Switches and the click choice use a firmer spring (damping about 0.7): a slight overshoot, not a wobble. Press releases bounce just past full size, firmly.
- Switches are 48 by 28 with 4 px of track around the thumb, so the "on" end no longer looks clipped.
- The default sort order menu is the overflow menu's kind of menu: same rows, look and opening and closing spring. Pressing its button while it is open closes it.
- Settings rows, the sort menu and the Reset button use the shared highlight, with the same fade and 160 ms timing as the file view and other controls, and corners that follow their group.
- The settings header edge spans the dialog, and a matching edge sits above the footer while more settings are below.
- Type: Inter Medium is the base weight for names, labels and buttons; secondary text stays Regular; titles and section headings are Semibold.

# Settings polish, click highlight and bounce

- Switches spring a little past their end and settle; **Open items with** is a pill that slides between Single click and Double click with the same bounce.
- **Default sort order** opens its menu inside the dialog, under the button (it never opened as a separate popup), with keyboard support.
- Row highlights and focus rings follow the group's rounded corners instead of square ones; the settings scroll under the title with the header shadow the file view has.
- Clicking an item selects it again, in folders and search results, so it keeps its highlight.
- Releasing a press springs past full size and settles, including the tap a quick click plays; quick drags still show no press.

# Settings redesign

- Settings is regrouped into **Display** (Thumbnails, File extensions, Hidden files), **Behavior** (Open items with Single click or Double click), **Sorting** and **Sidebar**, with a one-line description where a setting needs it.
- Groups stand clearly off the dialog (#242424 on #191919), with brighter headings and descriptions, more room per row and a divider between rows. A whole switch row is clickable.
- **Default sort order** is one menu (Automatic, or Name, Date modified, Size or Type in either direction) instead of an expanding list plus a Reverse switch. Choosing it no longer wipes per-folder orders; **Custom folder orders** appears when there are some, with a count and Reset.
- The sidebar section lists every standard folder with its icon, now including Desktop, Public and Templates (off by default).
- Settings opens with the focus on its first control.

# Quick drags

- A quick drag-and-drop no longer makes the item spring in and out: the press shows only after the button has been held for 90 ms, and a drag that starts sooner leaves the item still. A quick click still plays the press, as a short tap. A drag that starts after a longer press eases the item back instead of snapping.

# Icon glow

- Dragging a program, AppImage or SVG shows just its icon, at the size the grid draws it, without the glow behind it.
- Dragging a file whose drag image has odd pixel dimensions (some Windows program icons) no longer crashes on Wayland: GPUI pads drag images to even sizes, as a scale-2 surface requires.

- Programs, AppImages and SVGs draw their icon, a little larger, over an ambient glow made from the icon itself instead of a flat type tint; folder miniatures do the same. The glow favours the icon's vivid colours and stays dim.

# Sidebar properties

- Right-clicking a sidebar place, or a mounted drive, offers **Properties**, which shows its details and counts its size like any folder's.

# Album art and AppImage icons

- Music files show their embedded album art (MP3, FLAC, M4A, Ogg, Opus), and AppImages show their own icon, drawn like a Windows program's icon. Both are read in the sandboxed image worker, which seeks to the picture instead of reading the whole file.
- Folder previews count these as pictures, so an album folder shows its covers.

# Folder previews favour media

- Folder previews show photos and videos first, then other files, then subfolders, newest first within each, instead of the six newest items of any kind.

# Sidebar presses and new items

- Pressing and holding a sidebar place no longer drags the window; the sidebar's "Places" title strip and the header controls still do, as in GNOME.
- A new folder or file is focused and selected once created, and scrolled into view.

# Choosing all search results

- In search, Ctrl+A (once the results have focus) chooses every result. Copy, Cut, Delete and the right-click menu then act on all of them. Delete also works on the current result alone.

# Operation progress

- Jobs run side by side, each with its own card and its own **Cancel**, now a labelled button; cancelling confirms with "Cancelled".
- Replacing an item shows the incoming copy's bar in its place; with Keep both, the arriving item shows under its new name.
- Compressing and extracting show a bar and the archive or folder they make, filling in its folder.

- The progress card names the job ("Copying 3 items to Projects", "Moving 2 items to Trash", "Extracting photos.zip") and shows a bar, items and bytes done and the time left, with Cancel. It shows in any folder.
- Copies measure their size up front and report bytes as they copy; moves within one drive count items.
- Items being copied appear in the destination folder straight away, dimmed, each with its own bar, and become the real item when complete.
- Bars ease smoothly toward each report and never move backwards.

# List zoom and header edge

- List view is roomier at 100%: 56 px rows (was 48), icons 42 px wide (was 36) and names at body size (14 px).
- Zoom (Ctrl+=, Ctrl+-, Ctrl+scroll, Ctrl+0) now works in list view too: rows and icons grow with the same five sizes as the grid.
- In list view the shadow under the header bar falls below the column titles instead of over them.

# Type labels and list scrollbar

- A suffix that is a number or a random token (`.288024`, `.863d94833cdb`) or longer than 12 characters no longer counts as a file type: such files show FILE, and the suffix stays part of the name when extensions are hidden.
- In list view a long type label shortens with an ellipsis inside the Type column instead of running over the date.
- In list view the scrollbar track starts below the column titles, so the thumb reaches the bottom when the list does, and clicks on the track land where they look.

# Folder item counts

- In list view, folders show how many items they hold in the Size column ("12 items"), as GNOME Files does, instead of a dash. Counts run in the background and respect Show hidden files.

# Settings: sidebar folders and double-click

- Settings has a **Sidebar** section with a switch for each standard folder (Documents, Downloads, Pictures, Music, Videos, Projects), to hide it from the sidebar.
- **Double-click to open** (Settings → Files): one click selects an item, a double click opens it. Off by default.
- The settings file is version 10 (`hidden_places`, `double_click`); older files still load.

# Sidebar menus

- Pinned folders and drives lose their × and eject buttons. Right-click a sidebar place for **Open**, **Copy path**, **Open terminal here** and, for pinned folders, **Unpin from sidebar**; right-click a drive for **Open**/**Mount**/**Unlock…** and, once mounted, **Copy path**, **Open terminal here** and **Eject**.
- Clicking an item, in a folder or in search results, no longer highlights it. Dragging an item still selects it, so it keeps its highlight after the drop; the arrow keys, Ctrl+click and Shift+click select as before.
- Selection is softer: #3a3a3a (#404040 when hovered), still clearly stronger than hover (#1b1b1b).

# Focus ring

- Selected items use a lighter, whiter grey (#4d4d4d, #555555 when hovered), so selected folders no longer blend into their highlight.
- The focus ring fades away after three seconds without a key press.
- Selected text in fields (the path bar, search and dialogs) uses a stronger grey, #505050: 2.1:1 against the field instead of 1.2:1, with the text on it still at 7:1.
- The keyboard focus ring lies on its item's edge as one soft, pixel-aligned line, so ring and highlight read as one shape.
- Entering or leaving a folder with the keyboard selects the item the ring lands on. Like GNOME's, it doesn't slide: the new ring fades in and tightens onto its item while the old one fades out, with the selection highlight's timing.
- In folders the arrow keys move the selection, as in search.

# Search result menus

- Right-click search results for Open, Open item location, Open with…, Properties, Copy path, Copy, Cut, Open terminal here and Move to Trash, without leaving the search.

# Quick look, list columns, zoom, pins, folder sizes, shortcuts

- Quick look: Space shows a large preview of pictures, video posters and text files; Left and Right step through the folder. Properties moves to Alt+Enter.
- List view has Name, Size, Modified and Type column titles that sort when clicked.
- Ctrl+scroll and Ctrl+plus/minus resize grid tiles (75–200%), remembered across restarts.
- Pin folders to the sidebar from their menu or by dragging them there; pins are shared with GNOME Files.
- Properties adds up a folder's size in the background.
- Ctrl+? lists every keyboard shortcut.
- Copy path, Copy location and Open terminal here in the right-click menus.

# Drives: mount, unlock and eject

- Click an unmounted drive to mount and open it, or a locked one to enter its passphrase in a masked field.
- Eject drives from the sidebar: Aera unmounts every volume and locks encrypted ones. The drive stays connected, so one click mounts it again, and it's safe to unplug.

# Folder copies, moves between drives, name clashes

- Copy whole folders, with links inside copied as links. Copies are built under a hidden name and appear only once complete.
- Move files and folders to another drive: Aera copies, then removes the originals that are still exactly as copied.
- When names clash, ask once whether to Skip, Keep both (a numbered name) or Replace (the existing item goes to Trash, so Undo restores it).

# iPhone video posters

- Generate posters for iPhone HEVC videos whose sample description ends with QuickTime's 32-bit zero terminator. Aera read the terminator as the start of another box while checking for Dolby Vision and gave up with "truncated file".

# Folder app icon

- Replace the app icon with Aera's own folder tile: the file view's folder with its lighter tab, holding a 2×2 preview grid of a folder, an image, a document and a video in the app's file type colours. It fills its square like other app icons, and a faint rim, highlight and shadow keep its edge on dark docks and backgrounds.

# Smooth scrolling everywhere

- Every scroll area eases mouse-wheel scrolling like the file view: the Places sidebar, menus and drawers, Settings, Properties and the right-click menu. Touchpad scrolling still follows your fingers directly, turning off animations in GNOME turns the easing off, and scrolling a panel no longer moves anything behind it.

# Menu cleanup

- Remove Show hidden files from the main menu, where its label was cut off; it stays in Settings and on Ctrl+H.
- Menus no longer highlight a choice just because it is on: sort choices and Reverse order show only the trailing check, and the highlight marks only where you are, such as the current tab or folder.

# Launch busy cursor and flicker

- End the launcher's startup notification when the window opens (Wayland `xdg_activation` with `XDG_ACTIVATION_TOKEN`; X11 `_NET_STARTUP_ID`), so GNOME no longer shows a busy cursor for seconds after Aera starts or quits. Executables launched from Aera no longer inherit the spent token.
- Send the window's app ID and title together with the window itself, as GTK does. GNOME Shell matches a window to its app when the window is created; the late app ID could leave the window unmatched for a moment, so the dash sometimes added a temporary icon and jumped as Aera opened.
- Stop re-presenting the unchanged window at the full refresh rate for a second after launch and after every input. On variable refresh rate OLED monitors, that pinned the panel at its peak rate and then dropped it abruptly, which showed as a brightness flicker; Aera now goes idle as soon as its animations end.

# App icon

- Add Aera's app icon (a photo, a film frame and a text card fanned like a hand of cards), a desktop entry, and `scripts/install-desktop.sh` to install them for the current user.
- Title the window "Aera"; GPUI's Wayland backend ignored the requested title, so the shell showed the lowercase app ID.

# One design scale; Settings redesign

- Define one type, corner, spacing and height scale with shared components (panel, dialog title, grouped rows, footnote, primary/neutral/destructive buttons) and move every surface onto it. Fields share one 36 px height; dialog and menu corners share 12 px.
- Redesign Settings as Files and Sorting groups: switches for extensions, thumbnails and hidden files, a Default order row that opens its choices, Reverse order, and a Folder sort orders Reset row.
- Dialog actions are filled buttons by role. Menus mark the current choice with a trailing check instead of a "✓" in the label, and Show hidden files keeps one label.
- Fix the Show thumbnails switch closing Settings.

# Thumbnail setting

- Settings → Show thumbnails turns image and video previews off or on. Off, no file is decoded and tiles show their type; settings files move to version 8 (version 7 files keep thumbnails on).

# AV1 posters, padded WebM codec IDs, faster thumbnails

- Decode AV1 posters (MP4/MOV/MKV/WebM; 8/10-bit; 4:2:0, 4:2:2, 4:4:4; full range) with rav1d, the Rust port of dav1d, built without assembly and single-threaded inside the sandboxed worker.
- Accept NUL-padded Matroska codec IDs such as GNOME screencasts' `V_VP8\0`.
- Generate thumbnails on two to four threads, convert video frames at about twice the poster size, and read fragmented MP4 keyframe positions from `mfra` indexes: a folder of 33 videos now loads its thumbnails in 0.7 s instead of 3.1 s.

# Representative video posters

- Video posters prefer embedded MP4 cover art, then a QuickTime poster time, then keyframes 1/3, 10% and 2/3 of the way in, skipping frames that are mostly one flat brightness; the first keyframe remains the fallback. Matroska/WebM seek through Cues; fragmented MP4s by fragment byte offset.
- Each attempt gets its own bounded read allowance, and the poster reader reads stdin's descriptor directly so seeks are never served stale buffered bytes.
- The vendored mp4 crate accepts PNG and BMP cover art and keeps other unknown metadata types as bytes instead of rejecting the whole file.
- Video thumbnails regenerate once (cache key `poster-v2`); image thumbnails are unaffected.

# Video posters for QuickTime audio and long fragmented MP4s

- Parse QuickTime sound descriptions (v1/v2) in the vendored mp4 crate. `.mov` files whose AAC track used them failed to parse entirely, so no poster was made.
- Stop parsing the MP4 header at the end of `moov`. Long fragmented MP4s spent the container inspection budget walking every fragment before reaching the first frame.
- Add fixtures for both layouts, generated by `scripts/make-container-fixtures.py`.

# Remove SWF previews

- Remove SWF thumbnail generation: the Ruffle GPU worker crate, the vendored Ruffle sources, the Bubblewrap launcher, SWF fixtures and their scripts. SWF files keep their red type accent and extension pill and use the generic file glyph. The build no longer needs a JDK, and the dependency graph drops from 929 to 718 packages.
- Drop the settings migration for the retired archive-browsing preference; v4–v6 settings files (the only ones with that line) now reset to defaults.
- Make timing-sensitive UI tests deterministic with a freezable motion clock and fixtures with explicit modification times.

# Repository cleanup

- Import the tree into git. Remove prebuilt binaries, dated build/test logs, raw benchmark trials, dependency dumps and the /tmp-bound recovery build scripts; all remain in the baseline commit.
- Upgrade to Rust 1.100.0 and resolve ppmd-turbo and reedsolomon-rs from crates.io instead of MSRV-patched copies. Record the GPUI, mp4 and xattr changes as patches in vendor/patches/.
- Fix UI tests that panicked in debug builds because two buttons set a second hover style.
- Find Bubblewrap on PATH, share one /proc/self/fd helper, and check arm64 in CI.
- Move UI tests to src/ui_tests/. Rewrite the README for building from source and move the feature guide to docs/usage.md.

# Remove archive browsing

- Remove the internal archive-contents panel, context-menu Open action for archives, and Browse archives on click preference. Clicking supported archives extracts; Extract here and Open with remain available.
- Settings v7 migrates older preferences while discarding the retired option and preserving sorting, hidden files, extensions and window size.

# Continuous folder silhouette

- Replace stacked/clipped tab and body rectangles with one opaque vector silhouette. The tab colour is an internal fill boundary, eliminating independent antialiased edges and seams. Native drag icons use the same outline.

# Clean folder tab seam

- Clip the folder tab at the front-body seam so the lighter tab cannot bleed down the left edge. Apply the same silhouette to native drag icons; preserve preview layout.

# Stable growing-path shadow

- Remove the transient trailing shadow during automatic end-reveal, which flashed over the new directory name on every longer path. Animate the persistent leading edge over 180 ms, retaining full coverage when settled and the highlight colour match.

# Reversible location transitions

- Replace the entry-only fade with a continuous 180 ms two-way transition; rapid toggles reverse from the current visual state.
- Match the editor font, baseline, padding and height to the path title. Preserve the display path and retain a passive editor snapshot during exit, without blocking clicks or keyboard input.
- Respect reduced motion and release the departing editor once settled.

# Stable location edit transitions

- Keep the display path mounted while editing so its glide and edge fades do not restart when editing ends.
- Crossfade into the editor over the shared 160 ms highlight timing, with immediate input focus and reduced-motion support.

# Rapid folder navigation and consistent path fades

- Remove the cross-folder 600 ms multi-click guard. Rapid clicks into different nested folders activate immediately, while repeated clicks on the same file remain deduplicated.
- Fully cover the clipped text edge even when only a few pixels overflow, then feather across 32 logical pixels. Use the same width on either side and retain the animated highlight colour match.

# Tab-scroll crash and location editing

- Fix an animation-frame request from the scroll event handler that panicked outside rendering. Keep interpolation and schedule subsequent frames from render.
- Scroll text inputs to reveal the caret and active selection endpoint, with matching mouse and IME coordinates and clipped selection painting.
- Match header path overflow fades to the animated highlight background.

# Interpolated tab scrolling

- Interpolate every tab-scroll input toward an absolute bounded target, including precise input. Remove immediate wheel jumps and event-timed easing resets.
- Preserve accumulated wheel distance, respond immediately to reversals, and settle correctly after resizing or reaching an edge. Reduced motion remains immediate.

# Gliding paths, tab edges and inline location editing

- Shape the full header path and glide toward the current directory when it overflows. Feather hidden content at the edges instead of clipping the newest directory away.
- Ease discrete tab-wheel scrolling through the shared bounded scroll model; preserve native precise trackpad momentum and respect reduced motion. Add directional overflow feathers to tabs.
- Edit locations directly in the header with Ctrl+L or a path click. Enter navigates; Escape or an outside click cancels. Keep the directory visible without a Location dialog or scrim.

# Rounded Settings and complete dialog fades

- Rebuild Settings as padded rounded preference cards for Files & archives and Default sorting. Disclose sort choices from a compact current-value row, collapse after choosing and keep Reset sorting available.
- Remove opaque square preference-row backgrounds; retain rounded shared highlights and spring switches. Use a check-mark Done action.
- Keep the full live dialog hierarchy during exit, including Properties detail rows, archive contents, compression choices, text fields, errors and footer actions. Fade the dialog and scrim without rebuilding a reduced copy; disable closing controls without blocking background input.

# Scrollable tabs and hover close buttons

- Keep all tabs in the strip at every window width. Shrink slots from 208 to 120 logical pixels, then scroll horizontally; map vertical wheel input to the tab strip and reveal new/selected tabs.
- Fade in a reserved close control on hover using the shared highlight timing. Keep it visible for keyboard/touch use; close only its own tab.
- Render live and departing tabs through the same keyed element hierarchy, retaining the departing tab's selected appearance and hover-close state during its fade/shrink.

# Stable header dragging and bounded tabs

- Preserve header element identities during compositor moves and hold shared highlights steady through the pointer grab. Resume normal hover when pointer movement returns.
- Keep tab widths within the pane and expose excess tabs through the tab switcher while retaining the active tab. Narrow layouts keep the compact switcher.
- Give tab slots stable identities; animate their complete width including spacing. Retain concurrent closing tabs and collapse the strip when one tab remains. Tab switching remains immediate.

# Remember window size

- Restore the last normal window size across sessions. Track resize events in memory and save atomically on normal close, title-bar close or closing the final tab. Maximized/fullscreen bounds do not replace the normal size.
- Migrate older preferences without changing existing values; reject invalid stored dimensions.

# Consistent Settings rows and extension-aware captions

- Rebuild Settings as full-width grouped rows with consistent spacing, inset separators and trailing controls. Show Automatic by location alongside the named default orders.
- Keep enabled switches on neutral row backgrounds; use the shared hover treatment and spring switch animation.
- Shape filenames as one line with an extension-aware ellipsis, preventing clipped stems when extensions are visible. Preserve compound suffixes and Unicode names.

# Grouped Settings and spring switches

- Group file preferences into rounded sections with inset separators, clearer spacing and Aera's compact default-sort chooser.
- Use one 44 × 26 switch design with a damped spring, continuous rapid reversals and shared neutral colours. Respect reduced motion and stop requesting frames after settling.
- Keep the grouped layout and switch state consistent during dialog closing.
- Remember Show hidden files across sessions and use the saved value for the initial scan and new tabs. Migrate previous settings versions without changing their existing preferences.

# Tabbed folders and consistent navigation focus

- Give folder previews a visible top-left tab and folder body while retaining six preview cells. Empty folders show a clean silhouette.
- Share the geometry across grid/list views, internal drag previews and directory snapshots; match the native drag fallback silhouette.
- Handle mouse back/forward buttons at the window capture phase during search, including over the focused search field. Successful history/up navigation closes and cancels the old search.
- Clear automatic next-to-delete selection when keyboard focus takes over; retain explicit selections and multi-selection.

# Faster repeated search edits and cancellation

- Lazily cache display-normalized Unicode and escaped filenames for the current directory, retaining the allocation-free ASCII matcher and existing incremental narrowing.
- Bound cached text to 8 MiB and 200,000 index slots; clear it when the listing is replaced, reordered or unloaded.
- Reuse recursive search directory buffers across sibling folders and subsequent queries instead of allocating for every folder.
- Close obsolete result channels on cancellation so backpressure cannot delay a newer query, even if an old receiver remains alive.
- Keep matching semantics, hidden-file rules, symlink/mount boundaries, result limits and the recursive-search debounce unchanged.

# Less repeated startup and rendering work

- Start with the requested directory sort, avoiding a second scan and sort at launch for Downloads, ordinary subdirectories and custom sort orders.
- Share immutable archive folder rows across frames and keyboard actions, retaining only the current folder's cache.
- Borrow ordinary filenames during multipart detection instead of allocating lowercase and copied strings for each type label.
- Reverse alphabetical order in place within existing folder/hidden groups, without temporary sorting vectors.
- Preserve rendering resolution, thumbnail processing, animations, sorting rules and containment limits.

# Broader archives, in-app browsing and clearer deletion

- Browse archive folders and file listings inside Aera without extraction; retain Open with… in the archive context menu and contents panel.
- Preserve visible extensions when long filenames are truncated, including compound archive suffixes. Dismiss context menus on outside presses.
- Add Rust 7z/RAR decoding, XZ/Bzip2/LZMA/LZ4 TAR and standalone streams, and additional ZIP methods.
- Discover numbered and traditional multipart archive sets from any part; extract once into one folder, with gap/checksum checks and no temporary joined archive.
- Accept common PAX TAR metadata, hard links, safe relative symbolic-link chains and executable bits, addressing compatibility failures in tar.gz files.
- Select the next remaining item after Delete without enabling the keyboard focus outline. Clear stale scroll geometry and momentum when the directory or Trash becomes empty.
- Shorten the Empty Trash confirmation by removing the top-level-items sentence; retain the deletion warning and existing snapshot-safe behavior.

# Pane interaction, archive extraction and earlier Trash feedback

- Extend selection, blank-space menus, scrolling and drop handling through the content padding to the pane boundary.
- Render SVG thumbnails uncropped with consistent inset space in tiles and folder previews.
- Extract ZIP, TAR, TAR.GZ/TGZ and TAR.ZST/TZST in Rust into a new sibling folder by default. Add Extract here and an Open archives on click setting; keep explicit Open available.
- Notify the UI per successful Trash rename, before final directory synchronization, so removal feedback no longer waits for the entire operation.

# Immediate confirmed Trash feedback

- Begin the removal animation as soon as the Trash operation confirms a moved item, without waiting for directory enumeration or metadata sorting.
- Keep the background scan for reconciliation. Animate only committed moves, including completed portions of failed batches; preserve failed, replaced and other-directory entries.

# Native menus, automatic sorting and operation undo

- Add New file… with a selected basename and .txt default. Keep context-menu targets highlighted after pointer movement.
- Use native Wayland xdg_popup menus with pointer anchoring, compositor screen-edge adjustments, outside-click dismissal and keyboard navigation.
- Add automatic location-based sorting, a global Settings override and Reset sorting. Remove Use default sort order from the dropdown.
- Add session Ctrl+Z history for rename, move, Trash/restore and creation/copy operations, including completed portions of failed batches. Never overwrite newer occupants.
- Shorten removal fade to 70 ms and preserve unchanged thumbnail caches during operation reconciliation.

# Trash browsing and consistent motion

- Open an existing volume Trash without creating it; fall back to home Trash when browsing a read-only volume. Remove the volume label.
- Always show Trash by deletion date, newest first, using bounded receipt reads rather than file modification dates.
- Remove the decorative separator in the archive format label. Use the shared 160 ms highlight fade for common controls and menu selection.
- Fade removed files before closing their gaps; slide nearby surviving grid/list items into place and fade additions. Keep tab and folder switching immediate.

# Redesigned Settings and Rust archive creation

- Replace the long settings checklist with a compact preferences panel, descriptive file-display switches, a two-column default-sort picker, and a separate reverse-order switch. Keep per-folder sorting and keyboard navigation intact.
- Add Compress… to file/selection context menus. Name the archive and choose ZIP or tar.zst Fast; both support multiple files, recursive folders, empty directories and stored symbolic links.
- Use pure-Rust ZIP/Deflate and Zstandard encoders with bounded streaming buffers. Compression runs in the background with cancellation, leaves sources untouched, rejects changed inputs and never replaces existing output.

# Scrollbar edge spacing and drag-cancel continuity

- Keep the original file thumbnail visible throughout drag cancellation. Fade only the returning drag preview so the source no longer briefly disappears.
- Anchor the scrollbar to the full pane instead of the inset file content. Keep its thumb 4 px from the pane edge and retain the 24 px grab area and existing animations.

# Overlay scrollbar and gamepad optical alignment

- Add a rounded 4 px overlay scrollbar with a 24 px grab area and 12 px end insets. Fade over 180 ms and hide after 550 ms idle; strengthen on hover or drag without resizing content.
- Support thumb dragging beyond the track, page clicks, wheel scrolling and existing keyboard navigation in grid, list and search. Cancel dragging on Escape or geometry/context changes. Hide the control when content fits.
- Shift gamepad artwork left by half an SVG unit for optical balance while preserving its silhouette and vertical correction.

# Centered gamepad previews and thumbnail fades

- Correct the gamepad SVG’s slightly low artwork center without changing its outline or scale.
- Crossfade newly decoded thumbnails from their fallback glyph using the same 160 ms cubic easing as file highlights, including folder miniatures and video markers. Keep pills and layout stationary.
- Preserve reveal timestamps through cache reuse so scrolling does not restart fades; honor the system animation setting.

# Preview icons, executable artwork and menu cleanup

- Align shared SVG bounds to device pixels for every preview category, including Flatpak. Restore the familiar 16 px gamepad outline and keep explicit circular face buttons to avoid the old miniature stroke artifact.
- Read embedded PNG/DIB icons from PE32/PE64 EXEs in the contained image worker, without executing the file. Show icons centered with their aspect ratio preserved in grid, list, search and folder previews.
- Keep the main overflow menu for view/settings actions; file operations remain in context menus and shortcuts.
- Add Ctrl+R alongside F5 for directory refresh.

# Folder glyphs, pill edges and self-drop return

- Simplified the gamepad SVG and enlarged the shared miniature fallback glyph size for clearer folder previews.
- Removed pill rims and aligned capsule bounds to physical pixels for balanced rounded edges at fractional scaling. Retained 10% transparency.
- Rejected completed self-drops now animate back once; native Escape/outside cancellation remains compositor-owned to avoid duplicate returns.

# Search, shadows, drag cancellation and higher-density previews

- Raised contained image/video/SVG/SWF previews to a 512 px maximum edge, with 2x tile rasters and 96 px folder miniatures. Added actual-byte preview budgeting; private cached previews upgrade once. Audited GPUI text/SVG fractional-scale handling.
- Native drag cancellation no longer launches a second Aera return over the compositor animation. Internal returns use the shared file preview instead of switching to a generic file glyph, and target the current source bounds.
- Removed the inline search Close action and its closing-animation placeholder; the field now uses the available row width.
- The header magnifier uses the shared selected state while search is open; click again to close. Ctrl+F refocus/toggle and Escape remain available.
- All floating menus, dialogs, feedback surfaces and CSD use the same subtle elevation shadow (18% opacity, 2 px offset, 8 px blur). Scroll-edge shading remains a separate shared role, visible only after scrolling.

# Pill edges, pointer targeting and shared spacing

- Paint each capsule fill and rim together, avoiding separately clipped border segments. Reserve physical-pixel antialiasing clearance at every scale.
- Pointer clicks and cancelled drags retain the active file for Delete, without enabling the keyboard ring.
- Menu separators have their own shared spacing, included in popup sizing, closing animation and keyboard scrolling.
- Settings uses aligned boxed groups, trailing checkbox/radio indicators and a concise explanation of default sorting.
- Use 10% transparency with a darker accent tint to retain text contrast over bright thumbnails. No blur, image allocation or filtering.

# Clipboard, Trash, cancellation and capsule repair

- Added text and encoded-image paste, HTML-only fallback and safe unique destination names. Browser image offers precede accompanying text; plain URLs never trigger network downloads. Empty/unsupported clipboard offers hide Paste.
- Main-pane padding now receives blank-space context menus. Search's magnifier closes the open search; Ctrl+F retains its editor/refocus behavior.
- Added a shared confirmation dialog for Empty Trash on the current volume, descriptor-relative bounded deletion, cancellation and partial-outcome reporting.
- Removed duplicate native drag visuals and the fading return trail; return targets use actual thumbnail geometry and preserve center alignment.
- Rebuilt file-type pills as single rounded 22 px capsules. Removed the broken layered frost; no live blur or per-frame filtering is claimed.

# File-type colour requests and frosted pills

- Applied the supplied CSV accents and common aliases. Ambiguous brand/platform overrides remain neutral until identified from content; Markdown is not assumed to be a ROM, for example.
- Refined the shared capsule geometry, border and translucent tint. Thumbnail pills use a small precomputed blur sample, with no live backdrop pass during scrolling.
- Added distinct sharp SVG category icons, including Flatpak; grid/list/search/folder previews and fallback drags use the shared mapping.
- Retain a useful SWF scene when later sampling ticks exhaust the loop budget; keep all outer containment/resource limits. Report bounded, sanitized worker failure detail in Properties.
- The reattached SWF matches the previously tested input. Physical GPU/host-specific failures are not reproduced on this software-Vulkan host; the production diagnostic command is documented.

# Archive tiles, private cache and directory sorting

- Compound archive pills show TAR.GZ, TAR.XZ and related full suffixes. Known archive types share a sharp archive SVG and tinted placeholder. Hiding extensions removes the complete compound suffix.
- Isolated Aera thumbnails in `$XDG_CACHE_HOME/aera/thumbnails/v2/large`; Nautilus cache files are not read, overwritten or removed. Existing thumbnails regenerate once in the new location.
- Simplified sort labels; removed middle-dot separators. Added Reverse order and Use default sort order. Each folder remembers its own choice; Settings supplies defaults for folders without overrides.
- Raised bounded SVG input allowance to 8 MiB and SWF compressed input to 32 MiB. Fixed SWF viewport scale, one-frame-root sampling and overly short initialization deadline. Four supplied SWFs and the supplied SVG produced actual rendered previews in controlled tests.
- SWF memory/CPU/parent deadlines, blocked external resources and fail-closed containment remain in place. Physical GPU/production namespace verification is still outstanding on this host.

# Actual SWF timeline thumbnails

- Added a separate Rust/Ruffle Vulkan worker for real FWS/CWS scene thumbnails, including timeline placement and frame changes.
- Require Bubblewrap isolation, a restricted GPU render node, denied external resources and bounded input, execution and allocations. No unsandboxed fallback.
- Reuse persistent thumbnail caching; reject old embedded-artwork SWF previews without deleting shared cache entries.
- Include `bin/aera-swf-worker` beside the application. GPU rendering requires working Vulkan and namespace containment; unsupported/late-loading SWFs retain their tinted type tile.
- Cleared existing application Clippy findings with equivalent conditionals, initializers and test placement.
- Narrowed GPUI's image features to remove unused default codecs. Added reproducible synthetic timeline fixtures and sandbox checks.

Physical AMD/Mesa operation and broad user-file compatibility remain unverified.

# iPhone-format MOV groundwork, SVG and browsing polish

- Enabled HEVC Main 10 posters and BT.2020 HLG/PQ-to-SDR conversion in the existing contained Rust worker. Verified synthetic 10-bit colour ramps and quarter-turn rotation; actual iPhone/Dolby Vision recordings remain unverified. Dynamic Dolby Vision metadata and ProRes are unsupported.
- Added a centered translucent play marker with a sharp SVG triangle to decoded video thumbnails; the extension pill remains. The marker adds no separate click target.
- Added contained static SVG vector/text previews. External and embedded image resources are denied; malformed and oversized input fails closed.
- Typing in the file view now searches the current folder only. Ctrl+F expands to recursive search. Search tiles share drag sources and copy-only drop targets with directory tiles.
- Added alphabetical/date/size/type sorting in a dedicated header menu. Grid/list choice moved into the overflow menu. Removed the default Desktop place.
- Added tab-strip padding and gaps, width-only open/close transitions, and bounded model snapshots for immediate, nonanimated switching. Fixed list folder-miniature icon sizing.
- Active drags keep the normal arrow inside Aera, including over text/controls. Other applications and the compositor retain cursor authority.
- GPU-backed SWF rendering is authorized and the Ruffle candidate is pinned/documented. A bounded GPU worker is not shipped; SWF remains explicitly unsupported rather than showing unrelated embedded artwork.

Native GNOME drag/drop, physical GPU rendering and actual iPhone recordings still need validation.

# Video posters, thumbnail edges and drag/search refinement

Validation: 86 application tests, 4 contained-worker tests and Naga WGSL validation passed. Native GNOME/browser/chat/Flatpak and physical GPU validation remain outstanding.

- Both supplied DASH MP4s now decode inside the sandbox: patched empty metadata handler parsing and bounded fragmented sample offsets. Added synthetic fragmented AVC and 1080p/240-fps HEVC Main regression fixtures. The unavailable MOV remains unverified.
- Clamp thumbnail atlas sampling to each image's texel bounds, preventing adjacent textures from leaking into fractional-scale edges.
- Outgoing native drags now offer the XDG FileTransfer portal format in addition to URI lists. Drag previews receive rounded masks; Aera requests the normal arrow cursor. Actual browser/chat/Flatpak testing remains outstanding.
- Cancelled drags and invalid file-target drops use a shared 180 ms return/fade, with stale completion protection. Outside Aera, animation uses the last known local position; Wayland does not expose global pointer motion.
- Search slides down/up instead of fading. Path-title fill remains stable while moving the window.

# Center-cropped thumbnails

- All generated thumbnail tiles and folder miniatures now zoom to fill their rounded frame with a centered crop. Removed extended gradient backgrounds entirely.
- Crop before resizing to bound intermediate memory even for extreme aspect ratios. Inspector images remain uncropped and transparent source pixels retain alpha.

# Consistent drag hover and silent invalid drops

- Removed drag-only pane brightening, source selection override, and target glow. File/folder drag hover now shares the normal animated highlight.
- Drops onto regular files or symlinks cancel without an operation or error; they cannot bubble into the background copy handler. Native drops onto their own source folder also cancel.
- Added interaction regression for file-drop cancellation, shared hover state, unchanged source/destination data and no accidental launch. Native GNOME/compositor verification remains outstanding.

# Smoother thumbnail extension gradients

- Keep the subdued extension in floating-point colour through interpolation and quantize only at the end. Static, sub-level dithering breaks up dark contour bands without coloured noise or changing between frames.
- Centered image pixels and solid-colour fast paths remain intact; no cache purge or source re-decoding is required. The extension is prepared once off the UI thread.
- Added checks for deterministic gradients, fine quantization variation and unchanged opaque foreground pixels. The supplied crop suggests banding; confirmation against the original affected file on GNOME remains outstanding.

# Smoother file press spring

- Kept the 2.5% preview compression and immediate activation. Press and release now use critically damped springs, carrying position and velocity through release without an outward rebound.
- Removed the fixed 200 ms stop; the spring retires only after reaching a subpixel rest threshold. Popup and search motion are unchanged.
- Added regression coverage across fast taps and long holds for continuity, bounded geometry, no rebound, and settling. Subjective animation quality still needs verification on GNOME.

# Scoped shortcuts, native Wayland transfers and stable press rendering

Validation: 81 application tests and 4 real media-worker tests passed. Native GNOME interoperability and subjective motion verification remain outstanding.

- Centralized browsing shortcut scopes. Ctrl+F and Ctrl+L switch between search and location; Ctrl+F still toggles/refocuses. Browser window commands work in inline search while true dialogs retain their own scope. Search-result Enter remains explicit activation.
- Added system file clipboard exchange with URI lists and GNOME copy/cut intent. Multi-item Ctrl+C/X/V shares the operation engine. Cut previews dim without dimming filenames; successful moves clear the owned clipboard only if it still matches. Text fields retain text clipboard shortcuts.
- Search now fades both open and closed for 180 ms. Closing leaves only an inert visual; field geometry and immediate focus remain stable. Reduced motion settles the row immediately.
- Fixed the rounding issue underlying the submitted fallback-file wobble: the pinned renderer had rounded layout and sprite origins/sizes separately. The vendored patch retains fractional geometry; the original spring and actual image scaling remain.
- Added native outgoing Wayland copy drags, valid pointer-grab serials, URI-list payloads, compositor thumbnail/SVG icons, cancellation/completion cleanup and bounded nonblocking source writes. Incoming offers accept the correct Enter serial, reject oversized/remote data, ignore stale reads and retain drops that arrive before their URI data.
- Vendored GPUI 0.2.2 with a documented platform patch; production remains Wayland-only. Real GNOME/Nautilus/Flatpak interoperability and subjective motion quality are not verified in this headless environment. Portal transfers, native drag moves, cross-filesystem cut and recursive directory copying remain gaps.

# Explicit executable launch and desktop drop receiving

- Ordinary Open runs execute-permitted ELF binaries and shebang scripts through a validated, pinned descriptor. Filenames never become shell command text; Open With still uses the system portal. No permission bits are added automatically. Child processes are reaped independently of GPUI.
- Incoming local-file drops can copy onto the directory background or a folder tile through the existing no-replace operation engine. Sources stay intact; collisions, unsupported objects and partial outcomes are reported. Admission is bounded to 1024 paths. Folder/symlink recursive copies remain unsupported.
- Replaced the uneven drag tile with one fixed cursor-relative card: cached thumbnail, ellipsized filename, Copy/Move text, and a separate multi-item count badge. No pickup squash or title scaling.
- OS-wide drag-and-drop is NOT complete: GPUI 0.2.2 has incoming Wayland URI-list delivery but no outgoing drag-source implementation. Receiving is copy-only; native GNOME/Nautilus and Flatpak portal interoperability remain unverified. The backend acknowledges receipt before the asynchronous copy finishes, so application operation feedback is authoritative.

# Restore the spring press effect

- Restored the previous 2.5% spring compression and release for folders and files. Removed the mask-only effect.
- Image thumbnails scale with the spring around a fixed centre. Their opposite edges use symmetric device-pixel insets so GPUI cannot round origin and size into sideways jumps independently.
- Folder miniatures use the previous scaled layout again. Search spacing, activation fixes and Ctrl+F behaviour remain unchanged.
- Native GNOME visual verification remains outstanding.

# Search interaction and calmer press feedback

- Ctrl+F opens search, closes it when its editor already owns focus, or returns focus to the existing editor without resetting the query/results. Other modal scopes retain their shortcuts.
- Files activate with an empty search bar open as well as in typed search results; the ordinary tile no longer mistakes inline search for a blocking modal.
- Grid footprints grow from 160 to 176 px around unchanged 144 × 117 previews, adding breathing room around captions and highlights in directory and search views.
- Search controls gain 12 px vertical padding and a shared 200 ms opacity-only opening transition. Focus is immediate; reduced motion skips the fade.
- Press spring compression drops from 2.5% to 1.5%. Only the rounded mask contracts; thumbnail pixels, symbols and badges keep their fixed geometry, eliminating per-frame image resizing.

# Window shortcut and selection acceleration

- Ctrl+Q closes the window through the same guarded command as the close button, outside modal/menu scopes.
- Drag-selection scrolling accelerates over 300 px beyond either edge, from 600 to 3600 logical px/s, instead of reaching its old cap only 24 px outside. Near-edge motion retains a gentle ramp and release stops scrolling.

# Unified header, sharp symbols and consistent navigation

- Validation: 71 application tests passed, including seam drag handling, aligned header heights, sidebar-to-file focus transfer, vertical grid boundaries and continuous press release. Native GNOME visual/compositor testing remains outstanding.

- Sidebar and main controls share a 56 px header height (64 px touch). Window drag handling covers the complete top band, including pane seams and padding; button-drag suppression remains intact.
- Close is excluded from keyboard focus. Sidebar Up/Down/Home/End navigate places; Right transfers focus into the file view without opening a location.
- One vertical grid rule now preserves columns at both top and bottom, including incomplete rows and search results.
- Press feedback uses a gentler 2.5% compression and a damped release that preserves both current position and velocity. Removed the forced release-time scale jump.
- Shared symbolic icons remain SVG, painted through GPUI at device-pixel-aligned bounds. Fallback glyphs keep fixed sizes during presses; main fallback symbols use the 32 px role.
- Drag-selection edge scrolling now reaches 1600 logical px/s, up from 800, with the existing progressive edge ramp.

# Focus traversal and drag-selection edges

- Validation: 68 application tests passed, including Tab traversal into the directory, last-row Down behavior, and drag-selection scrolling/release outside the viewport. Native GNOME Wayland visual/input verification remains outstanding.

- Made the actual file-content composite a registered Tab stop, replacing the window-root focus attachment. Entering it by Tab chooses a valid first item when none is focused.
- The shared focus outline is inset within control bounds, avoiding clipped/broken sides in sidebar and clipped containers.
- Down retains the current column when no item exists below, including the last row and incomplete rows. Search follows the same rule.
- Drag selection continues beyond the content viewport through window-level pointer capture. The 24 px top/bottom edge zones scroll progressively up to 800 logical px/s while selection updates; release outside the pane stops it.

# File activation and full-pane shadow

- Validation: 66 application tests passed, including rapid distinct-target clicks, duplicate suppression, refresh during a press, and exact animation rest states. Real GNOME Wayland visual verification remains outstanding.

- Rapid clicks on different files are no longer rejected merely because the platform reports a multi-click sequence. Repeated activation of the same target and folder click-through remain suppressed.
- File clicks use the captured name/inode and originating tab/location, so an unchanged target survives background directory reconciliation. Drag, scroll, selection and nested controls retain their separate handling.
- Added a small preview-only press: 3.5% compression over 55 ms, followed by a 160 ms spring release. Hitboxes, captions and layout stay fixed; activation is immediate. Reduced motion disables it.
- The header shadow now spans the complete main pane, including its side gutters, and fades in/out over 140 ms with interruption-safe retargeting. Content padding is preserved.

# Keyboard focus and scrolling refinement

- Validation: 64 application tests passed, including focus activation rules, interpolated keyboard reveal and direct reduced-motion scrolling. Native GNOME visual/input verification remains outstanding.

- Only arrows and Tab enable keyboard focus indication. Typing, activation and unrelated shortcuts no longer enable it; pointer presses hide it.
- The focus outline follows the full control geometry and is clipped to its owning content viewport, rather than shrinking around partially visible items. Grid focus uses the shared 20 px highlight radius.
- Keyboard item reveal now retargets a bounded scroll transition; large jumps apply excess distance immediately. Reduced motion scrolls directly.
- Wheel input has a smaller initial step (10%) and a slightly longer 26/s decay, reducing the abrupt start while preserving total distance and immediate reversal.
- Replaced the nearly invisible one-pixel box shadow with a 14 px feather drawn inside the viewport. It remains absent at the top and increases with scroll depth in both directory and search views.

# Scrolling and scroll-aware header separation

- Validation: all 62 application tests passed, including scroll-distance conservation at 60/120/144 Hz, direction reversal, precise-input handling and header-shadow visibility. Native-device feel and GNOME Wayland visual verification remain outstanding.

- Restored bounded wheel easing: 35% immediate response, with the remaining distance settling quickly using elapsed time. Rapid input preserves distance, reversals discard the old-direction tail, and reaching an edge stops motion.
- Precise touchpad events pass through directly, including momentum supplied by the platform. No second synthetic fling is added. Reduced motion uses direct scrolling.
- Replaced the heavy permanent header shadow with two restrained soft layers. Strength follows scroll depth over the first 24 logical pixels; no shadow is painted at the top. Directory and search use their own scroll positions.
- Other non-popup motion remains disabled, except the previously requested file-highlight fade.

# Search parity and truthful SWF previews

- Validation: 60 application tests and 4 contained-worker tests passed. Search hover enter/leave and the shared header shadow are covered. Real GNOME Wayland visual verification remains outstanding.

- Directory and search tiles now compose the same highlight implementation: colours, rounded corners, hover tracking and 160 ms reversible fades. Search identities use the full path, rather than the result index.
- Strengthened the shared header shadow, including search, and added spacing below the match count. Search captions fit two lines within the existing tile geometry.
- Removed SWF embedded-artwork extraction because arbitrary assets do not represent the rendered file. SWF requests bypass old cached artwork and explicitly report frame rendering unavailable. Full SWF support remains blocked on a verified contained renderer; no scripts are executed as a fallback.

# Default directory order

- Folders always precede files. Dot-prefixed names sort after ordinary names within each group, retaining natural filename ordering (2 before 10).
- Hidden-file visibility is unchanged; this ordering applies when hidden entries are shown.

# Header drag, highlights and preview reliability

- Retire header interaction state when handing a drag to the compositor, so a missing release cannot leave a button pressed. Command suppression during dragging remains intact.
- File/folder highlights now use darker shared colours, 20 px grid corners and a retargetable 160 ms fade in/out. Other non-popup motion stays disabled; desktop reduced motion also disables highlight fades.
- Protect the full realized directory range and folder miniatures from eviction before drawing any tile. Discard queued offscreen preview work. Folder records no longer consume the decoded-image count; decoded previews retain the existing 112-set ceiling and metadata has a separate 512-record cap.
- Experimental SWF embedded-artwork previews: FWS/CWS, DefineBitsJPEG2 containing JPEG/PNG/GIF. Parsing and decompression run in the existing contained image worker with bounded input, output and tag counts. No ActionScript executes. ZWS, vector rendering, timeline composition, separate alpha tags and nested sprites remain unsupported. The inspector labels the preview as embedded artwork.
- Validation: 61 application tests and 3 real media-worker tests passed, including SWF FWS/CWS fixtures, cache protection and missing-release header interaction. The GPUI test backend lacks native window moves, so that compositor call is excluded from the test build. Full GNOME Wayland visual verification and broad real-world SWF coverage remain outstanding.

# Popup-only animation policy

- Dropdowns, context menus and popup dialogs retain their existing opening/closing motion and respect the desktop reduced-motion setting.
- Folder navigation, tabs, grid/list changes, hover/selection, keyboard focus, dragging, deletion and loading states now update immediately.
- Removed application-generated smooth scrolling and momentum; scroll input is applied directly. Platform-provided touchpad scrolling remains available.
- Navigation no longer retains an outgoing directory snapshot for animation.
- All 58 application tests and 3 media-worker tests passed, including immediate focus, direct scrolling, navigation and popup interactions. Native GNOME Wayland visual verification remains outstanding.

# Subtle motion refinement

- Popup, right-click menu, dialog and scrim animations are unchanged.
- Folder opening uses a 150 ms light fade with a 1.5% preview scale adjustment. Back/ancestor navigation uses a short 24 px, 180 ms slide; toolbar icons remain fixed.
- Hover and selection colours blend over 90 ms with bounded state. Grid/list switches use a 120 ms fade, not a geometric layout morph.
- Drag pickup uses a smaller 3% squeeze. Confirmed Trash removals combine their fade with a 4% preview shrink; failed operations do not hide files.
- Loading placeholders use one faint opacity cycle and then settle, avoiding a continuous idle shimmer. Places drawer motion remains unchanged.
- All 58 application tests and 3 media-worker tests passed. Native GNOME Wayland visual and compositor-input verification remains outstanding.

# Highlighting, Trash motion and header dragging

- Softened hover and selection fills. The keyboard ring travels with a 200 ms ease-out and a smaller initial appearance, removing spring overshoot.
- Header icons stay in fixed positions during navigation. Only the location text and directory content transition, eliminating duplicate animated toolbar icons.
- A press on a header button can initiate a native window drag after the movement threshold. A completed drag suppresses the button action, including when the pointer returns to the press position.
- Confirmed missing entries after a Trash operation fade for 140 ms before the grid reflows. The outgoing tiles cannot activate. Failed items stay present. Reduced motion applies the listing immediately.
- All 58 application tests and 3 worker tests passed. Compositor window dragging and visual quality still require GNOME Wayland verification.

# Header input and icon stability

- Header whitespace above, below and between controls now participates in compositor window dragging using the existing movement threshold.
- Buttons and the location control consume their own press, preventing a button press from starting a window drag. Each fresh pointer press clears stale drag state.
- The outgoing header has a separate element identity, preventing its window controls from sharing state with live controls during a transition.
- Header and page translations align to device pixels to reduce icon raster shimmer.
- A new interaction test verifies a blank-header press arms window dragging, release clears it, and the overflow button opens without arming a drag. The final run passed 58 application tests and 3 worker tests. An earlier run encountered an intermittent drive-fixture timing failure.
- Native compositor dragging and visual flicker still require confirmation on GNOME Wayland.

# Path header and page separation

- The navigation header displays the absolute directory path. Clicking it opens the full editable path; labels longer than available space use an ellipsis.
- The header slides with its directory using the same transition sample and direction. The outgoing header is a passive visual copy.
- A subtle downward shadow separates the navigation area from content. The overlap edge shadow is slightly stronger.
- On compact windows with a separate window-control row, that row remains fixed.
- The application and worker suites passed, including long-path layouts and rapid mouse history navigation. Visual GNOME Wayland verification remains outstanding.

# Integrated navigation layout

- The current location uses the flexible space in the navigation row, with ellipsis inside the text element.
- Navigation and action controls keep their full target sizes. A dedicated dragging region remains between the path and actions.
- Optional Search, New tab and View actions move into overflow according to available main-pane width and input density.
- A parent breadcrumb appears only when the pane has enough room. Both breadcrumbs use the shared button geometry, typography and keyboard activation.
- A long-directory regression test checks nonoverlapping controls from 320 to 1440 px in pointer and touch densities, and verifies that activating the location exposes the complete path. All 60 application and worker tests passed.

# Directional navigation and larger defaults

- Back and Up slide the outgoing page to the right, uncovering the previous directory. Forward and entering a folder bring the incoming page from the right. History direction takes precedence over ancestry.
- Page transitions use a 280 ms monotonic curve with a gentle start and finish, plus a subtle shadow along the overlapping edge.
- Default grid tiles increase to 160 px, with 144 × 117 previews and matching caption widths. The sidebar is 200 px. Body text is 15 px, control text 14 px and filenames 13 px.
- Pointer controls increase to 36 px, list rows to 48 px, and the integrated navigation area to 72 px. Touch targets retain their 48 px minimum. The narrowest layout uses one grid column.
- Application layout and interaction tests passed at the tested widths. Real GNOME Wayland visual verification remains outstanding.

# Filename and navigation refinement

- Grid captions use a centered 128 px text area aligned with the preview. Long unbroken names truncate with an ellipsis. Search result captions use the same width.
- Opening a different location brings the incoming directory across the full pane over 250 ms, covering a retained visual copy of the previous page. The outgoing copy has no interactive file controls and retains at most 256 visible entries. Rapid navigation replaces the transition. Reduced motion disables it.
- The package includes bin/aera built with Rust 1.95.0 and optimization level 3 against retained dependency artifacts from the locked build. The production GPUI artifact enables Wayland. All 56 application tests and 3 worker tests passed. This recovery build used rustc directly because dependency sources and native development packages were unavailable. A fresh Cargo rebuild and visual GNOME Wayland verification remain outstanding.

# Interaction polish

- Back and Forward remember the focused filename and vertical scroll position for each history entry. Going Up focuses the folder just left when it is still in the parent listing.
- A new tab inherits the current grid/list view, hidden-file setting, focus and scroll position. Later changes belong to that tab.
- Keyboard navigation scrolls just far enough to reveal the next row. Page Up and Page Down use the directory viewport height. Ctrl+arrow moves focus while preserving the selection.
- F2 initially selects the filename stem, leaving its final extension in place. Folder names are selected in full. Submitting an unchanged name closes the form without a rename operation.
- Rename and New folder keep invalid names in the field and explain the issue inline. The primary form button now uses the shared control and supports keyboard activation.
- Ctrl+L selects the current path so typing replaces it immediately.
