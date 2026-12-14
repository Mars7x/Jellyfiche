# Screen reader support: plan

Goal: Aera usable with Orca on GNOME (Wayland only; Aera doesn't support X11). Every control has a name and
role, the file view reads as a list of named items with their state, focus and
selection are announced as they move, dialogs and menus read as dialogs and menus,
and progress is announced without stealing focus.

## Where things stand

- **Stage 0 is done** (below): GPUI's AccessKit support is backported into what is
  now Skaera, and `SKAERA_NO_A11Y=1` turns it off.
- **Stage 1 is done**: every control has a name, a role and its state.
- **Stages 2 to 4 are mostly done**, because every control is now one of Skaera's
  widgets, which carry their own roles (`../skaera/docs/widgets.md` lists what each
  one tells a screen reader):
  - The file view is Skaera's `GridView` (a Grid named "Files", each item a GridCell
    named after its file, selected or not) or `ListView`, and the view holds the focus
    with the keyboard's item as its active descendant, so each move is announced.
  - Text fields are Skaera's `Entry` and `PasswordEntry`, named ("Name" in Rename); a
    password field gives dots as its value.
  - Dialogs are `Dialog`, `AlertDialog`, `PreferencesDialog`, `AboutDialog` and
    `ShortcutsDialog`, each a modal dialog named by its title; menus are
    `PopoverMenu`, with check and radio items and each item's shortcut.
  - Job cards are Skaera's toasts, told to screen readers as they come without taking
    the focus (stage 5).
- **What's left**: an item's kind and size in its description, split view's panes as
  named regions, the window's own name, and the manual pass with Orca (stage 6).
- **How elements are exposed:** a node is reported when an element has an id and a
  role (`div().id(..).role(Role::Button)`); properties come from `write_a11y_info`,
  actions back through `on_a11y_action`, and `on_click` registers Click by itself. The
  tree is rebuilt each frame, in prepaint, keyed by each element's global id.
- **Known upstream gaps** (from Zed's issues when this began; not rechecked since):
  static text has no AT-SPI Text interface, so Orca's say-all skips plain text
  (zed#67305); elements scrolled out of view still report as visible (zed#66730).
  Neither blocks Aera, whose content is named items (see stage 6).

## Stage 0 — AccessKit in the toolkit (done)

The toolkit was then a patched GPUI 0.2.2. Two routes were weighed: backporting Zed's
AccessKit change (#56065 and its follow-ups) onto 0.2.2, or rebasing onto GPUI from
Zed main. The backport was smaller and was taken.

- **Backported** #56065, its focus-ID fix (#57885) and the switch-off (#57954), Wayland
  only. The switch-off is `Application::new().inaccessible()`, used when
  `SKAERA_NO_A11Y` is set.
- **Dependencies:** `accesskit` and `accesskit_unix`, sharing Aera's zbus 5.12.
- **Proven end to end:** in a headless sway session with the AT-SPI bus enabled, Aera
  registers as an application with a frame, and every sidebar place and header
  control is a push button with its name, including the icon-only ones. The same
  tree is what Orca reads.
- The change now lives in Skaera's history, at `../skaera`.

## Stage 1 — Names and roles for every control (done)

What landed:

- Icon-only buttons are named: Back, Forward, Sort, Search, Menu, the window buttons
  (Close, Minimize, Maximize or Restore) and the dialogs' Close.
- Search says whether it's on; Sort and Menu whether their menu is open. AccessKit has
  no ToggleButton role: a Button with a toggled state is one.
- Settings' switches are Switches with their state; segmented choices ("Open items
  with", batch rename's) are a RadioGroup of RadioButtons; the archive formats are
  RadioButtons. The default sort order row is a button named with the order.
- The sidebar is a Navigation landmark ("Places"), its headings are Heading nodes,
  and each place says whether it's the one shown. Breadcrumbs are named buttons.
- Settings' and Shortcuts' page lists and sheet tabs, and the phone layout's Recent
  and Browse, are a TabList of Tabs with selected state.
- Skaera's test platform keeps the last tree it was sent
  (`VisualTestContext::a11y_nodes`, and `a11y_tree` for the whole tree), and a UI test checks that every Button, Tab,
  Switch, RadioButton and Heading has a name and that the states above are right.

Since then the sidebar is Skaera's `Sidebar`: a Navigation landmark ("Places"), a
list per section named by its heading, each place a list item. An unmounted drive
says "Not mounted" at phone width. Left for later: the window's own name.

The plan as written:

Every control is one of Skaera's widgets now, which carry their roles and names;
the plan was to give each a role and an accessible name:

- **Icon-only buttons get names:** Back, Forward, Sort, Menu (the ellipsis), Search,
  Eject, the phone layout's Back, and the window buttons (Close, Minimise, Maximise).
- **Roles from what the control is:** Button; ToggleButton for Search and the switches
  in Settings (with checked state); RadioButton for exclusive choices (archive
  format, folder colour, "Open items with"); the toggle groups as a RadioGroup.
- **Places:** the sidebar is a Navigation landmark holding a List; each place is a
  ListItem or Link, named and marked current where the pane in use is. Headings
  ("Folders", "Storage", "Drives", "Network") are Heading nodes. An unmounted drive
  says so in its description.
- **Header:** the location reads as a Link or Button named with the path. At phone
  width, Recent and Browse are a TabList, each a Tab with selected state.

## Stage 2 — The file view (mostly done)

Done: the grid and list, items named after their files, selection, and the
keyboard's item as the active descendant. Left: the descriptions below, and split
view's panes as named regions. The plan as written:


- **Container:** the grid is a Grid or ListBox (list view: a Table with column
  headers for Name, Size and Modified), named after the folder. Multi-selectable.
- **Items:** each tile or row is a ListItem/Cell named with the file name, and
  described with its kind ("Folder, 12 items", "JPEG image, 2.4 MB"). The cut, hidden
  and incoming states go in the description.
- **Selection** is the node's selected state. **Focus:** Aera tracks the focused item
  itself (the browser's `focus`), not with a focus handle per tile, so the container
  reports it as the active descendant. Every keyboard move then announces the item.
- **Virtualised list:** Skaera's views render only the visible items. Each item gets
  its position and the set size ("3 of 240"), so the count is right even though
  off-screen items have no node. Scrolled-out items must be hidden (#66730).
- **Activation:** Click and Default actions open or activate, and Focus moves focus,
  so a screen reader's "activate" works without a pointer.
- **Search results, Recent and split view** reuse the same item description. Recent's
  cards and rows add "in Pictures, opened today at 14:05". In split view each pane is
  a named region ("Left pane: Lisbon"), and the pane in use is marked.

## Stage 3 — Text fields (done)

The plan as written:


Aera's text fields are Skaera's shared `skaera::widgets::TextInput`, framed by
`src/fields.rs`; the work is in Skaera, for Skiff's fields too. It needs to become
a TextInput node: its value, caret and selection (via AccessKit text runs, as
upstream's own editor does), its label from the dialog or row ("Rename", "Find",
"Password"), and `protected` for the masked passphrase and password fields so Orca
never reads them.

## Stage 4 — Dialogs and menus (done)

Done through Skaera's widgets; Quick look's position ("4 of 30") is left. The plan
as written:


- **Dialogs** (Rename, Properties, Settings, the conflict, login and server-question
  dialogs, Empty Trash, Compress, Rename items): a Dialog node, modal, named by its
  title and described by its message. Focus moves into it and returns afterwards.
  Errors such as "already exists" are read as an alert.
- **Menus** are Skaera's `PopoverMenu` (native popup windows where they can open,
  each with its own tree): a Menu with MenuItems, radio items for sort order and
  the place you're in, a check item for Reverse order, each with its shortcut.
- **Quick look:** a Dialog naming the item, with its position ("4 of 30").

## Stage 5 — Announcements (partly done)

Job cards are announced as Skaera's toasts. The plan as written:


Operation progress and the short flash messages ("Moved 3 items to Pictures",
"Undone", "Connecting to …", "Disconnected") go in a polite live region. Progress
cards report as ProgressIndicators with their value. Errors use an assertive region.

## Stage 6 — Upstream gaps and testing

- **Fixes for the upstream gaps:**
  - Mark scrolled-out nodes hidden in prepaint (the fix proposed in #66730), in
    Skaera.
  - Give static text a Text interface only if testing shows a need. Aera's content is
    named items, which Orca reads through their names.
- **Automated tests:** the test platform keeps the AccessKit tree
  (`a11y_nodes`, added in stage 1); extend the UI test that walks it to the file
  view, dialogs and menus as they land.
- **Manual pass** with Orca and Accerciser on GNOME Wayland: browse, select,
  rename, copy and paste, Trash and undo, search, settings, split view, network login.
- **Switch-off:** keep `Application::inaccessible()` behind an environment variable,
  so a broken adapter can be turned off without a rebuild.

## Order and size

| Stage | What | State |
|---|---|---|
| 0 | Spike and the GPUI backport | done |
| 1 | Control names and roles | done |
| 2 | File view | mostly done |
| 3 | Text fields | done |
| 4 | Dialogs and menus | done |
| 5 | Announcements | partly done |
| 6 | Gap fixes, tests, Orca pass | to do |
