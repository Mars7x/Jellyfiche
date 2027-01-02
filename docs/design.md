# Design

How Jellyfiche looks and behaves, for anyone changing its interface. The rules shared
by every Skaera app are in Skaera's
[design guidelines](https://github.com/Mars7x/Skaera/blob/main/docs/hig.md).
This page covers only what Jellyfiche adds.

- [Principles](#principles)
- [The window](#the-window)
- [The file view](#the-file-view)
- [Selection mode](#selection-mode)
- [Dragging](#dragging)
- [Recent](#recent)
- [The file picker](#the-file-picker)
- [Quick look](#quick-look)
- [Menus and dialogs](#menus-and-dialogs)
- [Colour](#colour)
- [Type and words](#type-and-words)
- [Spacing and sizes](#spacing-and-sizes)
- [Motion](#motion)
- [Keyboard and touch](#keyboard-and-touch)
- [Accessibility](#accessibility)
- [Shared widgets and exceptions](#shared-widgets-and-exceptions)

## Principles

- Files come first. Their pictures and names carry the colour; everything round
  them is neutral grey.
- Controls are Skaera's widgets. Jellyfiche draws only what is file content: folders,
  archives, type labels, the play mark on a video and the picture being dragged.
  A test, `tests/nothing_custom.rs`, checks this and lists what's allowed.
- An item behaves the same in a folder, in search results and in Recent.
- A file job belongs to the window, not to a folder or a pane, so moving around
  never stops it.
- Nothing is lost quietly. Replacing uses the Trash, and what can't be undone is
  asked about first.

Jellyfiche's sizes are in `src/design.rs` and its timings in `src/motion.rs`. The
tests in `src/design.rs` fail on spacing off the scale, a colour that isn't a
named one, a dot between words, or an icon that doesn't ship.

## The window

- From 600 points wide, the sidebar sits beside the files. (A point is one pixel
  at 100% scale.) The main menu is at the top of the sidebar.
- Below 600 points, the window is a phone's: pages under two tabs, Recent and
  Browse. Browse opens on the list of places. Both Recent and the list of places
  show the main menu in the header. A folder has Sort there instead.
- There's no split view below 600 points, as two panes don't fit.
- In split view the sidebar acts on the pane in use.
- Tabs are in a strip under the header, once there's more than one. Each pane has its
  own. They share its width, and past that it scrolls beside a button that lists them.
- A tab dragged off its strip has the page make room for a panel at its right edge.
  Over the right half, the panel takes all of it and the files move aside, as split view
  will have them. Let go there, split view opens over the panel.
- A new tab goes after the rest. The middle button opens one behind the folder shown.
- There are no such tabs below 600 points. Those open wait until the window is wider.
- The selected or focused item is named in a small label at the window's foot, with
  its size or item count. It never covers that item. Resting the pointer on a file
  shows nothing.
- The shadow under a header grows over the first 24 points of scrolling, so it
  never pops in.

## The file view

- Folders come first and hidden items last, in every order.
- A folder shows up to six pictures of what's inside. A standard folder, such as
  Documents, keeps its own icon.
- A file with no preview shows its type. A type Jellyfiche can't be sure of from the
  name keeps its group's colour rather than claiming to be something.
- A plain click opens and doesn't highlight. Ctrl, Shift, the keyboard and
  dragging do.
- Cut items are dimmed until they're pasted. Items on their way in are dimmed,
  with a bar of their own.
- A press shows only after 250 ms, so a click, a touchpad's tap or a drag doesn't
  flicker. A
  file opens at once and the press plays out meanwhile.

## Selection mode

- Select, in an item's menu, starts it.
- Every item gets a circle, and a click picks instead of opening. So do Space
  and Enter.
- A picked item's menu is for everything picked. Another item's menu is for that
  item alone, and keeps the picks.
- Escape leaves the mode from anywhere, and the keyboard goes back to the files.
- The actions sit in a bar at the bottom. The view leaves room under its last
  item so the bar never covers it.
- At phone width the mode takes the place of the header and the tabs.

## Dragging

- Several items are a stack: the dragged one in front, up to two behind it, and
  the count on the corner.
- Over a folder that will take the drop, the folder gets a ring in the accent
  colour, the stack shrinks so the folder shows, and a label says what will
  happen ("Move to Trips").
- A green plus means the drop will copy. Ctrl can be pressed or let go during
  the drag.
- Resting on a folder for 1.2 seconds opens it. Its highlight fills and blinks
  first, so it's never a surprise.
- Called off, every item glides back to where it came from.
- The picture is the same inside and outside the window.

## Recent

- The newest files are large cards and the rest are rows grouped by day.
- Rows are 56 points tall at the standard size and grow with the cards.
- An item that moves glides to its new place. One that changes from a row to a
  card fades in instead.

## The file picker

- It's laid out as Jellyfiche's own window, with the same sidebar, path and buttons.
  What the app asks for is at the top of the sidebar.
- A folder slides in over the last under the header, which stays. Another place, no
  deeper than the last, fades in.
- What's chosen is on a bar that rises at the foot, with the one button that
  finishes. The button isn't there until there's something to finish with. The bar
  grows as files join it.
- A tick is on the picture. Where several can be chosen, every file has a circle.
- Saving is a small form, as most files go to a folder already in mind. The folders
  slide in over it, in the same window, only for another one.
- Files are faded while saving. They show what's there, and one can lend its name.

## Quick look

- The file is all there is: edge to edge, on plain black, in the light theme too.
- Quick View controls use solid dark surfaces, as do their panels and menus.
  Only the floating tab bar blurs the content below. Controls fade a moment
  after the last move or when video starts, unless one is in use.
- Pixel art is enlarged with its squares sharp.
- A PDF's pages run on, one under another, at one scale.
- Going to the next file is a swipe or an arrow, with no strip or list of files. Its
  name comes with it, growing as the last one shrinks. Buttons both files have stay
  still, and the others fade.
- A file grows from its visible thumbnail and returns to it on dismissal.
  If the thumbnail is unavailable the preview fades.
- A picture shows at once from the folder's small one, and the large one fades in
  over it.
- Zoomed in, only the picture is there. A tap has the controls back.
- The seek bar is a thin line, and all of the film. Pulled up from it, a point is
  worth less and less, until each frame is 10 points wide 190 points up. Marks spread
  round the handle, and dots over it show how far up it is. Going up or down never
  changes the frame.
- Pulled up, it runs on while it's pushed past the bar's end, faster further out.
- Only the bar is gone through. On the video itself, a swipe is to the next file or
  closes it.
- The time is large where the name was, clear of the hand. A song's bar is its own
  shape.
- Speed, subtitles and sound are behind one button, and trimming and turning behind
  another. Short lists of tracks use a toggle group. With more than three
  options, a menu shows every choice and marks the current one.
- An edit that replaces the original puts the original in the Trash.

## Menus and dialogs

- Use Skaera's anchored popover at every window width. A context menu opens
  at the pointer or keyboard target. A menu button stays visible while its
  popover opens and closes.
- Closed, a menu or dialog gives the keyboard back to what opened it.
- Something that goes wrong while a dialog is open waits its turn, and is said
  once that dialog closes.
- A menu shows the key for each action that has one, written as in the Keyboard
  shortcuts dialog. A test keeps the two the same.
- Forms, such as Rename, have Cancel and their action in the header. Questions,
  such as Empty Trash, have their answers along the foot.
- A finished job's card leaves after four seconds, or stays while the pointer is
  on it. A failed one stays until it's closed.

## Colour

The palette is Skaera's, in light and dark. Jellyfiche adds two things:

- Folders retain their chosen colour, the curved tab, special-location glyphs
  and content previews. Keep a thin lip visible below the lighter face.
- Real thumbnails and embedded artwork take priority. While waiting for a
  thumbnail, draw one folded sheet with transparent margins. Fade it away
  when the thumbnail arrives. Keep the type tag on the thumbnail itself.
- Use the type key from the core. `data/file_type_colours.csv` records core
  colours. `src/paper_kind.rs` assigns sheet tints and symbols, including the
  connected Flatpak cube. Generic and game formats use lettering alone.
  Unrecognized extensions get a stable colour. A missing extension gets no
  invented lettering. Preserve the full file name in the file model.
- At small sizes keep the symbol and leave the extension to the list's type
  column when present. Selection, focus and hover stay on the file item.
  Native drag images use the compact silhouette.
- Archive boxes have an amber lid, recessed handle and centred extension.
  A real compression job fills the handle. Extraction drains it. Keep the
  lettering and body stationary. A successful job settles back to rest.
  Cancellation clears the motion without signalling completion. Respect
  reduced motion and keep file operations independent of animation timing.
- Artwork does not determine whether a format can open. Folder navigation
  remains immediate on desktop and uses the existing swipe transition in
  narrow layouts.

Quick View uses Skaera's dark palette over media. Carry the desktop accent
and contrast settings through to the controls, the crop selector and the
trim playhead. Hover, file selection and the current location stay neutral.
Document colours, captions and crop guides belong to the preview content.

## Type and words

- Text is Inter at Skaera's sizes, and grows with the desktop's Large Text
  setting.
- A file name that doesn't fit is shortened. The whole name shows at the
  window's foot when it's selected or has the focus.
- Labels use sentence case and Canadian spelling: Behaviour, not Behavior.
- Parts of a sentence are joined with commas, never with dots: "2 of 5, 1.2 of
  3.4 GB".

## Spacing and sizes

Spacing is 4, 8, 12, 16 or 20 points (`SPACE_XS` to `SPACE_XL`), with 1 or 2
only for fine adjustment.

| What | Points | Name in `src/design.rs` |
| --- | --- | --- |
| Phone layout below | 600 | `SIDEBAR_WINDOW` |
| Sidebar's width | 200 | `SIDEBAR_W` |
| Space round the files | 12 | `MARGIN` |
| Space between items | 8 | `GAP` |
| A file's corners in the grid | 20 | `RADIUS_FILE` |
| A file's corners in the list | 8 | `RADIUS_CONTROL` |

Tiles and rows come in five sizes: 75, 100, 125, 150 and 200%.

## Motion

Highlights fade in and out as in every Skaera app: see Presses and highlights
in Skaera's guidelines. Pages and dialogs move on Skaera's springs. With the
desktop's animations off, everything happens at once.

| What | Time |
| --- | --- |
| Selecting, pressing | 160 ms |
| A header's shadow, items gliding to a new place, a drag gliding back | 240 ms |
| Selection mode and the location field, in and out | 200 ms and 140 ms |
| A folder opening under a drag | 1.2 s |

Moving pictures land on whole pixels, so their edges stay sharp.

## Keyboard and touch

- Every action has a key, and none is an F key, as many laptops hide those.
- Tab moves between the window's parts and the arrows move within one. At a
  part's edge, an arrow goes on to what's nearest that way: up from the files to
  the header, left to the sidebar. It goes to what's level with the item it left,
  both ways.
- In a narrow window the arrows go down to the tabs and back up without opening one
  or moving the page. Enter opens a tab, and each keeps its place.
- A key acts only on an item that shows it, as chosen or by the focus ring. In a
  folder just opened with the pointer, the first arrow goes to the first item.
- Escape undoes one thing at a time: a menu, a dialog, the choice, the search.
- The focus ring fades after three seconds without a key press.
- Tab in a dialog passes over Close, which Escape does.
- Swiping sideways goes back or forward, and the page follows the fingers.
- On a touchscreen, holding an item lifts it to be dragged, and holding on opens its
  menu.

## Accessibility

Skaera's widgets carry their own names and states for screen readers. Give every
icon-only button a name, and never show a state by colour alone. How this works
in the code is in [Engineering](engineering.md#screen-readers).

## Shared widgets and exceptions

Prefer the same Skaera controls at every window width. The narrow header uses
`HeaderBar`, and `Tuck` measures the search action. Main, Sort, Playback and
the selection bar's More action use `MenuButton`. The browser resolves file
targets and commands. Browse, Settings, the Save form, Properties and the
skipped items list use `ScrolledWindow`. Settings use `OpeningRows` for
insertion and removal.
The toolkit supplies the field palette, separators, interaction feedback,
focus geometry and live form errors.

Keep the following app behaviour narrowly scoped. Revisit a local implementation
when another app needs the same interaction or when Skaera offers an equivalent.

- **File collections** — Recent interleaves dated headings with virtual rows.
  The browser restores the exact viewport and follows stationary pointers after
  a directory refresh. Virtual lists and external scrollbar gutters keep explicit
  scroll handles. Only file thumbnails, badges and drag stacks use image colours.
  A file press waits 250 ms for drag recognition. A quick tap still compresses
  and releases the file image. Keep this arbitration in the file model.
  Menu and Ctrl+M open the target's menu in folders and results. Ctrl+Shift+M
  opens the folder menu. Jellyfiche leaves function keys free.
- **Picker** — Keep folder policy, accepted names, and selection summaries local.
  The main picker header combines Skaera's `Fitting` with split window controls.
  Its path consumes spare width and must stay usable when actions disappear.
- **Quick View** — Neighbouring pages coexist during a swipe. Only the active
  title records a menu anchor. The browser routes the title and Save actions.
  Skaera draws the buttons and motion layers. Jellyfiche draws the solid backing
  and edge in `src/quick/plate.rs` so they can fade independently of the controls
  when swiping from media to text. A focus marker can follow
  the plate while the interactive button sits one point inside it.
  The Edit overlay composes `page_title` and the standard form buttons within
  the media insets. It must not add another window drag area over the picture.
- **Document previews** — Quick View indexes long text in blocks and measures
  spreadsheet cells as they enter the viewport. Keep document zoom, column
  widths and cell positioning in the file renderer. Use Skaera typography for
  controls and `ToggleGroup` to switch sheets.
- **Media** — The file renderer knows which thumbnail, PDF page or crop can
  receive a returning image. Preserve zoom about the fingers, held-key scrolling,
  the frame-accurate seek and trim limits, and the play glyph transition. The
  player supplies timing and frames to Skaera's scrubber and buttons.
  Use the motion clock for trim and scrub gestures. The decoder keeps its own
  playback time. Make room for larger time labels by hiding the remaining time
  when the seek track would become too short.
- **Timing** — Keep the scroll edge's immediate ease-out and different entry and
  exit durations for selection and path editing. A symmetric fade changes how
  these respond to a reversal.
