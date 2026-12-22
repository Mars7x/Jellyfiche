# Aera's design

The rules Aera's interface is built to, and why. This page is for anyone
changing how Aera looks or moves. How to use Aera is in [usage.md](usage.md).

- The values live in `src/design.rs` and `src/motion.rs`. What Skaera's widgets
  draw is set in Skaera itself.
- The rules shared by every app on Skaera are in Skaera's own guide,
  `../skaera/docs/hig.md`. This page covers what Aera adds, and how the shared
  rules apply to a file manager.
- A value off these scales, or something drawn by hand where a shared piece
  exists, is a bug to fix, not a variant.

A few words used below:

- **point**: the unit of size. One point is one pixel at 100% scale.
- **token**: a named value, such as a colour or a spacing, used instead of a
  raw number.
- **surface**: a raised area, such as a dialog, a menu or a sheet.
- **sheet**: a dialog that rises from the bottom of the window, at phone width.
- **scrim**: the dimming laid over the page behind a dialog.
- **toast**: a small card in a corner that reports a job.

## Principles

- **One way to show each thing.** Hover, selection, focus, a header's edge, a floating
  surface: each looks and moves the same wherever it appears.
- **Neutral, with one accent.** Surfaces, highlights and selection are neutral greys.
  The desktop's accent colour is kept for a dialog's main button, a switch that's on,
  the keyboard's focus ring, the text caret and selected text, and determines the
  closest palette for folders.
- **Rounded rectangles, one family of corners.** Buttons, fields and bars are Skaera's
  rounded rectangles; an icon button is a rounded square, and only a check circle or a
  dot stays round. Surfaces (the window, dialogs, menus, sheets) are rounder, and a
  row lit inside one runs parallel to its corners.
- **Quiet chrome.** No frames around things that don't need them, no ruled lines where
  space or a fill already separates, no dot separators (" · ") in text.
- **Crisp on the pixel grid.** Edges, outlines, text and icons land on whole device
  pixels, so a line is one line, not two soft ones.
- **Motion that explains.** Things move to show where they came from or went; nothing
  animates for its own sake. With the desktop's animations off, everything happens at
  once.

## Decisions

The choices that shape Aera most, and the reason for each.

| Decision | Why |
| --- | --- |
| Wayland only, and its own look on any desktop. It follows GNOME's conventions (button order, header double-click, colour scheme and accent from the XDG portal) but not GNOME's appearance settings. | One rendering everywhere: text, corners and spacing don't change with the desktop's theme or font settings. |
| Controls are Skaera's rounded rectangles, as GNOME's are, rather than pills; surfaces are rounder, and rows inside them follow their curve. | One set of corners shared with Skiff and every app on Skaera; a ring or fill follows its control's own corners. |
| Tab and Shift+Tab move between the window's sections (the sidebar's header, the places, the header bar, the files); the arrows move within one. The files and the sidebar move by their own order; anywhere else an arrow goes to the nearest control that way on screen (Skaera's spatial focus, `Window::focus_toward`). | One key press reaches each part of the window, rather than Tab stepping through every button and file on the way. Moving by where things are on screen is what a controller's d-pad will need too. |
| The arrow pointer over everything you can click, buttons, rows, files and headers alike. Only a link shows the pointing hand (Skaera's `LinkButton`). The text beam is for text fields only, and the resize arrows for the window's edge. | Aera is an app, not a web page: GNOME's apps keep the arrow over their controls. A link is the one thing that leaves the app (a web page, say), so it's the one thing that looks like one. |
| Hover shows and clears at once; selecting, deselecting and pressing fade (160 ms). | A hover that faded in trailed behind the pointer and felt laggy. A click's change fading shows what changed. |
| A row with a control at its end (Settings) doesn't light up as a whole. Its button lights up itself; a switch takes a faint tint while the pointer is anywhere on its row, the whole row being what you click. | A whole-row highlight was heavy and hid the control. Lighting the control shows exactly what will act, and nothing lights up that can't be clicked. |
| Shortcut hints in menus are muted key caps (Skaera's `ShortcutLabel`), as the Keyboard shortcuts dialog's keys are (Skaera's `ShortcutsDialog`). Both write each key the same way, and a test holds menus to the dialog's list. | The user's pick for the widget set (key caps); one way of writing a key everywhere. |
| No F keys. Rename is Ctrl+R, split view Ctrl+\\, the context menu Ctrl+M. | Many laptops put F keys behind Fn; every action should be one chord away. |
| Menus are Skaera's `PopoverMenu`: native popups (`xdg_popup`) where one can open, in the window otherwise (and in tests), sized to their longest row (200 to 420 points), opened on the press, with no arrow, 4 points from their button. Their rows are grouped into sections between separators; sort orders are radio items, Reverse order a check item, Open bold and Move to Trash red. A click anywhere else closes one and does nothing more. The keys are GTK's: the first Down lights the first row, typing goes to a row, Enter chooses as it's let go. | Native popups can reach past the window and the compositor flips them at screen edges. Sized to fit, labels never cut. Under a popup's grab, Wayland still sends clicks on Aera's own window to Aera, so Aera closes the popup itself, as GTK does. |
| Below 600 points wide the window is a phone's: pages under Recent and Browse tabs, starting on Browse's list of places; every dialog, alerts included, rises as a sheet, as libadwaita's do, Settings' pages as tabs along the bottom; no split view. | A phone's file app works this way, and a bottom bar is in reach of a thumb. Two panes don't fit. |
| A floating window keeps 18 points around it for its shadow, but only an 8-point band takes presses (to resize). | The shadow fades out fully instead of ending in a square edge, and a click in the rest of it reaches the window behind, as with GTK's windows. |
| Every overlay scrollbar sits 4 points inside its area's edge. | Scrollbars in different places looked like different controls when some sat on the edge. |
| Text: each glyph on a whole pixel; a line takes room for its last letter; truncation measures the line as laid out. | Letters stay equally crisp, a pair is always the same distance apart, and a label that fits is never cut. |
| A file operation belongs to the window, not to a pane. | Closing split view shouldn't wait on, or cancel, a copy running in the pane that goes. |
| Native menus have no motion of their own; in-window ones close at once too. | The desktop animates its popups, if it does; animating twice looked wrong. |

## Colour

Every colour is a token with a dark and a light value, read for the current scheme:
the shared widgets' palette (`skaera::widgets::style::Colours`). `design.rs` reads the
ones Aera draws with itself under its own names (`MAIN`, `FILE_SELECTED`, `TEXT`...).

| Role | Token | Dark | Light |
| --- | --- | --- | --- |
| The file view, the page | `main` | #101010 | #fafafa |
| The sidebar, a dialog's side list | `sidebar` | #171717 | #efefef |
| Floating surfaces: menus, dialogs | `surface` | #191919 | #f6f6f6 |
| Inset fields | `inset` | #1c1c1c | #f0f0f0 |
| Filled boxes: search fields, window button discs | `fill` | #242424 | #e6e6e6 |
| A chosen control or file: sidebar place, tab, menu row, a selected file | `selected` | #2b2b2b | #e2e2e2 |
| Text | `text` | #f0f0f0 | #1f1f1f |
| Secondary text, icons at rest | `muted` | #9a9a9a | #6b6b6b |
| Errors | `error` | #f28b82 | #c62828 |
| Destructive buttons | `destructive` | #b3261e | #c0392b |
| Behind a dialog | `Colours::scrim_opacity` | black 44% | black 25% |

The accent comes from the desktop (`org.freedesktop.appearance accent-color`), falling
back to GNOME's blue #3584e4: primary buttons and switches that are on (white text; a
switch's knob white with 14% of the accent), selection mode's ticked circles, the
keyboard's focus ring and a long press's ring, the text caret and selected text, and
the ring round a folder a drag would drop into. Folder palettes follow the nearest
accent hue, with shades tuned for each theme. Hover, selection and the current place
stay neutral.

File types each have a colour, from `data/file_type_colours.csv` (compiled into
`type_accents`), shown in a file's type pill: mixed into a dark translucent pill so
its light text stays legible. An extension alone never claims an identity it can't
confirm (a `.key` could be a Keynote file or a key), so ambiguous types keep their
category's colour.

## Type

Inter, bundled with Skaera's widgets as its variable font, so each weight is drawn at
its own weight:

- **Medium (500)**, the base: names, labels, buttons, rows. Regular renders thin light
  on dark with greyscale antialiasing.
- **Regular (400)** for secondary text in `MUTED`: descriptions, sizes, dates, paths,
  shortcut hints.
- **Semibold (600)** for titles and headings only. A chosen option isn't bolded; its
  fill marks it.

| Role | Size / line | Token (`skaera::widgets::style::text`) |
| --- | --- | --- |
| Dialog titles | 17 / 24 | `TITLE` |
| Body: rows, menus, buttons, fields | 14 / 20 | `BODY` (Aera's `BODY_LINE`) |
| Secondary: headings, values, shortcuts | 13 / 18 | `SECONDARY` (`SECONDARY_LINE`) |
| Captions: footnotes, descriptions | 12 / 16 | `CAPTION` (`CAPTION_LINE`) |

These are the sizes at 100%. With GNOME's Large Text on, every size grows by its
factor (`text::BODY.px()` and the rest), so text is never sized on its own.

Every glyph's advance is rounded to a whole pixel. A line takes half a pixel more room
than its letters, rounded up (`laid_out_width`), since a letter can be drawn up to half
a pixel later than laid out. Truncation (`truncation_point`, in Skaera)
measures the laid-out line, not letters one by one, which would add that half pixel
per letter.

## Shape and space

- **Corners.**
  - **12**, `radius::BUTTON` (Aera's `RADIUS_BUTTON`): buttons (icon-only ones are
    rounded squares), dialog buttons, path crumbs, fields, segmented choices, tabs. A
    highlight or focus ring takes its control's corners.
  - **14**, `radius::ROW`: a row lit inside a surface (sidebar places, menu rows), the
    surface's corners less the 6 points round its rows, so the curves run parallel.
  - **8**, `RADIUS_CONTROL`: control-height things that aren't controls (list rows,
    Settings rows, Quick look's picture box, batch rename's preview).
  - **20**, `radius::SURFACE`: surfaces (the window, `WINDOW_RADIUS`; dialogs, menus,
    groups), and `radius::SHEET`, a sheet's top corners at phone width.
  - **Circles**, `radius::PILL`: the selection checkbox, dots and the play mark.
  - A file's highlight follows its picture: `file_radius`, 20 in the grid
    (`RADIUS_FILE`), 8 in the list.
- **Spacing.** 4, 8, 12, 16, 20 (`SPACE_XS` to `SPACE_XL`); 2 only between tightly
  stacked items. Page margin `MARGIN` 12; grid gap `GAP` 8.
- **Heights.** Controls, menu rows, fields and tabs: `control_height`, 36 (48 touch).
  Settings rows: Skaera's `row_height`, 44 (52 touch). Headers and bottom tab bars:
  `header_height`, 56 (64 touch).
- **Widths.** Sidebar `SIDEBAR_W` 200. Settings 720 where it fits, its side list
  showing icons alone below 560; Keyboard shortcuts 640, in two columns from 560. Phone layout below
  `SIDEBAR_WINDOW` 600.

## Edges, outlines and shadows

- **The window's outline**: one point of `WINDOW_EDGE` (7% white, 12% black in
  light), translucent, drawn just outside the window's clip by the shared widgets'
  frame (`widgets::window::frame`), as Skiff's is. Inside the clip, the rounded edge
  and the clip both thinned it at the corners.
- **Floating surfaces** (dialogs, menus) share that colour, `edge_colour()`. A sheet
  spans the window's width with no outline, its top corners `radius::SHEET`, in the
  window's own colour (`main`), lifted off the page dimmed behind it by Skaera's `sheet_shadow`
  (black 60%, 18% light, 6 up, 20 blur), with a 36 by 4 handle centred 6 points from
  its top. A shade lighter, it matched a dark desktop's grey around the window.
- **Elevation**: `floating_shadow`, black 18% (12% light), 2 down, 8 blur, for menus,
  dialogs, notices, the window and a drag's cards, nothing else. A drag's picture also
  takes the floating edge: without it, a dark corner of the picture against the dark
  window hid the card's rounding, and the corner looked cut off. A floating window keeps
  `RESIZE_INSET` (18) around it for it; `RESIZE_REACH` (8) of that takes presses.
- **A header's edge**: every page, pane and dialog casts it from Skaera's `ToolbarView`
  (`view::toolbar_view`), never placed by hand: a 14-point feather once content scrolls
  beneath, in Aera's colour (`edge_shadow_colour`). The file view, Recent, Browse and
  the sidebar give it a strength rising over the first 24 points (`header_edge`), eased
  by their own fades (`EdgeShadow::Strength`), below a list's column titles
  (`content_top`); a phone's tab bar has one while the page runs on beneath. A
  folder's foot has none, as there's no bar there to cast it. They stop `EDGE_CLEAR` (1 point) short of the
  sides, so they never darken an outline. Settings and About, Skaera's dialogs, cast
  the standard one from their page's scroll.
- **Focus**: the keyboard ring (Skaera's `focus::Ring`), a 2-point line in the accent,
  3 points outside its item and following its corners, while the item shows its hover
  state. It's in one overlay above everything except a dialog or menu covering its
  item. A ring never slides: the new one fades in at its item, tightening from just
  outside, while the old one fades out where it was.
- **Hairlines** only between rows of a group (Skaera's `divider`, `settings_divider`).

## Shared pieces

Build from these; don't restyle by hand.

- Every control is one of Skaera's widgets (`skaera::widgets`): buttons, rows, fields,
  menus, dialogs (Settings is its `PreferencesDialog`, About its `AboutDialog`), the
  views and their fills, selection mode's `ActionBar`, the type tag over a picture
  (`Tag::over_picture`), a folder's spring-loaded countdown (`spring_fill`). Aera draws
  only what's file content: folder and archive pictures, glyphs and the play mark on a
  picture, a dragged picture's backing, Quick Look's preview area and a loading
  folder's empty frames. `scripts/check-nothing-custom.sh`, run beside clippy,
  fails on anything else drawn by hand (a shadow placed by hand among it:
  `header_shadow(`, `footer_shadow(`, `scroll_shadow(` or a gradient of its own), and
  lists what's allowed and why.
- `ChoiceLabel`: a menu row's icon, label, shortcut hint and check, turned into
  Skaera's `MenuItem`s by `Browser::menu_of`.
- Dialogs and their groups are Skaera's (`Dialog`, `PreferencesGroup`); a sheet's
  pages are tabs along its bottom (`PageTab`).
- Jobs are Skaera's toasts (`ToastOverlay`, `Toast`) in the bottom-right corner, one
  look for a job running (picture, title, detail, bar, Cancel), done (picture,
  message, Undo) and failed (what failed, Details). A failure stays until closed, where a dialog stopped everything
  for an error the job had already reported.
- `icon()`: every icon by name, from Skaera's shared set, one stroke weight; the systems' logos are Aera's own.
- The overlay scrollbar (Skaera's `ScrollBar`, through `view::Scroll` and the file
  view's): a 4-point thumb, 4 points inside the edge, widening to 8 under the pointer
  over a faint track, shown 800 ms after scrolling and lingering 1.5 s after the
  pointer leaves; a press on the track glides the thumb's middle there.
- Scrolling is Skaera's own everywhere: a wheel notch eases in, a touchpad moves at
  once and flings on as the fingers lift; the keyboard's reveal glides the same way.
- The file view is Skaera's `GridView` and `ListView` (the list under a
  `ColumnViewHeader`: plain labels, the sorted one with its arrow), each item's fill
  theirs: grey when chosen, filled in place. A scrolled edge casts a shadow. Their
  rubber band (an accent tint and edge, on whole device pixels) reaches the pane's
  edges, and they move the keyboard through the folder, telling screen readers its
  item; presses, holds and drags on items are Aera's, as is Space, which previews.
  Recent is Skaera's views too, in a page that scrolls as a whole: a `GridView` of
  cards, and a `ListView` of each day's rows under its heading.

## Motion

Three durations: `HIGHLIGHT_SECONDS` 160 ms for a change of state, `MOVE_SECONDS`
240 ms for something moving or appearing, `PAGE_SECONDS` 300 ms for a page coming in.

| What | Duration | Curve |
| --- | --- | --- |
| Hover | instant | none |
| Selection, window-button presses, the focus ring | 160 ms | ease-out cubic |
| A header's or tab bar's edge | 240 ms | soft ease-out, under way at once |
| Recent's items gliding or fading in, a scrollbar track press | 240 ms | ease-out cubic |
| A dragged item returning, progress catching up | 240 ms | ease-out |
| Pages at phone width | 300 ms | ease-out cubic |
| Dialogs and the search bar opening, the scrim with them | 300 ms | Skaera's snap spring (`motion::snap`), a little past its place and back |
| Dialogs closing | 140 ms | ease-out fade |
| A sheet rising / sinking (phone width) | 300 / 140 ms | in, its own ease-out; out, quadratic ease-in, starting gently while it's all in view |
| In-window menus open | Skaera's `PopoverMenu`: a fade, rising a little | ease-out |
| Switches, the click choice | the shared spring | damping 0.7 |
| A pressed item | 90 ms to show, 70 ms tap | critically damped |
| Holding an item: the ring filling | 500 ms, from 100 ms in | ease-out cubic |
| A corner card rising in, 18 points | 320 ms | ease-out with a slight overshoot |
| A finished card's draining edge | 4 s, held while the pointer is on the card | linear |
| A corner card sliding away, 40 points | 220 ms | ease-out cubic |
| A finished card's tick popping in | 300 ms | past full and back |
| Selection mode's header, checks and bar coming in | 200 ms | ease-out; the checks (Skaera's `CheckButton::over_picture`) pop past full and back |

- **Springs** share one bounce, damping 0.7. A pressed picture springs back without
  overshoot, which would round to a one-pixel wobble.
- **A press** shows only after 90 ms held, as touch toolkits decide; moved more than
  2 px first, it's a drag. A file opens at once and its tap plays out meanwhile.
- **Pages at phone width**: the new page slides in from the right over the old, which
  drifts 30% left and fades by half; back reverses it. Changing tabs fades in place.
- **A drag of several items** is a stack: the item dragged in front, up to two more
  peeking out behind it up and to the right, dimmed, and how many go in a pill on its
  corner. It's the same inside the window and in the compositor's drag image, so it
  reads as several wherever the pointer is. A dragged folder's card is the folder's
  shape, its shadow following its tab and body; the cards behind and the tile left
  behind dim solid rather than see-through.
- **Recent's list** is grouped by day (Today, Yesterday, Past week, Earlier) in compact
  rows, 56 points at 100% and sized by Ctrl+plus and minus as the cards are, the folder under the name and the time at the end (with the weekday in
  the past week, the date before). Rows are 4 points apart, so chosen rows next to each
  other read as separate highlights, as they didn't when they touched.
- **A drag resting on a folder** opens it after 1.2 s, in the view or the sidebar, as
  GNOME Files and Finder do: long enough that passing over a folder doesn't, short
  enough to reach a deep folder in one drag. Its highlight fills from the bottom in the
  neutral selection grey meanwhile, then blinks twice, so the opening is never a surprise.
- **A drag into a folder answers at every step** (`view/drag.rs`, drawn with Skaera's
  `DragIcon`, `drop_highlight_at` and `dnd::DropTarget`):
  - The items behind the dragged one peek out up and to the right, dimmed; their count
    is in an accent pill on the stack's corner, and over a folder a pill under it says
    what a drop does ("Move to Trips").
  - Picked up, the other chosen items fly from their tiles into the stack (220 ms) and
    the count's pill pops in with a slight overshoot; their tiles stay, faded.
  - Over a folder that will take it, the folder is ringed in the accent with an accent
    tint. It doesn't lift: it keeps its place and shape. The stack shrinks by a quarter
    toward its corner so the folder shows.
  - Ctrl makes it a copy, shown by a green "+", and can be pressed or let go mid-drag.
  - Called off, every item in the stack glides back to its own tile, not only the one
    in front, the same from a folder, search results or Recent.
  - Dropped, the stack speeds up into the folder, shrinking and fading (260 ms), then
    the folder settles with a 7% bounce (340 ms). Where the items came from, the rest
    glide together.
- **Recent's items**: one whose place changes glides there; one that changes shape, a
  row moving up into the cards or a card pushed down into the list, fades in at its new
  place instead, as slid from the old one it was drawn in its new shape where the other
  had been.
- **Drag cards are drawn on whole device pixels** wherever the pointer puts them: between
  pixels, at a fractional scale, the picture and its backing rounded apart.
- **Moving things land on whole pixels**: a pressed folder scales about a whole-pixel
  centre; a centred dialog is nudged onto whole pixels.

## Layout

- **The window**: header, sidebar beside the file view from 600 points (Skaera's
  `NavigationSplitView`: full height, flush with the window, a hairline between), split
  view sharing the width. The location is Skaera's `PathBar`, one rounded track. Below
  600 (and never split), pages under Recent and Browse tabs (a `ViewSwitcherBar`), each
  a header with Back (an icon alone), the page's name centred, and a search field that
  searches in place; pages move as Skaera's `NavigationView` moves them.
- **Dialogs** are Skaera's (`Dialog`, `AlertDialog`, `ShortcutsDialog`): a card over a
  scrim on whole pixels, in the page's own colour. Forms (Rename, New folder, New file,
  Compress, Unlock, Log in, renaming several items) have Cancel and their action in
  their header bar; Properties and quick look a close button there; questions (Empty
  Trash, a name clash, closing while busy, an archive's password, a server's question,
  a notice) are alerts,
  their answers along the foot, an action that can't be taken back tinted red with the
  keyboard starting on Cancel. A name clash sets the two files side by side, the newer
  marked. Settings is 720 wide, Keyboard shortcuts 640, and most others 420; Settings
  and About close from a close button in their header. Tab in a dialog goes round its
  controls but passes over Close, which is for the pointer. At phone width every
  dialog, alerts included, rises as a sheet across the window; Settings is three fifths of the window
  tall (`sheet_height`: at least 380, leaving at least 64 above), its pages scrolling
  within; a tap above closes it. Headers, a dialog's head among them, move the window
  from a drag anywhere on them (Skaera's `window::drag_area`).

## Keeping to it

`the_views_keep_to_the_design_scales` (in `src/design.rs`) reads the source and fails
on spacing off the scale, a colour outside the tokens, or a dot separator;
`every_icon_named_in_the_source_ships` fails on an icon Aera doesn't ship; and
`a_menus_shortcut_hints_match_the_keyboard_shortcuts_dialog` holds menu hints to the
dialog's list.
