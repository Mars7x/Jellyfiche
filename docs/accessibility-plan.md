# Screen reader support

**Goal:** Aera is fully usable with Orca, GNOME's screen reader, on GNOME
Wayland. (Aera doesn't run on X11.) That means:

- every control has a name and a role (what kind of control it is);
- the file view reads as a list of named items, with their state;
- focus and selection are announced as they move;
- dialogs and menus read as dialogs and menus;
- progress is announced without taking the focus.

How it works: Skaera, Aera's UI toolkit, builds a tree of what's in the window
with AccessKit, a library for accessibility. AccessKit hands that tree to Orca
over AT-SPI, the Linux desktop's accessibility bus. `SKAERA_NO_A11Y=1` turns it
off, so a broken adapter can be switched off without a rebuild.

## Where things stand

| Stage | What | State |
| --- | --- | --- |
| 0 | AccessKit in the toolkit | Done |
| 1 | Names and roles for every control | Done |
| 2 | The file view | Mostly done |
| 3 | Text fields | Done |
| 4 | Dialogs and menus | Mostly done |
| 5 | Announcements | Partly done |
| 6 | Upstream gaps, tests and a pass with Orca | To do |

Almost every control in Aera is one of Skaera's widgets. Each widget carries
its own role, name and state, so most of this work lives in Skaera.
`../skaera/docs/widgets.md` says what each widget tells a screen reader.

## What's done

- **The toolkit (stage 0).** GPUI's AccessKit support (Zed's change #56065,
  with its fixes #57885 and #57954) was backported into what is now Skaera.
  In a headless sway session with the accessibility bus on, Aera shows up as an
  application, and every sidebar place and header button is a named button.
- **Controls (stage 1).**
  - Icon-only buttons are named: Back, Forward, Sort, Search, Menu, the window
    buttons (Close, Minimize, Maximize or Restore) and the dialogs' Close.
  - Search says whether it's on. Sort and Menu say whether their menu is open.
  - Settings' switches are switches with their state. Choices such as "Open
    items with" and the archive formats are radio buttons in a group.
  - The sidebar is a landmark named "Places". Each section is a list named by
    its heading, and each place is a list item that says whether it's shown.
    An unmounted drive says "Not mounted" at phone width.
  - The path's folders are named buttons.
  - Page lists in Settings and Keyboard shortcuts, sheet tabs, and the phone
    layout's Recent and Browse tabs are tab lists with the chosen tab marked.
- **The file view (stage 2).** It's Skaera's `GridView` (a grid named "Files",
  each item a cell named after its file, selected or not) or `ListView`. The
  view keeps the focus and reports the keyboard's item as its *active
  descendant*, so each move is announced.
- **Text fields (stage 3).** They're Skaera's `Entry` and `PasswordEntry`,
  named ("Name" in Rename). They give a screen reader their text, caret and
  selection, so Orca follows the caret, reads by character and word, and
  announces what's selected. A password field gives dots instead of its text.
- **Dialogs and menus (stage 4).** Dialogs are Skaera's `Dialog`,
  `AlertDialog`, `PreferencesDialog`, `AboutDialog` and `ShortcutsDialog`, each
  a modal dialog named by its title. Menus are Skaera's `PopoverMenu`, with
  check and radio items, and each item's shortcut.
- **Announcements (stage 5).** A job's card is one of Skaera's toasts. It's
  announced when it appears, without taking the focus.
- **Tests.** Skaera's test platform keeps the last tree it was sent
  (`VisualTestContext::a11y_nodes`, and `a11y_tree` for the whole tree). A UI
  test checks that every button, tab, switch, radio button and heading has a
  name, and that their states are right.

## What's left

- **Item descriptions.** Each item should say its kind and size, such as
  "Folder, 12 items" or "JPEG image, 2.4 MB", and whether it's cut, hidden or
  still coming in. Recent's items should add where and when, such as "in
  Pictures, opened today at 14:05".
- **Position in the list.** Each item should give its position and the total
  ("3 of 240"), since only the items on screen exist in the tree.
- **Split view.** Each pane should be a named region ("Left pane: Lisbon"),
  with the pane in use marked.
- **The window's own name.**
- **Quick look** should say its position ("4 of 30").
- **Short messages** such as "Undone" or "Connecting to …" should be read out
  politely (a *live region*), and errors at once. Progress cards should report
  their value as progress bars.
- **Upstream gaps.** These come from Zed's issues when this work began and
  haven't been checked since:
  - Items scrolled out of view still report as visible (zed#66730). The fix is
    to mark them hidden while laying out, in Skaera.
  - Plain text has no AT-SPI text interface, so Orca's "say all" skips it
    (zed#67305). Aera's content is named items, which Orca reads by name, so
    this only needs fixing if testing shows it matters.
- **Tests.** Extend the UI test that walks the tree to the file view, dialogs
  and menus.
- **A pass with Orca** and Accerciser (a tool that shows the tree) on GNOME
  Wayland: browse, select, rename, copy and paste, Trash and undo, search,
  Settings, split view and a network login.

## For developers

An element shows up in the tree when it has an id and a role, for example
`div().id(..).role(Role::Button)`. Its other properties come from
`write_a11y_info`, and actions come back through `on_a11y_action`. `on_click`
registers the Click action by itself. The tree is built in each frame's
prepaint, keyed by each element's global id, and only what changed is sent on.
