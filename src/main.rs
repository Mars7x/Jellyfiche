mod commands;
mod design;
mod fields;
mod file_clipboard;
mod file_types;
mod focus;
mod jobs;
mod media;
mod motion;
mod network;
mod picker;
mod places;
mod platform;
mod progress;
mod quick;
mod recent;
mod shortcuts;
mod view;
use catalog::Entry;
use fields::TextInput;
use jellyfiche_core::navigation::{History, Location as HistoryLocation, Navigation, Visit};
use jellyfiche_core::selection::{ItemIdentity, Selection};
use jellyfiche_core::volumes as drives;
use jellyfiche_core::{
    archive, batch_rename, catalog, extract, folder_preview, leftovers, names, operations, outside,
    preferences, properties, search, sorting, trash, undo, watch,
};
use jobs::{Jobs, ResultMsg};
use names::label;
use skaera::widgets::motion::{ENTER, EXIT, Presence, SNAP};
use skaera::{prelude::*, *};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};
thread_local! {
    /// Set while the second pane of a split view is made: the window's own
    /// hooks (closing, size) stay with the first.
    static BUILDING_PANE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[derive(Clone)]
struct ViewRestore {
    focus: Option<OsString>,
    offset: Point<Pixels>,
    recent_over_list: bool,
    /// The files that were in view, for a swipe back to uncover.
    page: Option<std::rc::Rc<DepartingDirectory>>,
}
/// What the view is browsing: the folder, its history, and how it's shown.
#[derive(Clone)]
struct Browsing {
    path: PathBuf,
    history: History<ViewRestore>,
    restore_offset: Option<Point<Pixels>>,
    hidden: bool,
    list: bool,
    sort: sorting::Sort,
    reversed: bool,
    query: String,
    selected: Selection<OsString>,
    focus: Option<OsString>,
    focus_position: usize,
    select_after_removal: bool,
    automatic_selection: Option<(OsString, u64)>,
    /// Keyboard navigation reached this folder: once it lists, the focused
    /// item is selected, so the highlight comes with the focus ring.
    select_focus_on_load: bool,
    /// Items a job brought in (pasted, dropped or restored), selected
    /// together once the listing that holds them arrives.
    select_on_load: Vec<OsString>,
    /// Scroll the focused item into view once the listing arrives.
    reveal_on_load: bool,
    /// Bring the focused item to the middle of the view once the listing
    /// arrives, at once: where Open item location lands.
    center_on_load: bool,
    anchor: Option<OsString>,
    scroll: UniformListScrollHandle,
    /// Recent shows instead of the folder, which stays the place browsed.
    recent: bool,
}
impl Browsing {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            history: History::default(),
            restore_offset: None,
            hidden: false,
            list: false,
            sort: sorting::Sort::Name,
            reversed: false,
            query: String::new(),
            selected: Selection::default(),
            focus: None,
            focus_position: 0,
            select_after_removal: false,
            automatic_selection: None,
            select_focus_on_load: false,
            select_on_load: Vec::new(),
            reveal_on_load: false,
            center_on_load: false,
            anchor: None,
            scroll: Default::default(),
            recent: false,
        }
    }

    fn visit(
        &mut self,
        recent_over_list: bool,
        page: Option<std::rc::Rc<DepartingDirectory>>,
    ) -> Visit<ViewRestore> {
        Visit {
            location: HistoryLocation {
                path: self.path.clone(),
                recent: self.recent,
            },
            restore: ViewRestore {
                focus: self.focus.clone(),
                recent_over_list,
                page,
                offset: self
                    .restore_offset
                    .take()
                    .unwrap_or_else(|| self.scroll.0.borrow().base_handle.offset_now()),
            },
        }
    }
}
#[derive(Clone)]
enum Cmd {
    Settings,
    Compress(Arc<[(OsString, u64)]>),
    ArchiveFormat(archive::Format),
    ToggleExtensions,
    ToggleThumbnails,
    /// Shows or hides a standard sidebar folder, by `places::STANDARD` index.
    TogglePlace(usize),
    /// Open items with a double click (true) or a single click.
    SetDoubleClick(bool),
    ToggleTapPreview,
    ToggleClickPreview,
    Extract(PathBuf, u64),
    Drive(String),
    DropFiles(DragFiles, Entry),
    ImportFiles(Vec<PathBuf>, Option<Entry>),
    OpenMatch(search::Hit),
    MinimizeWindow,
    MaximizeWindow,
    CloseWindow,
    ShowTrash,
    TrashItems(Option<Arc<[(OsString, u64)]>>),
    RestoreItems(Option<Arc<[(OsString, u64)]>>),
    Rename(Entry),
    /// Stops the running job with this id.
    CancelOperation(u64),
    /// Shows the failure at the window's foot in full, or what was left out.
    NoticeDetails,
    /// Answers what the job with this id asked ([`Surface::Skip`]).
    Answer(u64, progress::Answer),
    /// Tries what was left out again.
    RetrySkipped(Arc<[progress::Skipped]>),
    Launch(Entry, bool),
    Go(PathBuf),
    Back,
    Forward,
    Up,
    Location,
    Search,
    SortMenu,
    Sort(sorting::Sort),
    ReverseSort,
    /// The default sort order: `None` is Automatic.
    SetDefaultSort(Option<preferences::SortOrder>),
    /// Opens the default sort order menu under its button.
    DefaultSortMenu,
    /// Shows a page of Settings.
    SettingsPage(view::SettingsPage),
    AboutPage(Option<view::AboutPage>),
    /// At phone width: shows Browse's list of places.
    BrowseRoot,
    /// At phone width: the Browse tab, back from Recent to the folder, or
    /// from a folder to the list of places.
    BrowseTab,
    /// At phone width: opens a place from Browse's list.
    BrowseOpen(Box<Cmd>),
    /// Clears the sort orders chosen for single folders.
    ClearFolderOrders,
    Hidden,
    View,
    /// Begins selection mode with this item picked, from its menu.
    Select(Entry),
    /// Leaves selection mode, letting go of what's picked.
    FinishSelection,
    /// Closes the window once every file operation has finished.
    CloseWhenDone,
    /// Stops every file operation, then closes the window.
    StopAndClose,
    /// Picks every item in the folder.
    SelectAll,
    /// Closes the view: the tab, the second pane, or the window (Ctrl+W).
    CloseView,
    Menu,
    Inspect(Entry),
    /// Properties of a place in the sidebar.
    InspectPlace(PathBuf),
    Activate(Entry),
    Toggle(Entry),
    Range(Entry),
    Close,
    Apply,
    NewFolder,
    NewFile,
    Copy(Option<Entry>),
    Cut(Option<Entry>),
    Paste,
    Undo,
    Redo,
    /// Renaming several items: with a pattern rather than find and replace.
    BatchMode(bool),
    BatchOrder(batch_rename::Order),
    /// Puts a pattern piece, such as the number, at the pattern's cursor.
    BatchInsert(&'static str),
    /// Connects to a network address, with a login and an answer to the
    /// server's question where given.
    ConnectTo(String, Option<network::Login>, Option<network::Choice>),
    /// Disconnects a network location, or unmounts a phone or camera.
    Disconnect(String),
    /// Opens a phone or camera, mounting it first if it isn't.
    OpenDevice(String),
    /// Puts text, such as a network address, on the clipboard.
    CopyText(String),
    /// The text chosen in the quick view.
    CopyChosen,
    /// Shows a second folder beside the first, or closes it.
    SplitView,
    /// Opens Home in a tab of its own.
    NewTab,
    /// Opens a folder in a tab behind the one shown.
    OpenTab(PathBuf),
    /// Shows the tab of this number.
    ShowTab(u64),
    /// Shows the tab after the one shown (1), or before it (-1).
    StepTab(isize),
    /// Keeps a folder out of Recent (true), or lets it back in.
    HideFromRecent(PathBuf, bool),
    /// Asks for folders to add to one of Settings's lists.
    AddFolders(view::FolderKind),
    /// Shows the files opened recently.
    ShowRecent,
    /// Turns GNOME's file history on or off.
    FileHistory(bool),
    ToggleSearch,
    EmptyTrash,
    ConfirmEmpty(Arc<trash::EmptyPlan>),
    RunProgram(PathBuf, Arc<std::fs::File>),
    MountImage(PathBuf),
    /// Carries out a transfer that waited on a name clash, with the choice made.
    Resolve(Arc<Transfer>, operations::Conflict),
    /// Unmounts the drive holding this volume.
    Eject(String),
    OpenTerminal(PathBuf),
    Shortcuts,
    About,
    Pin(Vec<PathBuf>),
    Unpin(PathBuf),
    /// Grid zoom: steps up (positive) or down; 0 resets to 100%.
    Zoom(i32),
    QuickLook(Entry),
    /// Quick look at what a link leads to, or if there's no view of that, the
    /// other.
    QuickLink(Entry, Box<Cmd>),
    /// Quick look at the previous (negative) or next item.
    QuickStep(i32),
    /// A swipe has turned to another file.
    QuickTurn(i32),
    /// Saves what was edited in the quick view.
    QuickSave {
        copy: bool,
    },
    /// Opens the quick view's file in its app.
    QuickOpen(Entry),
    /// Opens the folder holding this item and selects it there.
    OpenLocation(PathBuf, u64),
    /// Moves these items, by full path and inode, to Trash.
    TrashPaths(Arc<[(PathBuf, u64)]>),
}
#[derive(Clone)]
enum Surface {
    Settings,
    Compress(Arc<[(OsString, u64)]>, archive::Format),
    Rename(Entry),
    /// Renames the chosen items together; its state is `Browser::batch`.
    BatchRename,
    Inspect(Entry),
    /// Properties of several items chosen together.
    InspectMany(Vec<Entry>),
    Location,
    Search,
    NewFolder,
    NewFile,
    Notice(String),
    /// Closing while a file operation runs: stop it, close once it's done,
    /// or keep the window.
    CloseBusy,
    EmptyTrash(Arc<trash::EmptyPlan>),
    Program(PathBuf, Arc<std::fs::File>),
    Image(PathBuf),
    /// Names in the destination that a transfer would clash with.
    Conflict(Arc<Transfer>, Arc<[OsString]>),
    /// An item that the job with this id couldn't take: whether to leave it
    /// out. Its tick is `Browser::skip_alike`.
    Skip(u64, progress::Problem),
    /// What a job left out.
    Skipped(Arc<[progress::Skipped]>),
    /// Asks for the passphrase of this encrypted volume.
    Unlock(String),
    /// The password for an encrypted archive, at this path and inode, to
    /// extract it.
    ArchivePassword(PathBuf, u64),
    /// Asks who is connecting to a server; its state is `Browser::login`.
    Login,
    /// A server's question, such as whether to trust an unknown host:
    /// the address, the login given, the question and its choices.
    Question(String, Option<network::Login>, String, Arc<[String]>),
    Shortcuts,
    About,
    /// A large preview of one item; the arrow keys step through the folder.
    QuickLook(Entry),
}
impl Surface {
    /// Whether it's drawn over the window as a dialog, rather than in the
    /// header.
    fn is_dialog(&self) -> bool {
        !matches!(self, Self::Search | Self::Location)
    }
}
/// What a menu is of.
#[derive(Clone)]
enum MenuOf {
    Sort,
    Main,
    /// An item of the folder, with those it acts on, or the folder itself.
    Context(Option<Entry>, Arc<[(OsString, u64)]>),
    /// A place, a search result or one of Recent's items.
    Choices,
}
/// Where a menu opens.
#[derive(Clone, Copy)]
enum MenuAt {
    Point(Point<Pixels>),
    /// By the item a finger is held on, which is lifted while it's open.
    Item(Bounds<Pixels>),
    /// From the button of this id.
    Button(&'static str),
}
/// The menu in the window, over whatever else is open: a search goes on
/// under it. Kept once closed, for it to fade out as it was.
struct OpenMenu {
    of: MenuOf,
    at: MenuAt,
    rows: Vec<(design::ChoiceLabel, Cmd)>,
    open: bool,
}
/// One side of a conflict, as the dialog shows it: its icon, size and when
/// it was changed, and whether it's the newer.
#[derive(Clone)]
struct ConflictFile {
    icon: &'static str,
    size: String,
    modified: String,
    newer: bool,
}
impl ConflictFile {
    /// The two sides of the first name `names` clash on: the item already
    /// in `dest`, and the one of `sources` coming in.
    fn pair(sources: &[PathBuf], dest: &Path, names: &[OsString]) -> Option<[ConflictFile; 2]> {
        let name = names.first()?;
        let incoming = sources
            .iter()
            .find(|p| p.file_name() == Some(name.as_os_str()))?;
        let existing = dest.join(name);
        let facts = |path: &Path| {
            let meta = std::fs::symlink_metadata(path).ok()?;
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            Some((meta.is_dir(), meta.len(), modified))
        };
        let (there, coming) = (facts(&existing)?, facts(incoming)?);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let entry = |directory: bool| Entry {
            name: name.clone(),
            version: None,
            inode: 0,
            directory,
            link: false,
        };
        let side = |(directory, size, modified): (bool, u64, i64), newer: bool| ConflictFile {
            icon: view::kind(&entry(directory)),
            size: if directory {
                "Folder".into()
            } else {
                properties::human_size(size)
            },
            modified: properties::short_date(modified, now),
            newer,
        };
        Some([
            side(there, there.2 > coming.2),
            side(coming, coming.2 > there.2),
        ])
    }
}
/// A dialog as it's drawn: kept while it fades out.
#[derive(Clone)]
struct ShownDialog {
    surface: Surface,
    field: Option<Entity<TextInput>>,
    serial: usize,
}
/// A folder's listing as kept ([`Browser::listings_kept`]): in the order it
/// was sorted in, with hidden files shown or not.
struct KeptListing {
    sort: crate::sorting::Sort,
    reversed: bool,
    hidden: bool,
    entries: Vec<Entry>,
}

/// An iPhone app's folder as GNOME's Files shows it: the app's name, and
/// its icon once read.
#[derive(Clone)]
struct AppFolder {
    name: String,
    /// Its icon shrunk to the pixels it fills on a grid tile and on a list
    /// row: Skaera samples a picture without mipmaps, so the phone's
    /// 204-pixel icon drawn at a tenth of that came out jagged and soft.
    icon: Option<Arc<RenderImage>>,
    small: Option<Arc<RenderImage>>,
}

#[derive(Clone)]
struct Thumbnail {
    /// The type's icon it was shown as until it came, fading out over it by
    /// itself: the window isn't drawn again for each step.
    cover: motion::Track,
    original: Arc<RenderImage>,
    tile: Arc<RenderImage>,
    miniature: Arc<RenderImage>,
    /// Renditions at the sharp size, for large tiles.
    sharp: bool,
    bytes: usize,
}
/// Pictures come in together, this often and at most this many: the window is
/// drawn for each lot, and one by one they had it drawn every frame.
const PICTURES_EVERY: std::time::Duration = std::time::Duration::from_millis(50);
const PICTURES_AT_ONCE: usize = 24;
/// The pictures that come in during `pause`, which ends early for as many as
/// go together, or for anything else: that never waits.
async fn more_pictures(
    rx: &async_channel::Receiver<(u64, ResultMsg)>,
    pause: impl Future<Output = ()>,
) -> Vec<(u64, ResultMsg)> {
    let mut came = Vec::new();
    let coming = async {
        while came.len() < PICTURES_AT_ONCE {
            match rx.recv().await {
                Ok(next) => came.push(next),
                Err(_) => break,
            }
            if came.last().is_some_and(|(_, msg)| !msg.is_picture()) {
                break;
            }
        }
    };
    futures_lite::future::or(coming, pause).await;
    came
}
impl Thumbnail {
    fn upload(p: jobs::Pictures) -> Self {
        let image = |b| Arc::new(RenderImage::new([image::Frame::new(b)]));
        Self {
            cover: motion::Track::new(motion::HIGHLIGHT_SECONDS, motion::HIGHLIGHT_SECONDS, 0.),
            bytes: p.original.as_raw().len() + p.tile.as_raw().len() + p.miniature.as_raw().len(),
            original: image(p.original),
            tile: image(p.tile),
            miniature: image(p.miniature),
            sharp: p.sharp,
        }
    }
    /// Has it fade in, from now.
    fn fade_in(&mut self) {
        let seconds = motion::HIGHLIGHT_SECONDS;
        self.cover = motion::Track::new(seconds, seconds, 1.);
        self.cover.set(false, true);
    }
    /// What still covers it as it fades in, if it does.
    fn covered(&self) -> Option<motion::Phase> {
        let (t, fading) = self.cover.sample();
        fading.then(|| motion::Phase::new(t, true).along(self.cover))
    }
    fn release(self, cx: &mut App) {
        for image in [self.original, self.tile, self.miniature] {
            cx.drop_image(image, None);
        }
    }
}
/// A folder tray changing contents, as its preview refreshes: what it
/// showed before and when, so it eases to the new contents.
#[derive(Clone, Debug)]
pub struct TrayChange {
    pub from: Vec<OsString>,
    pub start: std::time::Instant,
}
impl TrayChange {
    /// How far through its change the tray is, eased, and whether it's
    /// still moving.
    pub fn progress(&self) -> (f32, bool) {
        let t = (motion::elapsed(self.start).as_secs_f32() / motion::MOVE_SECONDS).min(1.);
        (motion::ease(t), t < 1.)
    }
}
/// What a folder's preview was listed for: hidden files shown or not, and
/// the order the folder is sorted by, whose first items it shows. A preview
/// made for another lists again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderBasis {
    pub hidden: bool,
    pub order: preferences::SortOrder,
}
#[derive(Clone)]
enum Preview {
    /// Decoding, with the bytes reserved for its result.
    Pending(usize),
    /// A folder's first contents, when they were listed, what they were
    /// listed for, and what its tray showed before, if this replaced other
    /// contents.
    Folder(
        Vec<Entry>,
        std::time::Instant,
        FolderBasis,
        Option<TrayChange>,
    ),
    Image(Thumbnail),
    Failed(String),
}
impl Preview {
    /// A preview being decoded, reserving the most its result can take: a
    /// sharp one's tile and miniature are four times the pixels.
    fn pending(sharp: bool) -> Self {
        Self::Pending(jobs::picture_bytes(sharp))
    }
    fn reserved_bytes(&self) -> usize {
        match self {
            Self::Image(image) => image.bytes,
            Self::Pending(bytes) => *bytes,
            _ => 0,
        }
    }
}
#[cfg(test)]
mod preview_tests {
    #[test]
    fn a_sharp_preview_reserves_its_larger_size() {
        use super::{Preview, jobs::picture_bytes};
        assert_eq!(
            Preview::pending(false).reserved_bytes(),
            picture_bytes(false)
        );
        assert_eq!(Preview::pending(true).reserved_bytes(), picture_bytes(true));
        assert!(picture_bytes(true) > picture_bytes(false));
    }
}
/// One folder in the location bar: its name, an icon for a place such as
/// home or a drive, and where a click goes.
pub(crate) struct Crumb {
    pub(crate) label: String,
    pub(crate) icon: Option<&'static str>,
    pub(crate) path: PathBuf,
}
#[derive(Clone)]
struct DepartingDirectory {
    /// The folder it shows.
    path: PathBuf,
    entries: Vec<Entry>,
    previews: HashMap<OsString, Preview>,
    cols: usize,
    list: bool,
    /// What it's sorted by, and whether reversed.
    order: (crate::sorting::Sort, bool),
    /// Each item's size and date, as a list's cells say them.
    cells: Vec<(String, String)>,
    width: f32,
    top: f32,
    /// How far down it was scrolled.
    depth: f32,
    selected: std::collections::HashSet<OsString>,
    /// What it says with no items to show; None if it was still being listed.
    nothing: Option<Nothing>,
}
/// What a folder with nothing to show says instead.
#[derive(Clone)]
struct Nothing {
    title: String,
    icon: &'static str,
    description: String,
}
struct Resident {
    preview: Preview,
    version: catalog::Version,
    touched: u64,
}
/// A search set aside while a dialog opened from it is open.
struct SavedSearch {
    path: PathBuf,
    text: String,
    recursive: bool,
    hits: Vec<search::Hit>,
    status: String,
    /// The result the keyboard was on.
    index: Option<usize>,
    /// The focus was in the search field, not on the results.
    typing: bool,
    /// The results chosen, and whether by ticking them.
    selected: Vec<(PathBuf, u64)>,
    select: bool,
}
impl SavedSearch {
    /// Quick look's entry for result `index`, named by its relative path.
    fn entry(&self, index: usize) -> Option<Entry> {
        let hit = self.hits.get(index)?;
        Some(Entry {
            name: hit.path.clone().into_os_string(),
            inode: hit.inode,
            directory: hit.directory,
            link: hit.link,
            version: None,
        })
    }
}
/// How long a finished job's message stays at the window's foot.
const NOTICE_STAY: std::time::Duration = std::time::Duration::from_secs(4);
/// How long a file gone on to in quick look is there before Recent has it.
const LOOKED: std::time::Duration = std::time::Duration::from_secs(1);
/// A list row's identity: name, inode and change version.
type RowKey = (OsString, u64, Option<catalog::Version>);
/// A copy or move waiting to run, kept while Jellyfiche asks about name clashes.
#[derive(Clone)]
enum Transfer {
    Paste(file_clipboard::Files, PathBuf),
    Drop(DragFiles, Entry),
    Import(Vec<PathBuf>, PathBuf, Option<u64>),
}
impl Transfer {
    /// The items and where they go, to look for clashes before starting.
    fn sources(&self) -> (Vec<PathBuf>, PathBuf) {
        match self {
            Self::Paste(files, dest) => (
                files.items.iter().map(|(p, _)| p.clone()).collect(),
                dest.clone(),
            ),
            Self::Drop(drag, target) => (
                drag.sources
                    .iter()
                    .map(|(n, _)| drag.parent.join(n))
                    .collect(),
                drag.parent.join(&target.name),
            ),
            Self::Import(paths, dest, _) => (paths.clone(), dest.clone()),
        }
    }
}
/// The login a server asked for: its address, and who is connecting.
struct LoginForm {
    uri: String,
    user: Entity<TextInput>,
    password: Entity<TextInput>,
    /// The last login given was refused.
    refused: bool,
}
/// A rename of several items: the items as the folder shows them, the
/// way chosen, and each way's fields.
struct BatchRename {
    items: Vec<batch_rename::Item>,
    /// Whether when they were modified has been read.
    dated: bool,
    pattern: bool,
    order: batch_rename::Order,
    find: Entity<TextInput>,
    with: Entity<TextInput>,
    template: Entity<TextInput>,
    _watch: [skaera::Subscription; 3],
}
impl BatchRename {
    /// The new names are made of dates that haven't been read yet.
    fn awaits_dates(&self, cx: &App) -> bool {
        let modified = matches!(self.order, batch_rename::Order::Modified);
        let dates = || self.template.read(cx).text().contains(batch_rename::DATE);
        !self.dated && self.pattern && (modified || dates())
    }
    fn rule(&self, cx: &App) -> batch_rename::Rule {
        let text = |f: &Entity<TextInput>| f.read(cx).text().to_string();
        if self.pattern {
            batch_rename::Rule::Pattern {
                pattern: text(&self.template),
                order: self.order,
            }
        } else {
            batch_rename::Rule::Replace {
                find: text(&self.find),
                with: text(&self.with),
            }
        }
    }
    /// The field Enter applies from and focus starts in.
    fn primary(&self) -> &Entity<TextInput> {
        if self.pattern {
            &self.template
        } else {
            &self.find
        }
    }
}
#[derive(Clone)]
struct DragFiles {
    /// Moves, as GNOME does, unless Ctrl asks for a copy; across drives it
    /// copies unless Shift forces the move.
    moving: bool,
    forced: bool,
    epoch: u64,
    parent: PathBuf,
    sources: Arc<[(OsString, u64)]>,
    /// The names among those, to be looked up as each tile is drawn.
    names: Arc<std::collections::HashSet<OsString>>,
}
impl DragFiles {
    fn names(sources: &[(OsString, u64)]) -> Arc<std::collections::HashSet<OsString>> {
        Arc::new(sources.iter().map(|(name, _)| name.clone()).collect())
    }
    /// Every item, by full path.
    fn paths(&self) -> Vec<PathBuf> {
        self.sources
            .iter()
            .map(|(name, _)| self.parent.join(name))
            .collect()
    }
    /// Whether every item is directly in `parent`, as a folder's own are; a
    /// drop onto one of its folders then moves them within it by name.
    /// Search results in subfolders, or Recent's from several folders, are
    /// named by their paths under it and go as a paste does.
    fn all_in_parent(&self) -> bool {
        self.sources
            .iter()
            .all(|(name, _)| Path::new(name).components().count() == 1)
    }
}
struct DragReturn {
    entry: Entry,
    native: bool,
    origin: Point<Pixels>,
    size: Size<Pixels>,
    drag_size: Size<Pixels>,
    name: OsString,
    from: Point<Pixels>,
    start: std::time::Instant,
    /// Up to two more of the items dragged, drawn behind it, and how many
    /// go in all.
    stack: Vec<Entry>,
    count: usize,
    /// Where those others' tiles were, to fly from into the stack.
    gather: Vec<Option<Bounds<Pixels>>>,
    /// Their pictures, kept: a folder the drag opens doesn't list them.
    previews: HashMap<OsString, Preview>,
}
/// A drop flying into the folder that took it: the stack as it was let go,
/// the folder's frame, and when.
struct Landing {
    entry: Entry,
    stack: Vec<Entry>,
    count: usize,
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    start: std::time::Instant,
    /// Their pictures, kept: moved out, they leave the folder's listing.
    previews: HashMap<OsString, Preview>,
}
struct DragBadge {
    offset: Point<Pixels>,
    owner: WeakEntity<Browser>,
    entry: Entry,
}

/// A rubber band being drawn over the file view (Skaera's), from its press
/// until the button's let go: what was chosen when it began, which it
/// replaces or (in selection mode, or with Ctrl or Shift) adds to.
struct BandStart {
    original: Selection<OsString>,
    /// Over search results, what they chose before it, by path.
    original_results: Selection<PathBuf>,
}
struct Reflow {
    start: std::time::Instant,
    positions: HashMap<OsString, (u64, usize)>,
    cols: usize,
    list: bool,
}
/// A running file operation and what its progress card shows.
pub(crate) struct Job {
    pub(crate) id: u64,
    /// "Copying 3 items to Projects".
    pub(crate) title: String,
    pub(crate) progress: progress::Shared,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// Shown once it has run past a moment, so quick jobs don't flash.
    pub(crate) visible: bool,
    /// What it acts on, drawn small on its card.
    pub(crate) subject: Option<Subject>,
}
/// The item a job acts on, with its picture kept: it may leave the folder.
#[derive(Clone)]
pub(crate) struct Subject {
    pub(crate) entry: Entry,
    pub(crate) previews: HashMap<OsString, Preview>,
}
/// More to the message in the corner, when it reports a job: what it acted
/// on, whether it can be undone, and, failed, the error in full.
#[derive(Clone, Default)]
pub(crate) struct NoticeExtra {
    pub(crate) subject: Option<Subject>,
    pub(crate) undo: bool,
    pub(crate) error: Option<String>,
    /// What it left out, as the person said to.
    pub(crate) skipped: Option<Arc<[progress::Skipped]>>,
}
struct Browser {
    /// Ticked: leave out every item with the same problem too.
    skip_alike: bool,
    undo_history: undo::History,
    /// The menu open, or fading out.
    menu: Option<OpenMenu>,
    reflow: Option<Reflow>,
    /// The grid's lane pitch as last drawn, for a reflow when columns change.
    skip_remove_once: bool,
    /// The file view's overlay scrollbar, and what it was drawn for (the
    /// folder, results or not, list or not): a new one starts afresh. The
    /// folder, not its listing: a rescan lists it again, and a bar made
    /// afresh each time faded out under a scroll in progress.
    file_bar: skaera::widgets::ScrollBar,
    scrollbar_context: Option<(PathBuf, bool, bool)>,
    drag_files: Option<DragFiles>,
    /// Split view: the second pane, beside this one, and whether it is the
    /// one in use (the sidebar acts on it). Only the first pane has these.
    pane: Option<Entity<Browser>>,
    pane_active: bool,
    /// The key on its way was the second pane's, which left it.
    pane_keyed: bool,
    /// Where the second pane is, for drops over it.
    pane_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// In the second pane: the first, and the width it gives this one.
    pane_owner: Option<WeakEntity<Browser>>,
    assigned_width: Option<f32>,
    /// How much smaller tiles are drawn, for two to fit across.
    tile_fit: f32,
    drag_visual: Option<DragReturn>,
    drag_generation: u64,
    returning_drag: Option<DragReturn>,
    frame_bounds: std::rc::Rc<std::cell::RefCell<HashMap<OsString, Bounds<Pixels>>>>,
    hovered: Option<OsString>,
    /// Whether an item drawn this frame is under the pointer
    /// (`pointer_over`): none, and `hovered` is let go.
    pointer_on_item: Rc<std::cell::Cell<bool>>,
    /// Whether the files have the focus, as last drawn: not a button.
    files_focused: bool,
    /// What the pill at the page's foot is about (`told_entry`), and where
    /// it was drawn.
    told: Option<Entry>,
    told_at: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// A drag of Jellyfiche's own files is over the places list, where a drop pins.
    drop_on_places: bool,
    /// The place in the sidebar the drag is over, the folder it is (Trash
    /// and Recent aren't) and where it's drawn.
    drag_place: Option<(ElementId, Option<PathBuf>, Bounds<Pixels>)>,
    /// The drag has a folder the sidebar could pin.
    drag_pins: bool,
    /// The rename of several items being set up.
    batch: Option<BatchRename>,
    /// Network locations mounted now, and the `gio` that mounts them.
    shares: Vec<network::Share>,
    /// Phones and cameras plugged in now, mounted or not.
    devices: Vec<network::Device>,
    /// Hears of them coming and going, for as long as the window's open.
    device_watch: Option<network::DeviceWatch>,
    gio: Option<String>,
    /// The login a server asked for.
    login: Option<LoginForm>,
    /// Jellyfiche draws its native drag over its own window, the compositor's icon
    /// hidden, so a drop or cancel there eases back from what is on screen.
    drag_card_shown: bool,
    trash_animation_path: Option<PathBuf>,
    removing: Option<(
        u64,
        Vec<Entry>,
        motion::Removal,
        std::collections::HashSet<OsString>,
    )>,
    band: Option<BandStart>,
    details: Option<Result<properties::Details, String>>,
    details_task: Option<Task<()>>,
    /// The folder size Properties is counting, and the count's lifetime:
    /// dropping `size_token` stops it.
    folder_size: Option<properties::Measured>,
    size_token: Option<Arc<()>>,
    size_task: Option<Task<()>>,
    search_worker: search::Search,
    search_match_cache: names::MatchCache,
    result_scroll: UniformListScrollHandle,
    result_index: Option<usize>,
    /// The current result was clicked, not reached by key, so it isn't highlighted.
    result_clicked: bool,
    /// Search results chosen together (Ctrl+A), by path and inode.
    search_selected: Selection<PathBuf>,
    drives: Vec<drives::Volume>,
    _drive_monitor: Task<()>,
    search_task: Option<Task<()>>,
    search_hits: Vec<search::Hit>,
    /// Whether GNOME keeps a file history; `None` where there's no such
    /// setting. Recent is left out of the sidebar while it's off.
    file_history: Option<bool>,
    /// What Recent shows, newest first, and whether it's still being read.
    recent_items: Vec<recent::Item>,
    recent_loading: bool,
    recent_load_generation: u64,
    recent_watch_generation: u64,
    /// It's to be read again once quick look has closed.
    recent_stale: bool,
    /// The Recent item the keyboard is on, where each was drawn, and the
    /// page's scroll, to keep that item in view.
    recent_focus: Option<usize>,
    recent_bounds: std::rc::Rc<std::cell::RefCell<HashMap<usize, Bounds<Pixels>>>>,
    /// The drop target a drag is resting on, which opens once it has rested
    /// there `SPRING_DELAY`, which rest this is, and since when.
    spring: Option<(view::SpringTarget, u64, std::time::Instant)>,
    /// The folders a drag is over, has left and has dropped into, as they
    /// open, ring and take it.
    drop_target: view::DropTarget,
    /// Dropped items flying into the folder that took them.
    landing: Option<Landing>,
    /// Where the drag's stack was last drawn, for a drop to fly on from.
    drag_card_drawn: std::cell::Cell<Option<Bounds<Pixels>>>,
    spring_rests: u64,
    /// Recent's chosen items, by path and inode: Ctrl+click and Shift+click
    /// choose several, to drag together.
    recent_selected: Selection<PathBuf>,
    /// Where Recent's list starts down its page, as last drawn.
    recent_rows_top: std::rc::Rc<std::cell::Cell<Option<f32>>>,
    /// What Recent's views know of their rows, in the page that scrolls as
    /// a whole: which are built, and how tall the rest stand.
    recent_lazy: skaera::widgets::LazyRows,
    /// Recent's items built this frame, whose pictures are kept.
    recent_built: Vec<OsString>,
    recent_scroll: view::Scroll,
    /// The shared history file Recent reads and Jellyfiche writes, the Flatpak
    /// apps' histories read alongside it, and Downloads, whose recent
    /// arrivals join them; all set at launch.
    recent_file: Option<PathBuf>,
    recent_sandboxes: Vec<PathBuf>,
    recent_downloads: Option<PathBuf>,
    /// Watching Recent's sources while it shows, to keep it up to date.
    recent_watch: Option<jellyfiche_core::folder_watch::Watch>,
    search_status: String,
    search_text: String,
    search_recursive: bool,
    show_extensions: bool,
    preferences: preferences::Preferences,
    /// As they were last read or saved: what's been changed since is saved.
    /// Kept by the saves themselves, each going on from the one before it.
    saved_preferences: Arc<std::sync::Mutex<preferences::Preferences>>,
    settings_path: Option<PathBuf>,
    ui_font: SharedString,
    jobs: Jobs,
    watches: watch::Watches,
    watch_id: u64,
    epoch: u64,
    /// Previews' generation (`Jobs::new_previews`): a folder's previews
    /// come back under it, scanned again or not.
    preview_epoch: u64,
    here: Browsing,
    /// The folders open beside it, and where it is among them.
    tabs: view::FolderTabs,
    entries: Vec<Entry>,
    order: Vec<usize>,
    status: String,
    previews: HashMap<OsString, Preview>,
    invalidate_on_done: bool,
    preview_dir: PathBuf,
    /// Whether the folder shown is on a GVfs mount (a phone, a camera, a
    /// network share), where raw photos get no preview and no sharp
    /// version is made (`tiles::request_preview`): GVfs fetches a whole file
    /// to read any of it, one at a time. Fetches there go two at a time,
    /// and only on a cache miss (`jellyfiche_core::media`).
    on_gvfs: bool,
    /// On an iPhone's "Documents", each app's folder by its bundle id: the
    /// app's name and icon, shown in its place (as GNOME's Files does).
    app_folders: HashMap<OsString, AppFolder>,
    /// Those read already, by folder, so coming back shows them at once
    /// rather than the folders' ids first.
    app_folders_kept: HashMap<PathBuf, HashMap<OsString, AppFolder>>,
    versions: HashMap<OsString, catalog::Version>,
    touched: HashMap<OsString, u64>,
    clock: u64,
    paint_start: u64,
    protected_previews: std::collections::HashSet<OsString>,
    folder_refresh: std::collections::HashSet<OsString>,
    resident: HashMap<PathBuf, Resident>,
    surface: Option<Surface>,
    field: Option<Entity<TextInput>>,
    field_watch: Option<Subscription>,
    name_error: Option<String>,
    /// An unlock is in progress; its dialog waits for the result.
    unlocking: bool,
    /// Ctrl+scroll distance not yet turned into a zoom step.
    zoom_scroll: f32,
    /// Width of the file pane, which decides the list columns shown.
    pane_width: f32,
    /// Size and modification time of list rows, read as rows appear.
    row_meta: HashMap<RowKey, (Option<u64>, Option<i64>)>,
    _rows: Option<Task<()>>,
    /// Item counts for folders in list view, keyed by row and whether hidden
    /// items count; `None` while counting, `Some(None)` when it can't be read.
    folder_counts: HashMap<(RowKey, bool), Option<Option<u64>>>,
    /// What the running jobs are replacing in the folder, as last drawn.
    replacing: view::Replacing,
    quick: Option<Entity<quick::QuickView>>,
    /// Notes the file gone on to in quick look, once it's been looked at.
    quick_noted: Option<Task<()>>,
    /// The search quick look was opened from, put back when it closes.
    quick_search: Option<SavedSearch>,
    focus: FocusHandle,
    keyboard: bool,
    /// Whether the focus ring was in the window as it was last drawn.
    ring_drawn: bool,
    /// How many times the window has been drawn.
    #[cfg(test)]
    drawn: usize,
    ring: focus::Ring,
    /// The window closes once its file operations are done: asked to close
    /// while they ran.
    close_when_done: bool,
    /// Held while a file operation runs: GNOME asks before logging out or
    /// switching user. Dropped, the hold ends.
    logout_hold: Option<async_channel::Sender<()>>,
    /// Selection mode, entered from an item's menu: a click picks rather
    /// than opens.
    select: bool,
    select_reveal: motion::VisibilityFade,
    /// The mode's bar of actions coming and going, as a toast does.
    select_bar: skaera::widgets::motion::Track,
    /// What was picked as the mode ended, its circles shown ticked while
    /// they fade.
    unticking: std::collections::HashSet<OsString>,
    cols: usize,
    sidebar_scroll: view::Scroll,
    /// Settings, Keyboard shortcuts and Properties; one is open at a time.
    dialog_scroll: view::Scroll,
    /// At phone width, Browse shows its list of places rather than a folder.
    browse_root: bool,
    /// How deep history was when a place was opened from Browse's list: back
    /// at that depth leads to the list.
    browse_base: usize,
    browse_scroll: view::Scroll,
    /// The header's edge over Browse's scrolled list.
    browse_edge: std::cell::RefCell<motion::VisibilityFade>,
    /// The free space Browse shows, by mount point, what it was measured
    /// for, and the measuring.
    browse_free: HashMap<PathBuf, u64>,
    /// What was measured last; none as Browse opens, so it's measured again.
    browse_free_for: Vec<PathBuf>,
    browse_free_task: Option<Task<()>>,
    /// Whether nothing has been opened since launch: the first time the
    /// window is at phone width by then, it shows Browse's list of places.
    /// A window's first frame can come at its default size, before the
    /// desktop sizes it, so this waits for phone width rather than deciding
    /// on the first frame.
    at_start: bool,
    /// Whether Recent was opened over Browse's list: the Browse tab then
    /// goes back to the list, not to the folder underneath it.
    recent_over_list: bool,
    /// The folder Recent was opened over, with the keyboard's item and the
    /// scroll it had, for Browse's tab to go back to.
    folder_left: Option<(PathBuf, Option<OsString>, Point<Pixels>)>,
    /// Whether the window last laid out at phone width.
    phone: bool,
    /// At phone width, the page coming in: when, and from which side (1
    /// from the right, going in; -1 from the left, going back; 0
    /// changing tabs, whose page turns under the header).
    page_slide: Option<view::PageSlide>,
    /// How many times the phone's tab has changed: what turns its page.
    tab_turns: u32,
    /// While Browse's list opens a place, the slide it started stands.
    slide_held: bool,
    /// Swiping between pages, back and forward.
    swipe: skaera::widgets::navigation::SwipeState,
    /// While the page before (or, `true`, after) is drawn for a swipe: its
    /// Back and Forward are as they'll be there.
    stepped: Option<bool>,
    /// The folder a swipe uncovered, shown as it was until it's listed.
    arriving: Option<std::rc::Rc<DepartingDirectory>>,
    /// Browse's list was gone back to from the folder shown before it, so
    /// forward leads there again.
    list_over: bool,
    /// The page of Settings chosen last, shown when it opens again.
    settings_page: view::SettingsPage,
    /// The list of folders Settings shows, if its page has one, as they come
    /// and go.
    folder_list: std::cell::RefCell<Option<(view::FolderKind, view::FolderList)>>,
    /// Counts the dialogs opened, so each is drawn under an id of its own
    /// (`view::overlay`).
    dialog_serial: usize,
    /// The two files of a single conflict, the one there and the one
    /// coming, as the conflict dialog compares them.
    conflict_files: Option<[ConflictFile; 2]>,
    /// About's page and slide (the shared dialog's state), its scrolling
    /// Jellyfiche's own: the first page's here, the others' `dialog_scroll`.
    about: Entity<skaera::widgets::about::AboutState>,
    about_details: Vec<(SharedString, SharedString)>,
    about_home_scroll: view::Scroll,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// The dialog open, or fading out.
    dialog: Presence<ShownDialog>,
    toolbar_shortcuts: bool,
    /// With the second pane in use, whether its header has Search and whether
    /// it's a list, for the main menu.
    pane_header: Option<(bool, bool)>,
    /// The window has been active, so the desktop has given it its size. It
    /// isn't while its edge is dragged.
    opened: bool,
    /// The sidebar is beside the folders, and when that last changed.
    beside: bool,
    crossed: Option<std::time::Instant>,
    /// How much of the second pane shows, and the one closed, until it's gone.
    split: skaera::widgets::motion::Glide,
    leaving_pane: Option<Entity<Browser>>,
    /// The room the page makes for a tab dragged off the strip.
    tab_room: view::TabRoom,
    /// How much of the tabs at a phone's foot shows.
    foot: skaera::widgets::motion::Glide,
    /// The room a page keeps at its end for them to float over it.
    foot_room: f32,
    loading_feedback: Option<Task<()>>,
    /// A folder's first listing is under way (from opening it until it's
    /// done): a change the watcher sees meanwhile is looked at once it's
    /// done ([`Browser::rescan_after_listing`]), rather than cancelling it.
    listing: bool,
    rescan_after_listing: bool,
    /// Folders on a phone, camera or share (GVfs) as last listed, with the
    /// order they were listed in: shown at once on coming back, as listing
    /// one there takes a few hundred milliseconds, then looked at again.
    listings_kept: HashMap<PathBuf, KeptListing>,
    reconciling: bool,
    #[cfg(all(test, feature = "ui-tests"))]
    test_launches: Option<Vec<(PathBuf, bool)>>,
    pressed: Option<(u64, OsString, u64)>,
    /// The pointer is a finger on the screen.
    fingered: bool,
    press_origin: Option<PathBuf>,
    file_press: Option<motion::FilePress>,
    /// The window's device pixels per logical pixel, as of the last frame.
    display_scale: f32,
    /// Thumbnails whose sharp version is being made; the standard one stays
    /// on screen meanwhile.
    sharpening: std::collections::HashSet<OsString>,
    /// Where the button went down on an item, to tell a click from a drag
    /// by how far the pointer travels before the press shows.
    press_point: Option<Point<Pixels>>,
    /// The item a zoom keeps in place, and how far down the view it was.
    zoom_anchor: Option<(OsString, f32)>,
    /// The selected item to keep in view once a new sort order lands.
    sort_follow: Option<OsString>,
    /// When the folder's last item went, so its empty message fades in.
    emptied: Option<std::time::Instant>,
    header_fade: motion::VisibilityFade,
    /// The edge under the sidebar's header, as its places scroll under it.
    sidebar_edge: std::cell::RefCell<motion::VisibilityFade>,
    /// The folder view's bottom-left corner: the window's, while no sidebar
    /// is there to hold it.
    page_corner_left: Pixels,
    location_reveal: motion::VisibilityFade,
    /// Where a range chosen with Shift and the arrows began, among the
    /// results or in Recent (a folder keeps its own).
    range_from: Option<usize>,
    /// The card in Recent the keyboard was last on, for Up from the list.
    recent_card: usize,
    /// Where the sidebar's place with the keyboard is, for its menu.
    place_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The key now pressed brought the keyboard's ring back: it had faded.
    ring_woken: bool,
    /// What went wrong while something else was open, or out of its reach:
    /// said in a dialog once none is open.
    trouble: Option<String>,
    /// Copies and moves whose names are being compared with what's there.
    checking: Vec<u64>,
    /// Those whose names clash, waiting to be asked about.
    clashes: std::collections::VecDeque<(Arc<Transfer>, Arc<[OsString]>)>,
    /// The search a file was opened from has ended: the keyboard goes back to
    /// the files.
    refocus: bool,
    /// Results came or went on the disk: they're found again once the folder's
    /// listed.
    refind: bool,
    /// The folder's been listed again under the quick view.
    relisted: bool,
    location_field: Option<Entity<TextInput>>,
    /// The search field at phone width while no search is open: Skaera's
    /// entry drawn as it stands ("Search Downloads"), which a tap opens
    /// search from, in the field typed in.
    rest_search: [view::RestSearch; 2],
    last_activation: Option<(PathBuf, u64, std::time::Instant)>,
    /// The Trash folder shown, when the view shows Trash.
    trash_home: Option<PathBuf>,
    copy: Option<file_clipboard::Files>,
    /// Where what `copy` has cut is, as every tile drawn asks.
    cut_paths: std::collections::HashSet<PathBuf>,
    pending_cut: Option<file_clipboard::Files>,
    /// The item the next operation creates, to focus once it exists.
    pending_created: Option<PathBuf>,
    paste_available: bool,
    search_slide: skaera::widgets::SearchSlide,
    /// Whether the default sort order menu is open.
    sort_menu: bool,
    /// Where the default sort order button is, to open its menu under it.
    sort_menu_anchor: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Where the buttons that open menus were last drawn, for the menus to
    /// open from.
    menu_buttons: std::rc::Rc<std::cell::RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    /// The search field the search row shows, kept while it fades out.
    search_shown: Option<Entity<TextInput>>,
    busy: bool,
    /// Running file operations, oldest first; `busy` while there are any.
    operations: Vec<Job>,
    /// Where this pane's file operations report, once its split view has
    /// closed: the window's remaining pane, which took them over. A file
    /// operation belongs to the window, not to the pane it was started in.
    job_host: std::rc::Rc<std::cell::RefCell<Option<WeakEntity<Browser>>>>,
    /// Eased fractions drawn for items arriving in folders.
    job_items: HashMap<(PathBuf, OsString), progress::Smooth>,
    /// Where Recent's items were, to glide them to where they're going.
    recent_motion: view::RecentMotion,
    /// The message at the window's foot (the shared toast), and the job
    /// cards above it.
    toasts: Entity<skaera::widgets::Toasts>,
    /// The message's picture, Undo and error, for a job's.
    notice: NoticeExtra,
    home: PathBuf,
    /// The sidebar places shown: `found_places` less the folders Settings hides.
    places: Vec<places::Place>,
    found_places: Vec<places::Place>,
    /// The bookmarks file pinning writes; tests use a temporary one.
    bookmarks: Option<PathBuf>,
    touch: bool,
    animations: bool,
}
impl Browser {
    #[cfg(all(test, feature = "ui-tests"))]
    fn new(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = jobs::InitialScan::start(&path);
        Self::with_scan(path, initial, window, cx)
    }
    fn with_scan(
        path: PathBuf,
        initial: jobs::InitialScan,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The shared widgets (the focus ring) draw in Jellyfiche's scheme and accent.
        design::sync_style(cx);
        let home = jellyfiche_core::dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let (drive_tx, drive_rx) = async_channel::bounded(1);
        let drive_monitor = cx.background_executor().spawn(async move {
            // Tests have drives of their own, not this computer's.
            while !cfg!(test) {
                let _ = drives::monitor(drive_tx.clone()).await;
                if drive_tx.send(Vec::new()).await.is_err() {
                    break;
                }
                async_io::Timer::after(std::time::Duration::from_secs(60)).await;
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok(rows) = drive_rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        if s.drives != rows {
                            s.drives = rows;
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self::reload_places(home.clone(), places::bookmarks_file(), cx);
        let building_pane = BUILDING_PANE.with(std::cell::Cell::get);
        if !building_pane {
            cx.observe_window_bounds(window, |s, w, _| {
                if let WindowBounds::Windowed(bounds) = w.window_bounds() {
                    let width = f32::from(bounds.size.width).round() as u32;
                    let height = f32::from(bounds.size.height).round() as u32;
                    if (320..=32768).contains(&width) && (320..=32768).contains(&height) {
                        s.preferences.window_size = Some((width, height));
                    }
                }
            })
            .detach();
            let entity = cx.weak_entity();
            window.on_window_should_close(cx, move |w, cx| {
                entity
                    .update(cx, |s: &mut Browser, cx| {
                        // A file operation running, the dialog asks whether
                        // to stop it, wait for it, or keep the window.
                        if s.any_busy(cx) {
                            s.open(Surface::CloseBusy, w, cx);
                            cx.notify();
                            false
                        } else {
                            s.persist_window_size();
                            true
                        }
                    })
                    .unwrap_or(true)
            });
        }
        // GNOME's animations setting, read through the portal and followed.
        // Tests set `animations` themselves: the desktop's answer would
        // arrive at no set moment and could undo theirs.
        #[cfg(not(test))]
        cx.spawn(async move |this, cx| {
            use futures_lite::StreamExt;
            let Ok(settings) = ashpd::desktop::settings::Settings::new().await else {
                return;
            };
            let ns = "org.gnome.desktop.interface";
            let key = "enable-animations";
            let Ok(events) = settings
                .receive_setting_changed_with_args::<bool>(ns, key)
                .await
            else {
                return;
            };
            let mut events = std::pin::pin!(events);
            let mut next = Some(settings.read::<bool>(ns, key).await.unwrap_or(true));
            while let Some(value) = next {
                if this
                    .update(cx, |s, cx| {
                        if s.animations == value {
                            return;
                        }
                        s.animations = value;
                        // The shared widgets (buttons, switches) follow
                        // the same setting through Skaera's own.
                        cx.set_animations_enabled(value);
                        if !value {
                            for preview in s.previews.values_mut() {
                                if let Preview::Image(image) = preview {
                                    image.cover.set(false, false);
                                }
                            }
                            s.dialog = Default::default();
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
                next = events.next().await.and_then(Result::ok)
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            use futures_lite::StreamExt;
            let Ok(settings) = ashpd::desktop::settings::Settings::new().await else {
                return;
            };
            let Ok(events) = settings.receive_color_scheme_changed().await else {
                return;
            };
            let mut events = std::pin::pin!(events);
            while let Some(scheme) = events.next().await {
                if this
                    .update(cx, |s, cx| s.set_colour_scheme(scheme, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        // The desktop's accent colour, followed live; read before the first
        // frame with the colour scheme.
        cx.spawn(async move |this, cx| {
            use futures_lite::StreamExt;
            let Ok(settings) = ashpd::desktop::settings::Settings::new().await else {
                return;
            };
            let Ok(events) = settings.receive_accent_color_changed().await else {
                return;
            };
            let mut events = std::pin::pin!(events);
            while let Some(colour) = events.next().await {
                let Some(colour) = accent_of(&colour) else {
                    continue;
                };
                if this.update(cx, |s, cx| s.set_accent(colour, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // GNOME's window buttons and title bar double click, read through
        // the portal and kept up to date as they change (once for the app,
        // however many windows it opens). Tests set them themselves.
        #[cfg(not(test))]
        skaera::widgets::desktop::follow_window_settings(cx);
        let (watches, events, generation) = watch::Watches::new();
        cx.spawn(async move |this, cx| {
            while events.recv().await.is_ok() {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(90))
                    .await;
                let _ = events.try_recv();
                if this
                    .update(cx, |s, cx| {
                        if s.watch_id == generation.load(std::sync::atomic::Ordering::Acquire) {
                            // The first listing under way takes it in when
                            // done: a rescan now cancelled it, and what it
                            // had shown then moved into the rescan's order.
                            if s.listing {
                                s.rescan_after_listing = true;
                                return;
                            }
                            let dirty = s.watches.take_dirty();
                            s.reconcile(dirty);
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let jobs::InitialScan {
            jobs,
            rx,
            epoch,
            order,
            hidden,
        } = initial;
        // If platform setup outlasted the scan, the first layout can already
        // use its sorted model. Never wait for a worker to fill this batch.
        let initial_messages: Vec<_> = (0..4).map_while(|_| rx.try_recv().ok()).collect();
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window);
        cx.spawn(async move |this, cx| {
            let mut came = Vec::new();
            loop {
                if came.is_empty() {
                    let Ok(first) = rx.recv().await else {
                        break;
                    };
                    came.push(first);
                    came.extend((0..3).map_while(|_| rx.try_recv().ok()));
                }
                let pictures = came.iter().all(|(_, msg)| msg.is_picture());
                let took = this.update(cx, |s, cx| {
                    if s.receive_available(came.drain(..), cx) {
                        cx.notify()
                    }
                });
                if took.is_err() {
                    break;
                }
                if pictures {
                    let pause = cx.background_executor().timer(PICTURES_EVERY);
                    came = more_pictures(&rx, pause).await;
                }
            }
        })
        .detach();
        watches.set(1, path.clone());

        let mut browser = Self {
            undo_history: Default::default(),
            menu: None,
            reflow: None,
            skip_alike: false,
            skip_remove_once: false,
            file_bar: Default::default(),
            scrollbar_context: None,
            drag_files: None,
            pane: None,
            pane_active: false,
            pane_keyed: false,
            pane_bounds: Default::default(),
            pane_owner: None,
            assigned_width: None,
            tile_fit: 1.,
            drag_visual: None,
            drag_generation: 0,
            returning_drag: None,
            frame_bounds: Default::default(),
            hovered: None,
            pointer_on_item: Rc::default(),
            files_focused: false,
            told: None,
            told_at: Rc::default(),
            drop_on_places: false,
            drag_place: None,
            drag_pins: false,
            batch: None,
            shares: Vec::new(),
            devices: Vec::new(),
            device_watch: None,
            gio: None,
            login: None,
            drag_card_shown: false,
            trash_animation_path: None,
            removing: None,
            band: None,
            details: None,
            details_task: None,
            folder_size: None,
            size_token: None,
            size_task: None,
            search_worker: Default::default(),
            search_match_cache: Default::default(),
            result_scroll: Default::default(),
            result_index: None,
            result_clicked: false,
            search_selected: Default::default(),
            drives: Vec::new(),
            _drive_monitor: drive_monitor,
            search_task: None,
            search_hits: Vec::new(),
            file_history: None,
            recent_items: Vec::new(),
            recent_loading: false,
            recent_load_generation: 0,
            recent_watch_generation: 0,
            recent_stale: false,
            recent_focus: None,
            recent_bounds: Default::default(),
            recent_rows_top: Default::default(),
            recent_lazy: Default::default(),
            recent_built: Vec::new(),
            recent_selected: Default::default(),
            spring: None,
            spring_rests: 0,
            drop_target: Default::default(),
            landing: None,
            drag_card_drawn: Default::default(),
            recent_scroll: Default::default(),
            recent_file: None,
            recent_sandboxes: Vec::new(),
            recent_downloads: None,
            recent_watch: None,
            search_status: String::new(),
            search_text: String::new(),
            search_recursive: true,
            show_extensions: false,
            preferences: Default::default(),
            saved_preferences: Default::default(),
            settings_path: None,
            ui_font: ".SystemUIFont".into(),
            jobs,
            watches,
            watch_id: 1,
            epoch,
            preview_epoch: 0,
            invalidate_on_done: false,
            preview_dir: path.clone(),
            on_gvfs: jellyfiche_core::watch::gvfs(&path),
            app_folders: HashMap::new(),
            app_folders_kept: HashMap::new(),
            versions: Default::default(),
            touched: Default::default(),
            clock: 0,
            paint_start: 0,
            protected_previews: Default::default(),
            folder_refresh: Default::default(),
            resident: Default::default(),
            here: Browsing::new(path),
            tabs: Default::default(),
            entries: vec![],
            order: vec![],
            status: "Loading…".into(),
            previews: HashMap::new(),
            surface: None,
            field: None,
            field_watch: None,
            name_error: None,
            unlocking: false,
            zoom_scroll: 0.,
            pane_width: 0.,
            row_meta: HashMap::new(),
            _rows: None,
            folder_counts: HashMap::new(),
            replacing: HashMap::new(),
            quick: None,
            quick_noted: None,
            quick_search: None,
            focus,
            keyboard: false,
            ring_drawn: false,
            #[cfg(test)]
            drawn: 0,
            ring: Default::default(),
            close_when_done: false,
            logout_hold: None,
            select: false,
            select_reveal: motion::VisibilityFade::over(ENTER, EXIT),
            select_bar: skaera::widgets::motion::Track::new(SNAP, EXIT, 0.),
            unticking: Default::default(),
            cols: 1,
            sidebar_scroll: Default::default(),
            dialog_scroll: Default::default(),
            browse_root: false,
            browse_base: 0,
            browse_scroll: Default::default(),
            browse_edge: std::cell::RefCell::new(motion::VisibilityFade::edge()),
            browse_free: HashMap::new(),
            browse_free_for: Vec::new(),
            browse_free_task: None,
            at_start: true,
            recent_over_list: false,
            folder_left: None,
            phone: false,
            page_slide: None,
            tab_turns: 0,
            slide_held: false,
            swipe: Default::default(),
            stepped: None,
            arriving: None,
            list_over: false,
            settings_page: Default::default(),
            folder_list: Default::default(),
            dialog_serial: 0,
            conflict_files: None,
            about: cx.new(|_| skaera::widgets::about::AboutState::new()),
            about_details: Vec::new(),
            about_home_scroll: Default::default(),
            cancel: Default::default(),
            dialog: Default::default(),
            toolbar_shortcuts: false,
            pane_header: None,
            opened: false,
            beside: false,
            crossed: None,
            split: skaera::widgets::motion::Glide::page(0.),
            leaving_pane: None,
            tab_room: Default::default(),
            foot: skaera::widgets::motion::Glide::new(0.),
            foot_room: 0.,
            loading_feedback: None,
            listing: false,
            rescan_after_listing: false,
            listings_kept: HashMap::new(),
            reconciling: false,
            #[cfg(all(test, feature = "ui-tests"))]
            test_launches: None,
            pressed: None,
            fingered: false,
            press_origin: None,
            file_press: None,
            display_scale: 1.,
            sharpening: Default::default(),
            press_point: None,
            zoom_anchor: None,
            sort_follow: None,
            emptied: None,
            header_fade: motion::VisibilityFade::edge(),
            sidebar_edge: std::cell::RefCell::new(motion::VisibilityFade::edge()),
            page_corner_left: px(0.),
            last_activation: None,
            trash_home: trash::home().ok(),
            copy: None,
            cut_paths: Default::default(),
            pending_cut: None,
            pending_created: None,
            paste_available: false,
            search_slide: skaera::widgets::SearchSlide::new(false),
            location_reveal: motion::VisibilityFade::over(ENTER, EXIT),
            range_from: None,
            recent_card: 0,
            place_bounds: Default::default(),
            ring_woken: false,
            trouble: None,
            checking: Vec::new(),
            clashes: Default::default(),
            refocus: false,
            refind: false,
            relisted: false,
            location_field: None,
            rest_search: [view::RestSearch::new(cx), view::RestSearch::new(cx)],
            sort_menu: false,
            sort_menu_anchor: Default::default(),
            menu_buttons: Default::default(),
            search_shown: None,
            busy: false,
            operations: Vec::new(),
            job_host: Default::default(),
            job_items: HashMap::new(),
            recent_motion: Default::default(),
            toasts: cx.new(|_| skaera::widgets::Toasts::new(NOTICE_STAY)),
            notice: Default::default(),
            home,
            places: vec![],
            found_places: vec![],
            bookmarks: places::bookmarks_file(),
            animations: true,
            touch: std::env::var_os("JELLYFICHE_TOUCH").is_some(),
        };
        cx.observe_window_activation(window, |s, w, cx| {
            // Network locations, phones and cameras may have come or gone
            // meanwhile.
            if w.is_window_active() {
                s.refresh_shares(cx);
                s.refresh_devices(cx);
            }
            if w.is_window_active() && s.copy.as_ref().is_some_and(|f| f.cut) {
                let current = file_clipboard::ready(&mut cx.read_from_clipboard_async())
                    .flatten()
                    .and_then(|v| file_clipboard::Files::read(&v).ok());
                if !current
                    .as_ref()
                    .is_some_and(|v| s.copy.as_ref().unwrap().same_payload(v))
                {
                    s.copy = None;
                    cx.notify();
                }
            }
        })
        .detach();
        browser.here_mut().hidden = hidden;
        browser.here_mut().sort = order.key;
        browser.here_mut().reversed = order.reversed;
        browser.receive_available(initial_messages, cx);
        browser
    }
    fn enter_keyboard(&mut self) {
        self.keyboard = true;
        let here = &mut self.here;
        if let Some((name, inode)) = here.automatic_selection.take()
            && here.selected.len() == 1
            && here.selected.get(&name) == Some(&inode)
        {
            here.selected.clear();
        }
    }
    fn here(&self) -> &Browsing {
        &self.here
    }
    fn here_mut(&mut self) -> &mut Browsing {
        &mut self.here
    }
    fn reconcile(&mut self, invalidate: bool) {
        self.band = None;
        // Keep the current pixels on screen until the refreshed listing can validate them.
        self.invalidate_on_done |= invalidate;
        self.folder_refresh.clear();
        self.reconciling = true;
        // Previews under way go on: they're this folder's still.
        self.epoch = self.jobs.scan_sorted(
            self.here().path.clone(),
            self.here().hidden,
            !self.reconciling,
            self.warm_names(),
            self.preferences
                .for_location(&self.here().path, self.viewing_trash())
                .key,
            self.here().reversed,
        );
    }
    /// Follows the desktop's colour scheme: light unless it prefers dark.
    /// Icon glows are drawn onto the tile colour, so they are made again.
    fn set_colour_scheme(&mut self, scheme: ColorScheme, cx: &mut Context<Self>) {
        if !design::set_scheme(scheme != ColorScheme::PreferDark, design::accent(), cx) {
            return;
        }
        self.drop_glows(cx);
        cx.refresh_windows();
        cx.notify();
    }
    /// Drops the pictures drawn as an icon's glow, which is made on the tile
    /// colour, so tiles request them again; photos and folders stay.
    pub(crate) fn drop_glows(&mut self, cx: &mut Context<Self>) {
        let glow = |name: &std::ffi::OsStr| file_types::centred_art(&file_types::type_key(name));
        let names: Vec<OsString> = self
            .previews
            .iter()
            .filter(|(name, p)| matches!(p, Preview::Image(..)) && glow(name))
            .map(|(name, _)| name.clone())
            .collect();
        for name in names {
            self.versions.remove(&name);
            self.touched.remove(&name);
            self.sharpening.remove(&name);
            if let Some(Preview::Image(img)) = self.previews.remove(&name) {
                img.release(cx);
            }
        }
        let paths: Vec<PathBuf> = self
            .resident
            .iter()
            .filter(|(path, r)| matches!(r.preview, Preview::Image(..)) && glow(path.as_os_str()))
            .map(|(path, _)| path.clone())
            .collect();
        for path in paths {
            if let Some(Resident {
                preview: Preview::Image(img),
                ..
            }) = self.resident.remove(&path)
            {
                img.release(cx);
            }
        }
    }
    /// Follows the desktop accent for buttons, switches and matched folder colours.
    fn set_accent(&mut self, colour: u32, cx: &mut Context<Self>) {
        if design::set_scheme(design::light(), colour, cx) {
            cx.refresh_windows();
            cx.notify();
        }
    }
    fn clear_previews(&mut self, cx: &mut Context<Self>) {
        self.sharpening.clear();
        self.folder_refresh.clear();
        for (name, preview) in self.previews.drain() {
            let version = self.versions.remove(&name);
            let touched = self.touched.remove(&name).unwrap_or(0);
            if let Some(version) = version
                && matches!(preview, Preview::Image(..) | Preview::Folder(..))
            {
                let old = self.resident.insert(
                    self.preview_dir.join(name),
                    Resident {
                        preview,
                        version,
                        touched,
                    },
                );
                if let Some(Resident {
                    preview: Preview::Image(img),
                    ..
                }) = old
                {
                    img.release(cx);
                }
            } else if let Preview::Image(img) = preview {
                img.release(cx);
            }
        }
        self.versions.clear();
        self.touched.clear();
    }
    fn warm_names(&self) -> catalog::WarmSet {
        let mut warm = catalog::WarmSet::default();
        for (path, r) in &self.resident {
            if path.parent() != Some(&self.here().path) {
                continue;
            }
            let Some(name) = path.file_name() else {
                continue;
            };
            if let Preview::Folder(children, _, basis, _) = &r.preview {
                if *basis != self.folder_basis(name) {
                    continue;
                }
                warm.folders.insert(name.to_owned(), children.clone());
            }
            warm.names.insert(name.to_owned());
        }
        for (name, p) in &self.previews {
            if let Preview::Folder(children, _, basis, _) = p {
                if *basis != self.folder_basis(name) {
                    continue;
                }
                warm.folders.insert(name.clone(), children.clone());
            }
            warm.names.insert(name.clone());
        }
        warm
    }
    fn evict_cold(&mut self, cx: &mut Context<Self>) -> bool {
        // Shared 64 MiB decoded-pixel budget across active and retained previews.
        // Pending jobs reserve their maximum result size before being queued.

        let cold = self
            .resident
            .iter()
            .min_by_key(|(_, r)| r.touched)
            .map(|(k, r)| (k.clone(), r.touched));
        let active = self
            .touched
            .iter()
            .filter(|(k, t)| {
                **t <= self.paint_start && !self.protected_previews.contains(*k) && {
                    self.previews
                        .get(*k)
                        .is_some_and(|p| !matches!(p, Preview::Pending(_)))
                }
            })
            .min_by_key(|(_, t)| *t)
            .map(|(k, t)| (k.clone(), *t));
        let removed = match (cold, active) {
            (Some((k, t)), a) if a.as_ref().is_none_or(|(_, v)| t <= *v) => {
                self.resident.remove(&k).map(|r| r.preview)
            }
            (_, Some((k, _))) => {
                self.versions.remove(&k);
                self.touched.remove(&k);
                self.previews.remove(&k)
            }
            _ => return false,
        };
        if let Some(Preview::Image(img)) = removed {
            img.release(cx);
        }
        true
    }
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.band = None;
        self.removing = None;
        self.reflow = None;
        self.skip_remove_once = false;
        self.hovered = None;
        self.told = None;
        self.reconciling = false;
        self.clear_previews(cx);
        self.invalidate_on_done = false;
        self.preview_dir = self.here().path.clone();
        self.preview_epoch = self.jobs.new_previews();
        self.on_gvfs = jellyfiche_core::watch::gvfs(&self.preview_dir);
        self.load_app_folders(cx);
        self.pressed = None;
        self.file_press = None;
        self.entries.clear();
        self.search_match_cache.clear();
        self.order.clear();
        self.status.clear();
        let sort = self
            .preferences
            .for_location(&self.here().path, self.viewing_trash())
            .key;
        // On a phone, camera or share (GVfs), a folder shows once it's all
        // listed and sorted: its first part arrives in the device's own
        // order, which then jumped into place as the rest came.
        self.epoch = self.jobs.scan_sorted(
            self.here().path.clone(),
            self.here().hidden,
            !self.on_gvfs,
            self.warm_names(),
            sort,
            self.here().reversed,
        );
        self.listing = true;
        self.rescan_after_listing = false;
        // Listed before: shown at once, the listing under way checking it.
        let kept = self.listings_kept.get(&self.here().path).filter(|kept| {
            kept.sort == sort
                && kept.reversed == self.here().reversed
                && kept.hidden == self.here().hidden
        });
        if let Some(kept) = kept {
            let entries = kept.entries.clone();
            let epoch = self.epoch;
            // Shown once the navigation that opened it has finished (Back
            // sets where it was scrolled to after opening it), and before
            // anything's drawn: shown sooner, it drew at the top, and moved
            // to where it had been when the listing came, a jump that also
            // showed the scrollbar.
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |s, cx| {
                    if s.epoch != epoch || !s.listing {
                        return;
                    }
                    s.receive(epoch, ResultMsg::Done(Ok(entries)), cx);
                    // The listing's own result compares with what's shown,
                    // as a change the watcher saw would.
                    s.reconciling = true;
                    s.listing = false;
                    cx.notify();
                });
            });
            return;
        }
        // On a phone, camera or share a folder takes a few hundred
        // milliseconds to list: the placeholders wait longer, so one that
        // comes in that time doesn't flash them up first.
        let wait = if self.on_gvfs { 600 } else { 140 };
        self.loading_feedback = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(wait))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.entries.is_empty() && s.status.is_empty() {
                    s.status = "Loading…".into();
                    cx.notify()
                }
            });
        }));
    }
    fn change_watch(&mut self) {
        self.watch_id += 1;
        self.watches.set(self.watch_id, self.here().path.clone());
    }
    fn visible_position(&self, name: &std::ffi::OsStr) -> Option<usize> {
        names::position_with_hint(&self.order, self.here().focus_position, |i| {
            self.entries[i].name == name
        })
    }
    fn filter(&mut self) {
        self.search_match_cache.clear();
        let query = search::wanted(&self.here().query);
        let entries = &self.entries;
        names::update_matches(
            &mut self.search_match_cache,
            &mut self.order,
            entries.len(),
            |i| &entries[i].name,
            None,
            &query,
        );
    }
    fn edit_query(&mut self, value: String) {
        if self.here().query == value {
            return;
        }
        let previous = search::wanted(&self.here().query);
        let query = search::wanted(&value);
        self.here_mut().query = value;
        let entries = &self.entries;
        names::update_matches(
            &mut self.search_match_cache,
            &mut self.order,
            entries.len(),
            |i| &entries[i].name,
            Some(&previous),
            &query,
        );
    }
    fn receive_available(
        &mut self,
        messages: impl IntoIterator<Item = (u64, ResultMsg)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = false;
        for (epoch, msg) in messages {
            if epoch == self.current_epoch(&msg) {
                self.receive(epoch, msg, cx);
                changed = true;
            }
        }
        // A change seen while the folder was first being listed.
        if self.rescan_after_listing && !self.listing {
            self.rescan_after_listing = false;
            let dirty = self.watches.take_dirty();
            self.reconcile(dirty);
        }
        changed
    }
    /// The generation `msg` must come from to count: a preview's, previews'
    /// own; anything else, the scan's.
    fn current_epoch(&self, msg: &ResultMsg) -> u64 {
        match msg.is_picture() {
            true => self.preview_epoch,
            false => self.epoch,
        }
    }
    fn receive(&mut self, epoch: u64, msg: ResultMsg, cx: &mut Context<Self>) {
        if epoch != self.current_epoch(&msg) {
            return;
        }
        match msg {
            ResultMsg::Batch(_) if self.reconciling => (),
            ResultMsg::Batch(v) => {
                self.loading_feedback = None;
                let start = self.entries.len();
                let q = search::wanted(&self.here().query);
                if q.is_empty() {
                    self.order.extend(start..start + v.len());
                } else {
                    self.order.extend(
                        v.iter()
                            .enumerate()
                            .filter(|(_, e)| names::matches_query(&e.name, &q))
                            .map(|(i, _)| i + start),
                    );
                }
                self.entries.extend(v)
            }
            ResultMsg::Done(Ok(v)) => {
                self.listing = false;
                if self.on_gvfs {
                    self.listings_kept.insert(
                        self.here().path.clone(),
                        KeptListing {
                            sort: self
                                .preferences
                                .for_location(&self.here().path, self.viewing_trash())
                                .key,
                            reversed: self.here().reversed,
                            hidden: self.here().hidden,
                            entries: v.clone(),
                        },
                    );
                }
                if let Some((generation, entries, _, _)) = &mut self.removing {
                    *generation = epoch;
                    *entries = v;
                    return;
                }
                if self.trash_animation_path.as_ref() == Some(&self.here().path) {
                    if self.busy {
                        return;
                    }
                    self.trash_animation_path = None;
                }
                let skip_remove = std::mem::take(&mut self.skip_remove_once);
                if self.reconciling
                    && self.animations
                    && !skip_remove
                    && self.entries.len() <= 20_000
                {
                    let present: std::collections::HashSet<_> =
                        v.iter().map(|e| (&e.name, e.inode)).collect();
                    let removed: std::collections::HashSet<_> = self
                        .entries
                        .iter()
                        .filter(|e| !present.contains(&(&e.name, e.inode)))
                        .map(|e| e.name.clone())
                        .collect();
                    if !removed.is_empty() {
                        self.removing = Some((epoch, v, motion::Removal::new(), removed));
                        cx.notify();
                        return;
                    }
                }
                if self.reconciling && self.animations && self.entries.len() <= 20_000 {
                    let positions: HashMap<_, _> = self
                        .order
                        .iter()
                        .enumerate()
                        .map(|(pos, &index)| {
                            let e = &self.entries[index];
                            (e.name.clone(), (e.inode, pos))
                        })
                        .collect();
                    // Items came or went, or the same items changed places, as
                    // a new sort order moves them.
                    if v.len() != self.entries.len()
                        || v.iter().enumerate().any(|(pos, e)| {
                            positions
                                .get(&e.name)
                                .is_none_or(|(ino, old)| *ino != e.inode || *old != pos)
                        })
                    {
                        self.reflow = Some(Reflow {
                            start: crate::motion::now(),
                            positions,
                            cols: self.cols.max(1),
                            list: self.here().list,
                        });
                    }
                }
                self.loading_feedback = None;
                self.here
                    .selected
                    .retain_listed(v.iter().map(Entry::identity));
                if std::mem::take(&mut self.invalidate_on_done) {
                    // Folder trays on screen stay through a refresh: those
                    // whose contents changed list again below and ease to
                    // them, as the change happened in view.
                    let names: Vec<_> = self
                        .previews
                        .iter()
                        .filter(|(_, p)| matches!(p, Preview::Folder(..)))
                        .map(|(name, _)| name.clone())
                        .collect();
                    let folders: Vec<_> = names
                        .into_iter()
                        .filter_map(|name| {
                            let preview = self.previews.remove(&name)?;
                            let version = self.versions.remove(&name);
                            let touched = self.touched.remove(&name);
                            Some((name, preview, version, touched))
                        })
                        .collect();
                    self.clear_previews(cx);
                    for (name, preview, version, touched) in folders {
                        if let Some(version) = version {
                            self.versions.insert(name.clone(), version);
                        }
                        if let Some(touched) = touched {
                            self.touched.insert(name.clone(), touched);
                        }
                        self.previews.insert(name, preview);
                    }
                }
                let reconciled = self.reconciling;
                if self.reconciling {
                    // Only the bounded preview cache needs identity comparisons.
                    let mut cached: HashMap<_, _> = self
                        .entries
                        .iter()
                        .filter(|e| self.previews.contains_key(&e.name))
                        .map(|e| (e.name.clone(), e.inode))
                        .collect();
                    for entry in &v {
                        if cached.get(&entry.name) == Some(&entry.inode) {
                            cached.remove(&entry.name);
                        }
                        if cached.is_empty() {
                            break;
                        }
                    }
                    for name in cached.keys() {
                        if let Some(Preview::Image(img)) = self.previews.remove(name) {
                            img.release(cx)
                        }
                    }
                }
                let was_focused = self.here().focus.clone();
                let previous_position = was_focused
                    .as_ref()
                    .and_then(|name| self.visible_position(name))
                    .unwrap_or(0);
                self.reconciling = false;
                self.read_rows_again(cx);
                // A folder whose last item just went fades its empty message
                // in, rather than showing it the moment the item is gone.
                self.emptied =
                    (!self.entries.is_empty() && v.is_empty() && self.animations).then(motion::now);
                // Something changed here (a paste, an undo, the watcher): the
                // folders whose trays show list again now, those whose
                // contents changed easing to them, rather than when their
                // preview next ages out. Listings carry no folder versions to
                // tell which changed, and a folder lists in microseconds.
                let changed: Vec<Entry> = if reconciled {
                    v.iter()
                        .filter(|e| {
                            e.directory
                                && matches!(self.previews.get(&e.name), Some(Preview::Folder(..)))
                        })
                        .cloned()
                        .collect()
                } else {
                    Vec::new()
                };
                self.entries = v;
                self.rename_hits();
                // Its size may have changed, or it may have gone.
                self.told = None;
                for e in &changed {
                    self.refresh_folder_now(e);
                }
                self.filter();
                self.relisted = matches!(self.surface, Some(Surface::QuickLook(_)));
                if std::mem::take(&mut self.refind) && self.showing_results() {
                    // What's picked stays picked.
                    let picked = std::mem::take(&mut self.search_selected);
                    self.start_search(self.search_text.clone(), cx);
                    self.search_selected = picked;
                }
                self.status = if self.entries.is_empty() {
                    "This folder is empty".into()
                } else {
                    String::new()
                };
                let position = was_focused
                    .as_ref()
                    .and_then(|name| self.visible_position(name))
                    .unwrap_or(previous_position.min(self.order.len().saturating_sub(1)));
                // Opened with the pointer, the keyboard is on nothing yet,
                // and its first arrow goes to the first item.
                let keyed = was_focused.is_some() || self.here().select_focus_on_load;
                self.here_mut().focus = self
                    .order
                    .get(position)
                    .filter(|_| keyed)
                    .map(|i| self.entries[*i].name.clone());
                self.here_mut().focus_position = position;
                let arrived = std::mem::take(&mut self.here_mut().select_on_load);
                if !arrived.is_empty() {
                    let arrived: std::collections::HashSet<_> = arrived.iter().collect();
                    let found: Vec<_> = self
                        .entries
                        .iter()
                        .filter(|e| arrived.contains(&e.name))
                        .map(|e| (e.name.clone(), e.inode))
                        .collect();
                    if !found.is_empty() {
                        self.here_mut().selected = found.into_iter().collect();
                    }
                }
                if std::mem::take(&mut self.here_mut().select_focus_on_load)
                    && self.here().selected.is_empty()
                    && let Some(entry) = self.focused()
                {
                    self.here_mut().selected.insert(entry.name, entry.inode);
                }
                if std::mem::take(&mut self.here_mut().reveal_on_load) && self.focused().is_some() {
                    self.reveal_row(position / self.cols.max(1), false);
                }
                if std::mem::take(&mut self.here_mut().center_on_load) && self.focused().is_some() {
                    // Placed at the next layout, once the new listing's size
                    // is known.
                    self.here()
                        .scroll
                        .scroll_to_item(position / self.cols.max(1), ScrollStrategy::Center);
                }
                if std::mem::take(&mut self.here_mut().select_after_removal)
                    && !self.keyboard
                    && self.here().selected.is_empty()
                    && was_focused
                        .as_ref()
                        .is_some_and(|name| self.visible_position(name).is_none())
                    && let Some(entry) = self.focused()
                {
                    self.here_mut().automatic_selection = Some((entry.name.clone(), entry.inode));
                    self.here_mut().selected.insert(entry.name, entry.inode);
                }
                if self.order.is_empty() {
                    self.here_mut().scroll = Default::default();
                    self.here_mut().restore_offset = None;
                    self.scrollbar_context = None;
                }
                if let Some(offset) = self.here_mut().restore_offset.take() {
                    self.here().scroll.0.borrow().base_handle.set_offset(offset);
                }
            }
            ResultMsg::Done(Err(e)) => {
                self.listing = false;
                self.loading_feedback = None;
                if self.reconciling {
                    self.entries.clear();
                    self.told = None;
                    self.search_match_cache.clear();
                    self.order.clear();
                }
                self.reconciling = false;
                self.status = format!("Listing incomplete — {e}");
            }
            ResultMsg::Folder(n, version, v) => {
                self.folder_refresh.remove(&n);
                if let Some(version) = version {
                    self.versions.insert(n.clone(), version);
                }
                // Contents that differ from the tray's ease in from it.
                let before: Option<Vec<OsString>> = match self.previews.get(&n) {
                    Some(Preview::Folder(old, ..)) => {
                        Some(old.iter().take(6).map(|e| e.name.clone()).collect())
                    }
                    _ => None,
                };
                let basis = self.folder_basis(&n);
                self.previews.insert(
                    n,
                    v.map(|v| {
                        let now: Vec<_> = v.iter().take(6).map(|e| e.name.clone()).collect();
                        let change =
                            before
                                .filter(|from| *from != now && self.animations)
                                .map(|from| TrayChange {
                                    from,
                                    start: motion::now(),
                                });
                        Preview::Folder(v, std::time::Instant::now(), basis, change)
                    })
                    .unwrap_or_else(|e| Preview::Failed(e.to_string())),
                );
            }
            ResultMsg::Image(n, version, v) => {
                // Asked for before thumbnails were turned off: dropped, so
                // the tile stays its type's icon.
                if self.preferences.hide_thumbnails {
                    self.sharpening.remove(&n);
                    return;
                }
                if let Some(version) = version {
                    self.versions.insert(n.clone(), version);
                }
                // A sharp version replaces the standard one in place, without
                // fading in again; one that fails leaves the standard one.
                if self.sharpening.remove(&n) {
                    if let Ok(p) = v {
                        let image = Thumbnail::upload(p);
                        if let Some(Preview::Image(old)) =
                            self.previews.insert(n, Preview::Image(image))
                        {
                            old.release(cx);
                        }
                    }
                } else {
                    self.previews.insert(
                        n,
                        v.map(|p| {
                            let mut image = Thumbnail::upload(p);
                            if self.animations {
                                image.fade_in();
                            }
                            Preview::Image(image)
                        })
                        .unwrap_or_else(|e| Preview::Failed(e.to_string())),
                    );
                }
            }
        }
    }
    /// Whether a file operation is running in the window, in either pane.
    pub(crate) fn any_busy(&self, cx: &App) -> bool {
        let busy = |b: &Self| b.busy || !b.checking.is_empty() || !b.clashes.is_empty();
        busy(self) || self.pane.as_ref().is_some_and(|p| busy(p.read(cx)))
    }

    /// Keeps up with the window's file operations: the desktop is asked to
    /// hold off logout and suspend while one runs, and a window asked to close once
    /// they're done closes when they are.
    pub(crate) fn watch_jobs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let busy = self.any_busy(cx);
        if busy && self.logout_hold.is_none() {
            let (hold, held) = async_channel::bounded::<()>(1);
            self.logout_hold = Some(hold);
            // Tests never reach the desktop's portal.
            if !cfg!(any(test, feature = "ui-tests")) {
                cx.spawn(async move |_, _| {
                    use ashpd::desktop::inhibit::{InhibitFlags, InhibitProxy};
                    let Ok(proxy) = InhibitProxy::new().await else {
                        return;
                    };
                    let Ok(request) = proxy
                        .inhibit(
                            None,
                            InhibitFlags::Logout | InhibitFlags::UserSwitch | InhibitFlags::Suspend,
                            "Copying or moving files",
                        )
                        .await
                    else {
                        return;
                    };
                    // Until the hold is dropped.
                    let _ = held.recv().await;
                    let _ = request.close().await;
                })
                .detach();
            }
        } else if !busy {
            self.logout_hold = None;
        }
        if self.close_when_done && !busy {
            self.close_when_done = false;
            self.persist_window_size();
            w.remove_window();
        }
    }

    /// Puts a job's question to the person, once no other dialog is open,
    /// and takes it away if the job no longer waits for it.
    fn ask_about_problems(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.operations.iter().find_map(|job| {
            let state = job.progress.lock().ok()?;
            Some((job.id, state.waiting()?.clone()))
        });
        if let Some(Surface::Skip(id, problem)) = &self.surface {
            let asked = self.operations.iter().any(|job| {
                job.id == *id
                    && job
                        .progress
                        .lock()
                        .is_ok_and(|state| state.waiting() == Some(problem))
            });
            if !asked {
                cx.defer_in(w, |s, w, cx| {
                    if matches!(s.surface, Some(Surface::Skip(..))) {
                        s.close(w);
                        cx.notify();
                    }
                });
            }
        } else if let Some((id, problem)) = waiting
            && self.surface.as_ref().is_none_or(|s| !s.is_dialog())
        {
            cx.defer_in(w, move |s, w, cx| {
                if s.surface.as_ref().is_none_or(|s| !s.is_dialog()) {
                    s.skip_alike = false;
                    s.open(Surface::Skip(id, problem), w, cx);
                    cx.notify();
                }
            });
        }
    }

    /// Keeps the window's size as it closes. The disk can take seconds when
    /// it's busy, so the window doesn't wait for it: `finish_saving` does, once
    /// the window is gone.
    fn persist_window_size(&self) {
        let (Some(path), Some(size)) = (self.settings_path.clone(), self.preferences.window_size)
        else {
            return;
        };
        save_after_others(move || {
            if let Err(error) = preferences::save_window_size(&path, size) {
                eprintln!("Couldn't save window size: {error}");
            }
        });
    }
    /// Takes changed settings at once, and saves them without the window
    /// waiting for the disk.
    fn save_preferences(
        &mut self,
        prefs: preferences::Preferences,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.settings_path.clone() else {
            let missing = "Couldn’t save settings — Settings location unavailable";
            self.open(Surface::Notice(missing.into()), w, cx);
            return;
        };
        let (saved, after) = (self.saved_preferences.clone(), prefs.clone());
        let (tells, told) = async_channel::bounded(1);
        save_after_others(move || {
            // Held only to read and to write it, never while the disk works.
            let kept = || saved.lock().unwrap_or_else(|broken| broken.into_inner());
            let before = kept().clone();
            let now = preferences::change(&path, &before, &after);
            // Tried again with the next change, if it couldn't be.
            if now.is_ok() {
                *kept() = after;
            }
            let _ = tells.try_send(now);
        });
        let taken = prefs.clone();
        cx.spawn_in(w, async move |this, cx| {
            let Ok(saved) = told.recv().await else {
                return;
            };
            let _ = this.update(cx, |s, cx| match saved {
                Ok(saved) => {
                    // With what another window changed, unless there's been
                    // another change here since. This one's size is its own.
                    let mut saved = saved;
                    saved.window_size = s.preferences.window_size;
                    if s.preferences == taken && saved != taken {
                        s.set_saved_preferences(saved.clone());
                        s.share_preferences(saved, cx);
                    }
                }
                Err(e) => {
                    s.trouble = Some(format!("Couldn’t save settings — {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
        self.share_preferences(prefs, cx);
    }
    /// The settings are saved as they are here.
    fn set_saved_preferences(&self, prefs: preferences::Preferences) {
        let saved = self.saved_preferences.lock();
        *saved.unwrap_or_else(|broken| broken.into_inner()) = prefs;
    }
    fn share_preferences(&mut self, prefs: preferences::Preferences, cx: &mut Context<Self>) {
        // The other pane of a split view takes the same preferences.
        if let Some(other) = self.other_pane() {
            let shared = prefs.clone();
            other.update(cx, |o, cx| o.apply_preferences(shared, cx));
        }
        self.apply_preferences(prefs, cx);
    }
    /// Takes preferences already saved: their names, previews and orders.
    fn apply_preferences(&mut self, prefs: preferences::Preferences, cx: &mut Context<Self>) {
        self.show_extensions = prefs.show_extensions;
        // Hiding drops visible previews to type tiles; showing reuses the
        // retained images and requests the rest as tiles render.
        let thumbnails_changed = prefs.hide_thumbnails != self.preferences.hide_thumbnails;
        self.preferences = prefs;
        if thumbnails_changed {
            self.clear_previews(cx);
        }
        let order = self
            .preferences
            .for_location(&self.here.path, self.is_trash(&self.here.path));
        let refresh = self.here.sort != order.key || self.here.reversed != order.reversed;
        if refresh {
            self.here.sort = order.key;
            self.here.reversed = order.reversed;
            // The view follows the selection into its new place.
            let tab = self.here();
            self.sort_follow = tab
                .focus
                .clone()
                .filter(|name| tab.selected.contains_key(name))
                .or_else(|| {
                    self.order
                        .iter()
                        .map(|&i| &self.entries[i].name)
                        .find(|name| tab.selected.contains_key(*name))
                        .cloned()
                });
            self.reconcile(false);
        }
        cx.notify();
    }
    /// At phone width, slides the next page in from `side` (see
    /// `view::PageSlide`) over the page shown now; elsewhere, or without
    /// animations, it appears at once.
    pub(crate) fn slide_page(&mut self, side: f32) {
        self.start_slide(side, self.browse_root)
    }
    /// As `slide_page`, the page shown now being Browse's list if `list`.
    pub(crate) fn start_slide(&mut self, side: f32, list: bool) {
        if self.slide_held {
            return;
        }
        if side == 0. {
            self.tab_turns = self.tab_turns.wrapping_add(1);
        }
        self.page_slide = (self.phone && self.animations).then(|| {
            let old = if side == 0. {
                None
            } else if self.here().recent {
                Some(view::OldPage::Recent)
            } else if list {
                Some(view::OldPage::Browse)
            } else {
                Some(view::OldPage::Folder {
                    snapshot: Box::new(self.capture_directory()),
                    title: self.page_title(),
                })
            };
            view::PageSlide::new(side, old)
        });
        if self.page_slide.is_some() && side != 0. {
            // The page coming in has a header of its own, whose edge starts
            // at the top; the old one's goes with it.
            self.header_fade.retarget(0., false);
        }
    }
    fn go(&mut self, path: PathBuf, navigation: Navigation, cx: &mut Context<Self>) {
        // Going anywhere leaves Browse's list of places, and the start.
        let from_list = std::mem::replace(&mut self.browse_root, false);
        self.at_start = false;
        self.list_over = false;
        self.arriving = None;
        // Wherever it was asked for from, it's the one the user means.
        let path = outside::reach(&path).into_owned();
        if path == self.here().path && !self.here().recent {
            if from_list {
                self.start_slide(1., true);
                self.browse_base = self.here().history.back_len();
            }
            return;
        }
        let back = !from_list
            && (navigation == Navigation::Back
                || navigation == Navigation::Open && self.here().path.starts_with(&path));
        self.start_slide(if back { -1. } else { 1. }, from_list);
        let order = self.preferences.for_location(&path, self.is_trash(&path));
        if self.here().recent {
            self.stop_recent_updates();
        }
        let recent_over_list = self.recent_over_list;
        let page = self.page_left();
        let tab = self.here_mut();
        tab.sort = order.key;
        tab.reversed = order.reversed;
        let old = tab.visit(recent_over_list, page);
        tab.recent = false;
        let child = tab
            .path
            .strip_prefix(&path)
            .ok()
            .and_then(|rel| rel.components().next())
            .map(|c| c.as_os_str().to_owned());
        tab.history.record(old, navigation);
        let depth = tab.history.back_len();
        tab.automatic_selection = None;
        tab.path = path;
        tab.focus = child;
        // Back from here leads to the list again.
        if from_list {
            self.browse_base = depth;
        }
        let keyboard = self.keyboard;
        let tab = self.here_mut();
        tab.select_focus_on_load = keyboard;
        tab.anchor = None;
        tab.selected.clear();
        tab.query.clear();
        tab.scroll = Default::default();
        self.leave_select();
        // A new directory is a new activation context, including quick returns.
        self.last_activation = None;
        self.reload(cx);
        self.change_watch();
    }
    fn open(&mut self, s: Surface, w: &mut Window, cx: &mut Context<Self>) {
        self.close_menu();
        self.band = None;
        if matches!(self.surface, Some(Surface::Search)) && !matches!(s, Surface::Search) {
            // A dialog over a search gives it back as it closes.
            if s.is_dialog() && self.showing_results() {
                self.quick_search = Some(SavedSearch {
                    path: self.here().path.clone(),
                    text: self.search_text.clone(),
                    recursive: self.search_recursive,
                    hits: self.search_hits.clone(),
                    status: self.search_status.clone(),
                    index: self.result_index,
                    typing: !self.focus.is_focused(w),
                    selected: self.chosen_results(),
                    select: self.select,
                });
            }
            self.edit_query(String::new());
        }
        self.name_error = None;
        self.details = None;
        self.details_task = None;
        self.folder_size = None;
        self.size_token = None;
        self.size_task = None;
        if let Surface::Inspect(entry) = &s
            && entry.directory
            && !entry.link
        {
            let path = self.here().path.join(&entry.name);
            let inode = entry.inode;
            let token = Arc::new(());
            let alive = Arc::downgrade(&token);
            self.size_token = Some(token);
            self.folder_size = Some(properties::Measured::Counting(Default::default()));
            let (tx, rx) = async_channel::unbounded();
            cx.background_executor()
                .spawn(async move {
                    let result = properties::measure(&path, inode, |total| {
                        let _ = tx.try_send(properties::Measured::Counting(total));
                        alive.strong_count() > 0
                    });
                    let _ = tx.try_send(match result {
                        Ok(total) => properties::Measured::Done(total),
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return,
                        Err(e) => properties::Measured::Failed(e.to_string()),
                    });
                })
                .detach();
            self.size_task = Some(cx.spawn(async move |this, cx| {
                while let Ok(measured) = rx.recv().await {
                    let open = this.update(cx, |s, cx| {
                        if matches!(&s.surface, Some(Surface::Inspect(e)) if e.inode == inode) {
                            s.folder_size = Some(measured);
                            cx.notify();
                        }
                    });
                    if open.is_err() {
                        break;
                    }
                }
            }));
        }
        if let Surface::InspectMany(entries) = &s {
            let here = self.here().path.clone();
            let folders = entries.iter().filter(|e| e.directory && !e.link).count();
            self.details = Some(Ok(properties::read_many(
                &here,
                folders,
                entries.len() - folders,
            )));
            let items: Vec<_> = entries
                .iter()
                .map(|e| (here.join(&e.name), e.inode, e.directory && !e.link))
                .collect();
            let token = Arc::new(());
            let alive = Arc::downgrade(&token);
            self.size_token = Some(token);
            self.folder_size = Some(properties::Measured::Counting(Default::default()));
            let (tx, rx) = async_channel::unbounded();
            cx.background_executor()
                .spawn(async move {
                    let result = properties::measure_many(&items, |total| {
                        let _ = tx.try_send(properties::Measured::Counting(total));
                        alive.strong_count() > 0
                    });
                    let _ = tx.try_send(match result {
                        Ok(total) => properties::Measured::Done(total),
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return,
                        Err(e) => properties::Measured::Failed(e.to_string()),
                    });
                })
                .detach();
            self.size_task = Some(cx.spawn(async move |this, cx| {
                while let Ok(measured) = rx.recv().await {
                    let open = this.update(cx, |s, cx| {
                        if matches!(&s.surface, Some(Surface::InspectMany(_))) {
                            s.folder_size = Some(measured);
                            cx.notify();
                        }
                    });
                    if open.is_err() {
                        break;
                    }
                }
            }));
        }
        if let Surface::Inspect(entry) = &s {
            let path = self.here().path.join(&entry.name);
            let inode = entry.inode;
            self.details_task = Some(cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { properties::read(&path, inode).map_err(|e| e.to_string()) })
                    .await;
                let _ = this.update(cx, |s, cx| {
                    if matches!(&s.surface,Some(Surface::Inspect(e)) if e.inode==inode) {
                        s.details = Some(result);
                        cx.notify();
                    }
                });
            }));
        }
        self.reset_search();
        self.search_text.clear();
        self.dialog_scroll = Default::default();
        self.dialog_serial = self.dialog_serial.wrapping_add(1);
        self.conflict_files = match &s {
            Surface::Conflict(transfer, names) => {
                let (sources, dest) = transfer.sources();
                ConflictFile::pair(&sources, &dest, names)
            }
            _ => None,
        };
        let initial = match &s {
            Surface::Location => Some(jellyfiche_core::navigation::local_input(&outside::shown(
                &self.here().path,
            ))),
            Surface::Search => Some(self.here().query.clone()),
            Surface::NewFolder => Some(String::new()),
            Surface::NewFile => Some("Untitled.txt".into()),
            Surface::Compress(items, _) => Some(if items.len() == 1 {
                names::label(&items[0].0)
            } else {
                "Archive".into()
            }),
            Surface::Rename(e) => Some(e.name.to_str().unwrap_or("").into()),
            Surface::Unlock(_) | Surface::ArchivePassword(..) => Some(String::new()),
            _ => None,
        };
        let search_placeholder = match &s {
            Surface::Search => Some(format!("Search {}", self.page_title())),
            Surface::ArchivePassword(..) => Some("Enter password".to_owned()),
            _ => None,
        };
        // What screen readers call a dialog's field: the dialog says what
        // it's for, so the field is named for what's typed.
        let field_label = match &s {
            Surface::Rename(_) | Surface::NewFolder | Surface::NewFile => Some("Name"),
            Surface::Compress(..) => Some("Archive name"),
            Surface::Location => Some("Location"),
            Surface::Unlock(_) => Some("Passphrase"),
            Surface::ArchivePassword(..) => Some("Password"),
            _ => None,
        };
        self.field = initial.map(|v| {
            let selection_end = match &s {
                Surface::NewFile => v.len().saturating_sub(4),
                Surface::Rename(e) if !e.directory => Path::new(&v)
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .map(str::len)
                    .unwrap_or(v.len()),
                Surface::Rename(_) | Surface::Location | Surface::Compress(..) => v.len(),
                _ => 0,
            };
            cx.new(|cx| {
                let mut field = fields::new_field(
                    v,
                    selection_end,
                    matches!(s, Surface::Unlock(_) | Surface::ArchivePassword(..)),
                    cx,
                );
                // A search field says where it searches; a password field
                // asks for it.
                if let Some(placeholder) = &search_placeholder {
                    field.set_placeholder(placeholder.clone(), cx);
                }
                match field_label {
                    Some(label) => field.label(label),
                    None => field,
                }
            })
        });
        if matches!(s, Surface::Location) {
            self.location_field = self.field.clone();
        }
        self.field_watch = None;
        if matches!(
            s,
            Surface::Rename(_)
                | Surface::NewFolder
                | Surface::NewFile
                | Surface::Compress(..)
                | Surface::Unlock(_)
                | Surface::ArchivePassword(..)
        ) && let Some(field) = &self.field
        {
            self.field_watch = Some(cx.observe(field, |s, _, cx| {
                if s.name_error.take().is_some() {
                    cx.notify()
                }
            }));
        }
        if matches!(s, Surface::Search)
            && let Some(field) = &self.field
        {
            self.field_watch = Some(cx.observe(field, |s, field, cx| {
                let q = field.read(cx).text().to_string();
                if !field.read(cx).is_composing() && s.search_text != q {
                    s.edit_query(q.clone());
                    s.start_search(q, cx);
                    cx.notify()
                }
            }));
        }
        if let Surface::QuickLook(entry) = &s {
            self.show_quick(entry.clone(), 0, false, w, cx);
        }
        if let Some(field) = &self.field {
            field.read(cx).focus_handle(cx).focus(w)
        } else if matches!(s, Surface::Settings) {
            // Settings starts on its side list, at the page it shows.
            self.ring
                .handle(self.settings_page().id().into(), cx)
                .focus(w)
        }
        // Any other dialog takes the keyboard itself as it opens (Skaera's
        // dialogs: an alert with a destructive answer on its Cancel).
        if matches!(s, Surface::Search) && !self.here().query.is_empty() {
            self.start_search(self.here().query.clone(), cx);
        }
        self.surface = Some(s);
    }
    /// Closes the menu or whatever else is open. A dialog gives the focus
    /// back to what it was opened from (Skaera's dialogs); the search and the
    /// location leave it on the files.
    fn close(&mut self, w: &mut Window) {
        self.close_menu();
        let Some(surface) = self.surface.take() else {
            return;
        };
        if matches!(surface, Surface::Search) {
            self.edit_query(String::new());
        }
        if !surface.is_dialog() {
            self.focus.focus(w);
        }
        self.details_task = None;
        self.size_token = None;
        self.size_task = None;
        self.reset_search();
        self.field = None;
        self.field_watch = None;
    }
    fn reset_search(&mut self) {
        self.search_task = None;
        self.search_worker.cancel();
        // Picked among the results, the mode ends with them. Among the files
        // it stays: a dialog opening or closing over them ends up here too.
        if !self.search_hits.is_empty() {
            self.leave_select();
        }
        self.search_hits.clear();
        self.search_selected.clear();
        self.result_index = None;
        self.result_scroll = Default::default();
        self.search_status.clear();
    }
    fn start_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.reset_search();
        self.search_text = query.clone();
        if query.trim().is_empty() {
            return;
        }
        self.search_hits.extend(
            self.order
                .iter()
                .take(if self.search_recursive {
                    1000
                } else {
                    self.order.len()
                })
                .map(|&i| {
                    let e = &self.entries[i];
                    search::Hit {
                        path: PathBuf::from(&e.name),
                        inode: e.inode,
                        directory: e.directory,
                        link: e.link,
                    }
                }),
        );
        if !self.search_recursive {
            self.search_status =
                format!("{} — This folder", search::matches(self.search_hits.len()));
            return;
        }
        let mut seen: std::collections::HashSet<_> =
            self.search_hits.iter().map(|h| h.path.clone()).collect();
        self.search_status = "Searching…".into();
        let root = self.here().path.clone();
        let hidden = self.here().hidden;
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            let Ok(Some(results)) = this.update(cx, |s, cx| {
                match s.search_worker.start(root, query, hidden) {
                    Ok(rx) => Some(rx),
                    Err(e) => {
                        s.search_status = e.to_string();
                        cx.notify();
                        None
                    }
                }
            }) else {
                return;
            };
            while let Ok(msg) = results.recv().await {
                if this
                    .update(cx, |s, cx| {
                        match msg {
                            search::Update::Hits(batch) => {
                                for hit in batch {
                                    if s.search_hits.len() < 1000 && seen.insert(hit.path.clone()) {
                                        s.search_hits.push(hit);
                                    }
                                }
                            }
                            search::Update::Finished(status) => s.search_status = status,
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    fn launch(&mut self, e: Entry, ask: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.launch_path(self.here().path.join(e.name), e.inode, ask, w, cx)
    }
    /// Extracts the archive at `path` beside it, with `password` where one
    /// was asked for. One that's encrypted asks for its password, again if
    /// the one given was wrong, rather than failing.
    fn extract_archive(
        &mut self,
        path: PathBuf,
        inode: u64,
        password: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.viewing_trash() {
            return;
        }
        let (ask, asked) = async_channel::bounded::<bool>(1);
        let archive = path.clone();
        cx.spawn_in(w, async move |this, cx| {
            // Sent only when the archive asks for its password; the job's
            // end drops the sender otherwise.
            if let Ok(wrong) = asked.recv().await {
                // Once whatever else is open has been seen to.
                while this
                    .read_with(cx, |s, _| {
                        s.surface.as_ref().is_some_and(Surface::is_dialog)
                    })
                    .unwrap_or(false)
                {
                    let moment = std::time::Duration::from_millis(200);
                    cx.background_executor().timer(moment).await;
                }
                let _ = this.update_in(cx, |s, w, cx| {
                    s.open(Surface::ArchivePassword(archive, inode), w, cx);
                    if wrong {
                        s.name_error = Some("That password isn’t right. Try again.".into());
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        let cancel = self.cancel.clone();
        let title = format!(
            "Extracting {}",
            path.file_name().map(label).unwrap_or_default()
        );
        // The folder it becomes is added to the file history, so Recent
        // shows it: the one kind of folder Recent lists.
        let history = self
            .recent_file
            .clone()
            .filter(|_| self.file_history != Some(false))
            .filter(|_| !self.preferences.hidden_from_recent(&path));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        self.operation_with_feedback(
            title,
            Some("Archive extracted".into()),
            move || {
                let folder = extract::extract_with(&path, inode, password.as_deref(), || {
                    cancel.load(std::sync::atomic::Ordering::Acquire)
                })
                .inspect_err(|e| {
                    if let Some(wrong) = extract::password_needed(e) {
                        let _ = ask.try_send(wrong);
                    }
                })?;
                if let Some(file) = history {
                    // Losing the entry is no reason to fail the extraction.
                    let _ = recent::record(&file, &folder, "inode/directory", now);
                }
                Ok(())
            },
            cx,
        );
    }
    fn activate_file(&mut self, path: PathBuf, inode: u64, w: &mut Window, cx: &mut Context<Self>) {
        if !self.viewing_trash() && path.file_name().is_some_and(extract::supported) {
            self.extract_archive(path, inode, None, w, cx);
        } else if !self.viewing_trash() && path.file_name().is_some_and(file_types::disk_image) {
            // A disk image is attached and mounted, and opens like a drive.
            self.open(Surface::Image(path), w, cx);
        } else {
            self.launch_path(path, inode, false, w, cx);
        }
    }
    fn launch_path(
        &mut self,
        path: PathBuf,
        inode: u64,
        ask: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(all(test, feature = "ui-tests"))]
        if self.test_launches.is_some() {
            self.note_opened(path.clone(), cx);
            if let Some(log) = &mut self.test_launches {
                log.push((path, ask));
            }
            return;
        }
        let epoch = self.epoch;
        cx.spawn_in(w, async move |this, cx| {
            let opened = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { platform::launch(&path, inode, ask).await })
                .await;
            let _ = this.update_in(cx, |s, w, cx| match result {
                Ok(platform::Launch::Opened) => s.note_opened(opened, cx),
                Ok(platform::Launch::Program(file))
                    if s.epoch == epoch && matches!(s.surface, None | Some(Surface::Search)) =>
                {
                    s.open(Surface::Program(opened, Arc::new(file)), w, cx);
                }
                Ok(_) => {}
                Err(err) => {
                    s.trouble = Some(err.to_string());
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn viewing_trash(&self) -> bool {
        self.in_trash(&self.here().path)
    }
    fn in_trash(&self, path: &Path) -> bool {
        trash::root_of(path, self.trash_home.as_deref()).is_some()
    }
    /// Whether that's a Trash itself, rather than a folder in one.
    fn is_trash(&self, path: &Path) -> bool {
        trash::root_of(path, self.trash_home.as_deref()).as_deref() == Some(path)
    }
    /// Remove confirmed Trash payloads immediately; metadata scans must not gate feedback.
    fn animate_confirmed_trash(&mut self, completed: &[(PathBuf, u64)], cx: &mut Context<Self>) {
        self.trash_animation_path = None;
        let gone: std::collections::HashMap<_, _> = completed
            .iter()
            .filter(|(path, _)| path.parent() == Some(self.here().path.as_path()))
            .filter_map(|(path, inode)| path.file_name().map(|name| (name, *inode)))
            .collect();
        if !self
            .entries
            .iter()
            .any(|e| gone.get(e.name.as_os_str()) == Some(&e.inode))
        {
            return;
        }
        if self
            .here()
            .focus
            .as_ref()
            .is_some_and(|name| gone.contains_key(name.as_os_str()))
        {
            self.here_mut().select_after_removal = true;
        }
        let remaining = self
            .entries
            .iter()
            .filter(|e| gone.get(e.name.as_os_str()) != Some(&e.inode))
            .cloned()
            .collect();
        // Reconciliation already advanced the epoch. Later scan results can refine
        // the queued listing, but the first fade is scheduled in this UI update.
        if let Some((_, _, _, names)) = &mut self.removing {
            names.extend(gone.keys().map(|name| name.to_os_string()));
        }
        self.receive(self.epoch, ResultMsg::Done(Ok(remaining)), cx);
    }
    fn zoom(&self) -> f32 {
        self.chosen_zoom() * self.tile_fit
    }
    /// The zoom as it was set.
    fn chosen_zoom(&self) -> f32 {
        self.preferences.zoom() * design::BASE_ZOOM
    }
    /// List icons at the current zoom: 7/6 of their base size, so a 56 px
    /// row at 100% sits as comfortably as a grid tile does.
    fn list_zoom(&self) -> f32 {
        self.chosen_zoom() * 7. / 6.
    }
    /// A list row's height at the current zoom.
    fn list_row(&self) -> f32 {
        48. * self.list_zoom()
    }
    /// The grid's tile pitch at the current zoom.
    fn tile_size(&self) -> f32 {
        design::TILE * self.zoom()
    }
    /// The next file `by` on from `entry`, past any folders, for the quick
    /// view: in the results, over a search, in Recent, or in the folder. With
    /// its place there.
    fn in_filmstrip(entry: &Entry) -> bool {
        !entry.directory
            && !entry.link
            && matches!(
                file_types::icon(&file_types::type_key(&entry.name)),
                "image" | "video"
            )
    }

    fn quick_next(&self, entry: &Entry, by: i32) -> Option<(usize, Entry)> {
        let step = |mut at: usize, get: &dyn Fn(usize) -> Option<Entry>| {
            // Between two thumbnails, swiping and the arrow keys follow the
            // strip. Beyond its ends keep the ordinary file navigation.
            let media = Self::in_filmstrip(entry);
            let mut first = None;
            while let Some(next) = at.checked_add_signed(by as isize) {
                at = next;
                let Some(e) = get(at) else { break };
                if e.directory {
                    continue;
                }
                if !media || Self::in_filmstrip(&e) {
                    return Some((at, e));
                }
                if first.is_none() {
                    first = Some((at, e));
                }
            }
            first
        };
        if let Some(saved) = &self.quick_search {
            step(saved.index.unwrap_or(0), &|at| saved.entry(at))
        } else if self.here().recent {
            let path = Path::new(&entry.name);
            let at = self.recent_items.iter().position(|i| i.path == path)?;
            step(at, &|at| self.recent_items.get(at).map(Self::recent_entry))
        } else {
            step(self.visible_position(&entry.name)?, &|at| {
                self.entries.get(*self.order.get(at)?).cloned()
            })
        }
    }
    fn quick_media(&self) -> Vec<(usize, quick::Item)> {
        let count = if let Some(saved) = &self.quick_search {
            saved.hits.len()
        } else if self.here().recent {
            self.recent_items.len()
        } else {
            self.order.len()
        };
        (0..count)
            .filter_map(|at| {
                let entry = if let Some(saved) = &self.quick_search {
                    saved.entry(at)?
                } else if self.here().recent {
                    Self::recent_entry(&self.recent_items[at])
                } else {
                    self.entries[self.order[at]].clone()
                };
                if !Self::in_filmstrip(&entry) {
                    return None;
                }
                Some((at, self.quick_item(entry)))
            })
            .collect()
    }
    fn quick_beside(&self, entry: &Entry) -> [Option<quick::Item>; 2] {
        [-1, 1].map(|by| Some(self.quick_item(self.quick_next(entry, by)?.1)))
    }
    /// The quick view's told what's beside its file now that the folder's been
    /// listed again, unless one of those is being gone to.
    fn renew_beside(&mut self, cx: &mut Context<Self>) {
        let Some(quick) = self.quick.clone().filter(|_| self.relisted) else {
            return;
        };
        let Some(Surface::QuickLook(entry)) = &self.surface else {
            self.relisted = false;
            return;
        };
        let in_folder = self.quick_search.is_none() && !self.here().recent;
        if quick.read(cx).is_turning() {
            return;
        }
        // One that's gone from the folder keeps those it had.
        if in_folder && self.visible_position(&entry.name).is_some() {
            let beside = self.quick_beside(entry);
            let media = self.quick_media();
            quick.update(cx, |quick, cx| {
                quick.set_media(media);
                quick.neighbours(beside, cx)
            });
        }
        self.relisted = false;
    }
    fn quick_item(&self, entry: Entry) -> quick::Item {
        let path = self.here().path.join(&entry.name);
        let small = match self.previews.get(&entry.name) {
            Some(Preview::Image(small)) => Some(small.original.clone()),
            _ => None,
        };
        quick::Item {
            entry,
            path,
            fixed: self.viewing_trash(),
            small,
            leads: None,
        }
    }
    /// Where the picture of the file called `name` is, for the quick view to
    /// come out of and go back into, unless it's mostly out of sight or
    /// `searched` for.
    fn quick_origin(&self, name: &std::ffi::OsStr, searched: bool) -> Option<quick::Origin> {
        let bounds = *self.frame_bounds.borrow().get(name)?;
        let view = match self.here().recent {
            true => self.recent_scroll.handle.bounds(),
            false => self.here().scroll.0.borrow().base_handle.bounds(),
        };
        let seen = bounds.intersect(&view).size.height;
        (!searched && seen > bounds.size.height * 0.5).then(|| quick::Origin {
            bounds,
            // As a frame's corners are, at any size.
            radius: f32::from(bounds.size.width) / 8.,
        })
    }
    /// Shows `entry` in the quick view, `by` files on from the one there;
    /// `slides` unless a swipe has brought it already.
    fn show_quick(
        &mut self,
        entry: Entry,
        by: i32,
        slides: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let beside = self.quick_beside(&entry);
        let item = self.quick_item(entry);
        let open = self.quick.clone();
        let path = item.path.clone();
        self.quick_noted = None;
        match open.clone().filter(|quick| !quick.read(cx).is_closing()) {
            Some(quick) => {
                quick.update(cx, |quick, cx| {
                    quick.show(item, beside, by, slides, w, cx);
                });
                // One that's only gone past isn't noted.
                self.quick_noted = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(LOOKED).await;
                    let _ = this.update(cx, |s, cx| s.note_opened(path, cx));
                }));
            }
            None => {
                self.note_opened(path, cx);
                let (browser, ring) = (cx.entity().downgrade(), self.ring.clone());
                let from = self.quick_origin(&item.entry.name, self.quick_search.is_some());
                let media = self.quick_media();
                let quick = cx.new(|cx| {
                    let mut view = quick::QuickView::new(browser, ring, item, beside, from, w, cx);
                    view.set_media(media);
                    if let Some(gone) = &open {
                        view.turn_back(gone.read(cx));
                    }
                    view
                });
                if let Some(gone) = open {
                    gone.update(cx, |gone, cx| gone.drop_pictures(cx));
                }
                quick.read(cx).focus.clone().focus(w);
                self.quick = Some(quick);
            }
        }
    }
    /// How to save what was edited in the quick view, under its Save button.
    fn quick_save_menu(&mut self, cx: &mut Context<Self>) {
        let rows = vec![
            ("Save a copy".into(), Cmd::QuickSave { copy: true }),
            (
                "Replace the original".into(),
                Cmd::QuickSave { copy: false },
            ),
        ];
        self.quick_save_choices(rows, cx);
    }
    /// The menu of the file in the quick view, under its name.
    fn quick_menu(&mut self, cx: &mut Context<Self>) {
        let Some(Surface::QuickLook(entry)) = self.surface.clone() else {
            return;
        };
        let hit = self
            .quick_search
            .as_ref()
            .and_then(|saved| saved.hits.get(saved.index?).cloned());
        let of = match hit {
            Some(_) => MenuOf::Choices,
            None => {
                let targets = [(entry.name.clone(), entry.inode)].into();
                MenuOf::Context(Some(entry), targets)
            }
        };
        self.quick_menu_of(of, hit, cx);
    }
    /// Rereads Places (folders and bookmarks) off the render thread.
    fn reload_places(home: PathBuf, bookmarks: Option<PathBuf>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let places = cx
                .background_executor()
                .spawn(async move { places::discover(&home, bookmarks.as_deref()) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.found_places != places {
                    s.found_places = places;
                    s.filter_places();
                    cx.notify()
                }
            });
        })
        .detach();
    }
    /// Drops the standard folders turned off in Settings from the sidebar.
    fn filter_places(&mut self) {
        let preferences = &self.preferences;
        self.places = self
            .found_places
            .iter()
            .filter(|p| p.standard.is_none_or(|i| !preferences.place_hidden(i)))
            .cloned()
            .collect();
    }
    /// Whether `path` is already a sidebar place.
    fn is_place(&self, path: &Path) -> bool {
        path == self.home
            || outside::shown(path) == Path::new("/")
            || self.found_places.iter().any(|p| p.path == path)
    }
    /// The standard folder at `path`, if Settings hides it from the sidebar.
    fn hidden_place(&self, path: &Path) -> Option<usize> {
        let place = self.found_places.iter().find(|p| p.path == path)?;
        place.standard.filter(|i| self.preferences.place_hidden(*i))
    }
    /// Whether pinning `path`, if that's a folder, would put it in the sidebar.
    fn may_pin(&self, path: &Path) -> bool {
        !self.is_place(path) || self.hidden_place(path).is_some()
    }
    fn is_pinned(&self, path: &Path) -> bool {
        self.places.iter().any(|p| p.bookmark && p.path == path)
    }
    /// Puts back the search a dialog was opened from: the same text,
    /// results and selection, without searching again.
    fn restore_search(&mut self, saved: SavedSearch, w: &mut Window, cx: &mut Context<Self>) {
        self.search_recursive = saved.recursive;
        self.edit_query(saved.text.clone());
        self.open(Surface::Search, w, cx);
        self.reset_search();
        self.search_text = saved.text;
        self.search_hits = saved.hits;
        self.rename_hits();
        self.search_selected = saved.selected.into_iter().collect();
        if saved.select {
            self.select = true;
            self.reveal_select();
        }
        self.search_status = if saved.status == "Searching…" {
            search::matches(self.search_hits.len())
        } else {
            saved.status
        };
        self.result_index = saved
            .index
            .map(|at| at.min(self.search_hits.len().saturating_sub(1)));
        self.result_clicked = false;
        if !saved.typing {
            self.keyboard = true;
            self.focus.focus(w);
        }
        if let Some(at) = self.result_index {
            self.reveal_row(at / self.cols.max(1), true);
        }
        cx.notify();
    }
    /// Results in this folder itself take the names their files have now:
    /// one may have been renamed from the search.
    fn rename_hits(&mut self) {
        if self.search_hits.is_empty() {
            return;
        }
        let names: std::collections::HashSet<_> = self.entries.iter().map(|e| &e.name).collect();
        for hit in &mut self.search_hits {
            if hit.path.components().count() == 1
                && !names.contains(&hit.path.as_os_str().to_os_string())
                && let Some(e) = self.entries.iter().find(|e| e.inode == hit.inode)
            {
                hit.path = PathBuf::from(&e.name);
            }
        }
    }
    /// Shows `message` at the window's foot for a few seconds.
    fn flash(&mut self, message: String, cx: &mut Context<Self>) {
        self.report(message, NoticeExtra::default(), cx);
    }
    /// Shows that something couldn't be done, and why, until it's closed.
    fn failed(&mut self, message: &str, why: String, cx: &mut Context<Self>) {
        let extra = NoticeExtra {
            error: Some(why),
            ..Default::default()
        };
        self.report(message.to_owned(), extra, cx);
    }
    /// The folder that's open, and whether it's being searched.
    pub(crate) fn standing(&self) -> (PathBuf, bool) {
        let searching = matches!(self.surface, Some(Surface::Search));
        (self.here().path.clone(), searching)
    }
    /// What was asked for is ready at `path`: it's opened, unless something
    /// else was begun meanwhile, there or over it ([`Browser::standing`]).
    pub(crate) fn arrived(
        &mut self,
        path: PathBuf,
        name: &str,
        from: &(PathBuf, bool),
        cx: &mut Context<Self>,
    ) {
        let searching = matches!(self.surface, Some(Surface::Search));
        if (searching || self.surface.is_none()) && self.standing() == *from {
            // One it was opened from is done with.
            if searching {
                self.surface = None;
                self.edit_query(String::new());
                self.reset_search();
                (self.field, self.field_watch) = (None, None);
                self.refocus = true;
            }
            return self.go(path, Navigation::Open, cx);
        }
        self.flash(format!("{name} is ready"), cx);
    }
    /// Shows `message` at the window's foot until it's taken away
    /// ([`Browser::dismiss_notice`]): work under way, such as a mount.
    pub(crate) fn say(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = NoticeExtra::default();
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(skaera::widgets::Toast::new(message).stays(), cx)
        });
    }
    /// Shows `message` at the window's foot with `extra`: for a few
    /// seconds, its ring emptying meanwhile, longer while the pointer is on
    /// it; a failure until it's closed.
    fn report(&mut self, message: String, extra: NoticeExtra, cx: &mut Context<Self>) {
        // Something needs a look: it stays until it's closed.
        let failed = extra.error.is_some() || extra.skipped.is_some();
        // What it acted on, unless the message names it already.
        let detail = match (&extra.error, &extra.subject) {
            (Some(error), _) => error.lines().next().map(str::to_owned),
            (None, Some(subject)) => {
                let name = view::caption(&subject.entry, self.show_extensions);
                (!message.contains(&name)).then_some(name)
            }
            _ => None,
        };
        let mut toast = skaera::widgets::Toast::new(message).drain(!failed);
        toast = if failed {
            toast.failed()
        } else {
            toast.succeeded()
        };
        if let Some(detail) = detail {
            toast = toast.detail(detail);
        }
        match &extra.subject {
            // With the item's picture, a tick or an alert on it...
            Some(subject) => {
                toast = toast.picture(view::subject_picture(
                    cx.entity().downgrade(),
                    subject.clone(),
                ))
            }
            // ...without, the symbol says it.
            None => {
                toast = toast.icon(if failed {
                    "circle-alert"
                } else {
                    "circle-check"
                })
            }
        }
        if extra.undo {
            toast = toast.action("notice-undo", "Undo");
        }
        if failed {
            toast = toast.action("notice-details", "Details");
        }
        self.notice = extra;
        self.toasts.update(cx, |toasts, cx| toasts.push(toast, cx));
    }
    /// Takes the message at the window's foot away.
    fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = NoticeExtra::default();
        self.toasts.update(cx, |toasts, cx| toasts.dismiss_all(cx));
    }
    /// What the message at the window's foot says, if one shows.
    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn operation_message(&self, cx: &App) -> Option<String> {
        self.toasts
            .read(cx)
            .current()
            .map(|(_, toast)| toast.title().to_string())
    }
    /// The item a job about to start acts on: the first chosen in the
    /// folder, or the one in focus, with its picture; in the quick view, the
    /// file that shows.
    fn operation_subject(&self) -> Option<Subject> {
        let here = self.here();
        let shows = match &self.surface {
            Some(Surface::QuickLook(entry)) => Some(entry),
            _ => None,
        };
        let entry = shows
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| here.selected.get(&e.name) == Some(&e.inode))
            })
            .or_else(|| {
                let focus = here.focus.as_ref()?;
                self.entries.iter().find(|e| &e.name == focus)
            })?
            .clone();
        let mut previews = HashMap::default();
        if let Some(preview) = self.previews.get(&entry.name) {
            if let Preview::Folder(children, ..) = preview {
                for child in children {
                    let key = Path::new(&entry.name).join(&child.name).into_os_string();
                    if let Some(picture) = self.previews.get(&key) {
                        previews.insert(key, picture.clone());
                    }
                }
            }
            previews.insert(entry.name.clone(), preview.clone());
        }
        Some(Subject { entry, previews })
    }
    fn operation(
        &mut self,
        title: String,
        f: impl FnOnce() -> std::io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.operation_with_feedback(title, None, f, cx);
    }
    fn operation_with_feedback(
        &mut self,
        title: String,
        message: Option<String>,
        f: impl FnOnce() -> std::io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        // Numbered across the window, so a job handed to the other pane
        // keeps a number of its own there.
        static NEXT_JOB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // The pane the job reports to: this one, until a split view closes
        // over it and hands it on.
        let host = self.job_host.clone();
        let target = move |this: &WeakEntity<Browser>| -> WeakEntity<Browser> {
            host.borrow().clone().unwrap_or_else(|| this.clone())
        };
        let (target_a, target_b, target_c) = (target.clone(), target.clone(), target);
        // The job keeps the flag its closure captured; later jobs get their own.
        let cancel = std::mem::take(&mut self.cancel);
        let shared = progress::Shared::default();
        let undoing = matches!(title.as_str(), "Undoing" | "Redoing");
        // Undone in part, it couldn't be done again.
        if let Ok(mut state) = shared.lock() {
            state.asks = !undoing;
        }
        // What an undo acts on isn't what's chosen now: its card names no
        // item rather than the wrong one.
        let subject = if undoing {
            None
        } else {
            // Nor what a job doesn't name: one from the clipboard, another
            // app or a search acts on none of the folder's own.
            self.operation_subject().filter(|subject| {
                let several = title.contains(" items")
                    && !self.showing_results()
                    && !self.here().selected.is_empty();
                several || title.contains(&label(&subject.entry.name))
            })
        };
        let failure_title = title.clone();
        let done_subject = subject.clone();
        self.operations.push(Job {
            id,
            title,
            progress: shared.clone(),
            cancel,
            visible: false,
            subject,
        });
        self.busy = true;
        let cut = self.pending_cut.take();
        let created = self.pending_created.take();
        // An archive made or extracted names itself as it goes (a free name,
        // such as "photos (2)"): its progress records it.
        let planned = shared.clone();
        let history = self.undo_history.clone();
        let (progress, receipts) = async_channel::bounded(1024);
        // Show the card after a moment, then redraw while the job runs so its
        // bar and incoming items move.
        cx.spawn(async move |this, cx| {
            let mut first = true;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if first {
                        180
                    } else {
                        100
                    }))
                    .await;
                first = false;
                let running = target_a(&this)
                    .update(cx, |s, cx| {
                        let Some(job) = s.operations.iter_mut().find(|j| j.id == id) else {
                            return false;
                        };
                        job.visible = true;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !running {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(first) = receipts.recv().await {
                let mut completed = vec![first];
                while let Ok(next) = receipts.try_recv() {
                    completed.push(next);
                }
                if target_b(&this)
                    .update(cx, |s, cx| {
                        if completed.iter().any(|(path, _): &(PathBuf, u64)| {
                            path.parent() == Some(s.here().path.as_path())
                        }) {
                            s.reconcile(false);
                            s.animate_confirmed_trash(&completed, cx);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let (result, steps) = cx
                .background_executor()
                .spawn(async move {
                    let f = || jellyfiche_core::settle::job(f);
                    progress::run(&shared, || undo::capture_progress(f, progress))
                })
                .await;
            let completed_trash: Vec<_> = steps
                .iter()
                .filter_map(|step| match step {
                    undo::Step::Restore {
                        original, inode, ..
                    } => Some((original.clone(), *inode)),
                    _ => None,
                })
                .collect();
            undo::remember(&history, steps);
            let _ = target_c(&this).update(cx, |s, cx| {
                s.operations.retain(|j| j.id != id);
                s.busy = !s.operations.is_empty();
                if !s.busy {
                    s.job_items.clear();
                }
                s.reconcile(false);
                s.animate_confirmed_trash(&completed_trash, cx);
                if let Some(cut) = cut
                    && result.is_ok()
                {
                    if s.copy.as_ref().is_some_and(|v| v.same_payload(&cut)) {
                        s.copy = None;
                    }
                    if file_clipboard::ready(&mut cx.read_from_clipboard_async())
                        .flatten()
                        .and_then(|v| file_clipboard::Files::read(&v).ok())
                        .is_some_and(|v| v.same_payload(&cut))
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                    }
                }
                // A new folder or file takes the focus and selection, in view:
                // one asked for, or the archive made or the folder extracted.
                let created = created.or_else(|| {
                    let state = planned.lock().ok()?;
                    let item = state.items.iter().find(|i| i.zip.is_some())?;
                    Some(item.dir.join(&item.name))
                });
                // Otherwise what the job brought into this folder, as a paste
                // or a drop, is selected together, the first item focused.
                let arrived: Vec<OsString> = if created.is_none() && result.is_ok() {
                    planned
                        .lock()
                        .map(|state| {
                            state
                                .items
                                .iter()
                                .filter(|i| i.dir == s.here().path && !i.name.is_empty())
                                .map(|i| i.name.clone())
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if let Some(first) = arrived.first() {
                    let tab = s.here_mut();
                    tab.focus = Some(first.clone());
                    tab.selected.clear();
                    tab.automatic_selection = None;
                    tab.select_on_load = arrived;
                    tab.reveal_on_load = true;
                }
                if result.is_ok()
                    && let Some(created) = created
                    && created.parent() == Some(s.here().path.as_path())
                    && let Some(name) = created.file_name()
                {
                    let tab = s.here_mut();
                    tab.focus = Some(name.to_os_string());
                    tab.selected.clear();
                    tab.automatic_selection = None;
                    tab.select_focus_on_load = true;
                    tab.reveal_on_load = true;
                }
                // Results are taken off the list as they go to the trash: those
                // that didn't, or came back, are found again.
                let trashing = failure_title.ends_with(" to Trash");
                s.refind |= (undoing || trashing && result.is_err()) && s.showing_results();
                match result {
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                        s.notice = NoticeExtra::default();
                        s.toasts.update(cx, |toasts, cx| {
                            let toast = skaera::widgets::Toast::new("Cancelled").icon("x");
                            toasts.push(toast.drain(true), cx);
                        })
                    }
                    // An undo that found nothing left to undo did nothing,
                    // and says nothing.
                    Err(e) if undo::nothing_done(&e) => {}
                    // An archive asking for its password asks in a dialog
                    // (`extract_archive`), not as a failure.
                    Err(e) if extract::password_needed(&e).is_some() => {}
                    // Failed, it says so in the corner, the error in full a
                    // click away, until it's closed.
                    Err(e) => s.report(
                        format!("Couldn’t finish {}", lower_first(&failure_title)),
                        NoticeExtra {
                            subject: done_subject,
                            undo: false,
                            error: Some(e.to_string()),
                            skipped: None,
                        },
                        cx,
                    ),
                    Ok(()) => {
                        let undo = !undoing && undo::can_undo(&s.undo_history);
                        let skipped = planned
                            .lock()
                            .map(|mut state| std::mem::take(&mut state.skipped))
                            .unwrap_or_default();
                        if !skipped.is_empty() {
                            let count = skipped.len();
                            let were = if count == 1 { "was" } else { "were" };
                            s.report(
                                format!("{} {were} skipped", properties::items(count)),
                                NoticeExtra {
                                    undo,
                                    skipped: Some(skipped.into()),
                                    ..Default::default()
                                },
                                cx,
                            )
                        } else if let Some(message) = message {
                            s.report(
                                message,
                                NoticeExtra {
                                    subject: done_subject,
                                    undo,
                                    ..Default::default()
                                },
                                cx,
                            )
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    /// Whether a job is showing its card: items it brings in show in folders.
    fn visible_jobs(&self) -> impl Iterator<Item = &Job> {
        self.operations.iter().filter(|j| j.visible)
    }
}
/// `text` with its first letter in lower case, to follow other words:
/// "Moving 3 items" in "Couldn't finish moving 3 items".
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
/// A text file for Quick look, and whether there's more of it than that.
/// Refused if it looks binary.
fn quick_text(path: &Path) -> std::io::Result<(String, bool)> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    // Not waited for, should it be a pipe that nothing's put in.
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    // The start says what it is, without reading all of a large file.
    for part in [64 << 10, quick::TEXT_MOST - (64 << 10)] {
        let from = bytes.len();
        file.by_ref().take(part as u64).read_to_end(&mut bytes)?;
        if bytes[from..].contains(&0) {
            return Err(std::io::Error::other("This file isn’t text"));
        }
    }
    let cut = file.read(&mut [0])? > 0;
    if cut {
        // Not half a letter at the end.
        let tail = bytes.len() - 3;
        let begins = bytes[tail..].iter().rposition(|byte| byte & 0xc0 != 0x80);
        if let Some(from) = begins.map(|at| tail + at) {
            let half = std::str::from_utf8(&bytes[from..]).err();
            if half.is_some_and(|e| e.error_len().is_none()) {
                bytes.truncate(from);
            }
        }
    }
    Ok((String::from_utf8_lossy(&bytes).into_owned(), cut))
}
use ashpd::desktop::settings::ColorScheme;
/// The desktop's colour scheme and accent colour, waiting at most half a
/// second for the portal.
fn startup_appearance() -> (ColorScheme, Option<u32>) {
    let fallback = (ColorScheme::PreferDark, None);
    futures_lite::future::block_on(futures_lite::future::or(
        async {
            match ashpd::desktop::settings::Settings::new().await {
                Ok(settings) => (
                    settings
                        .color_scheme()
                        .await
                        .unwrap_or(ColorScheme::PreferDark),
                    settings
                        .accent_color()
                        .await
                        .ok()
                        .and_then(|c| accent_of(&c)),
                ),
                Err(_) => fallback,
            }
        },
        async {
            async_io::Timer::after(std::time::Duration::from_millis(500)).await;
            fallback
        },
    ))
}

/// The desktop's accent, unless it's one that can't be.
fn accent_of(colour: &ashpd::desktop::Color) -> Option<u32> {
    skaera::widgets::desktop::rgb((colour.red(), colour.green(), colour.blue()))
}

/// Settings on their way to the disk, the newest last.
static SAVING: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(None);

/// Saves on a thread, once what's being saved before it is.
fn save_after_others(save: impl FnOnce() + Send + 'static) {
    let mut held = SAVING.lock().unwrap_or_else(|broken| broken.into_inner());
    let before = held.take();
    let saving = std::thread::spawn(move || {
        if let Some(before) = before {
            let _ = before.join();
        }
        save();
    });
    // A test reads what's been saved straight away.
    #[cfg(test)]
    let saving = {
        let _ = saving.join();
        std::thread::spawn(|| ())
    };
    *held = Some(saving);
}
/// Waits for what was being saved as the window closed.
fn finish_saving() {
    let saving = SAVING.lock().ok().and_then(|mut held| held.take());
    if let Some(saving) = saving {
        let _ = saving.join();
    }
}

fn main() {
    // First, before anything starts a thread: when Jellyfiche runs as one of
    // Skaera's sandboxed image decoders, this decodes and never returns.
    skaera::sandbox::dispatch();
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if let Some(code) = jellyfiche_core::media::dispatch_worker(first.as_deref(), &mut args) {
        std::process::exit(code);
    }
    jellyfiche_core::linux::keep_little_memory();
    // The desktop asking for its file picker, over D-Bus.
    if first.as_deref() == Some(std::ffi::OsStr::new("--portal")) {
        return picker::run();
    }
    // Tells the desktop there's such a picker, which a Flatpak's own files can't.
    if first.as_deref() == Some(std::ffi::OsStr::new("--offer-picker")) {
        match picker::offer() {
            Ok(file) => println!("Added {}", file.display()),
            Err(error) => {
                eprintln!("Couldn't add the file picker: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--measure-search")) {
        let path = PathBuf::from(args.next().expect("fixture directory"));
        let query = args.next().expect("query").into_string().unwrap();
        let start = std::time::Instant::now();
        let mut worker = search::Search::default();
        let rx = worker.start(path, query, false).unwrap();
        let mut first = None;
        let mut paths = Vec::new();
        while let Ok(update) = rx.recv_blocking() {
            match update {
                search::Update::Hits(hits) => {
                    first.get_or_insert_with(|| start.elapsed().as_micros());
                    paths.extend(hits.into_iter().map(|h| h.path));
                }
                search::Update::Finished(status) => {
                    let elapsed = start.elapsed().as_micros();
                    assert_eq!(status, search::matches(paths.len()));
                    paths.sort_unstable();
                    println!("{} {} {}", first.unwrap_or(0), elapsed, paths.len());
                    for path in paths {
                        println!("{}", label(path.as_os_str()));
                    }
                    return;
                }
            }
        }
        panic!("search ended without completion")
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--measure-folder-preview")) {
        let path = PathBuf::from(args.next().expect("directory"));
        let start = std::time::Instant::now();
        let items =
            folder_preview::first_sorted(&path, false, sorting::Sort::Date, false, || false)
                .expect("read fixture");
        println!(
            "{} {:?}",
            start.elapsed().as_micros(),
            items.iter().map(|e| &e.name).collect::<Vec<_>>()
        );
        return;
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--measure-tile")) {
        let path = PathBuf::from(args.next().expect("media fixture"));
        let start = std::time::Instant::now();
        let image = media::decode(&path, || false).expect("decode fixture");
        let prepared = std::time::Instant::now();
        let pictures = std::hint::black_box(jobs::Pictures::from_pixels(image));
        println!(
            "{} {} {} {}",
            start.elapsed().as_micros(),
            prepared.elapsed().as_micros(),
            pictures.tile.width(),
            pictures.tile.height()
        );
        return;
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--measure-preview")) {
        let path = PathBuf::from(args.next().expect("fixture path"));
        let start = std::time::Instant::now();
        match media::decode(&path, || false) {
            Ok(image) => println!(
                "{} {} {}",
                start.elapsed().as_micros(),
                image.width(),
                image.height()
            ),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return;
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--measure")) {
        let p = PathBuf::from(args.next().expect("directory argument"));
        let start = std::time::Instant::now();
        let mut first = None;
        let items = catalog::list(
            &p,
            true,
            || false,
            |_| {
                first.get_or_insert(start.elapsed());
                true
            },
        )
        .unwrap();
        println!(
            "{}\t{}\t{}",
            items.len(),
            first.map_or(0, |x| x.as_micros()),
            start.elapsed().as_micros()
        );
        return;
    }
    let path = first
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"));
    let path = std::path::absolute(path).expect("working directory");
    let path = outside::reach(&outside::handed(path)).into_owned();
    jellyfiche_core::formerly::carry_over(
        jellyfiche_core::dirs::config_dir().as_deref(),
        jellyfiche_core::dirs::cache_dir().as_deref(),
        jellyfiche_core::dirs::state_dir().as_deref(),
    );
    let settings_path = preferences::path().ok();
    let preferences = settings_path.as_deref().map(preferences::load).transpose();
    let order = preferences
        .as_ref()
        .ok()
        .and_then(|p| p.as_ref())
        .map(|p| p.for_directory(&path))
        .unwrap_or_default();
    let hidden = preferences
        .as_ref()
        .ok()
        .and_then(|p| p.as_ref())
        .is_some_and(|p| p.show_hidden);
    let (width, height) = preferences
        .as_ref()
        .ok()
        .and_then(|p| p.as_ref())
        .and_then(|p| p.window_size)
        .unwrap_or(WINDOW_SIZE);
    let initial = jobs::InitialScan::configured(&path, order, hidden);
    // Read the colour scheme before the first frame, so a light desktop never
    // sees a dark flash; changes after this arrive through the portal.
    let (scheme, accent) = startup_appearance();
    // What a copy or extraction left half built when Jellyfiche last stopped
    // partway goes, off the main thread.
    if let Some(state) = jellyfiche_core::dirs::state_dir() {
        let _ = leftovers::set_record_path(state.join("jellyfiche/staging"));
        std::thread::spawn(|| {
            leftovers::clear();
            jellyfiche_core::drop_strips();
        });
    }
    // Screen readers reach Jellyfiche through AccessKit; SKAERA_NO_A11Y turns that
    // off, should it ever misbehave.
    let app = Application::new();
    let app = if std::env::var_os("SKAERA_NO_A11Y").is_some() {
        app.inaccessible()
    } else {
        app
    };
    app.with_assets(design::Assets).run(move |cx: &mut App| {
        let ui_font = design::register_fonts(cx);
        skaera::widgets::Style::for_scheme(
            ui_font.clone(),
            scheme != ColorScheme::PreferDark,
            accent.unwrap_or(design::DEFAULT_ACCENT),
        )
        .install(cx);
        fields::sync_style(cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.open_window(window_options((width, height), cx), move |w, cx| {
            cx.new(|cx| {
                let mut browser = Browser::with_scan(path, initial, w, cx);
                browser.recent_file = recent::file();
                browser.recent_sandboxes = recent::histories(&browser.home)
                    .into_iter()
                    .skip(1)
                    .collect();
                browser.recent_downloads = jellyfiche_core::dirs::download_dir();
                browser.gio = Some("gio".into());
                browser.look_about(cx);
                browser.settings_path = settings_path;
                match preferences {
                    Ok(value) => {
                        browser.preferences = value.unwrap_or_default();
                        browser.set_saved_preferences(browser.preferences.clone());
                        browser.show_extensions = browser.preferences.show_extensions;
                    }
                    Err(err) => browser.open(
                        Surface::Notice(format!("Couldn’t read settings — {err}")),
                        w,
                        cx,
                    ),
                }
                browser.ui_font = ui_font;
                browser
            })
        })
        .expect("open native Wayland window");
    });
    finish_saving();
}

/// The name the desktop knows Jellyfiche by: its desktop entry's, and its Flatpak's.
pub(crate) const APP_ID: &str = "io.github.Mars7x.Jellyfiche";

/// How large a window is before it has been made another size.
pub(crate) const WINDOW_SIZE: (u32, u32) = (1024, 720);

/// What a window of Jellyfiche is opened with, this large.
pub(crate) fn window_options((width, height): (u32, u32), cx: &App) -> WindowOptions {
    WindowOptions {
        app_id: Some(APP_ID.into()),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(320.), px(320.))),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width as f32), px(height as f32)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Jellyfiche".into()),
        }),
        ..Default::default()
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod ui_tests;
