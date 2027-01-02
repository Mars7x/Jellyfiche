//! The save form: a name, and where it goes, under Cancel and Save. Another
//! folder slides the folders in over it, with the name kept.
use super::{DEPTH, Picker, Place, request::Ask, view};
use skaera::widgets::{
    ActionRow, Button, HeaderBar, MenuButton, PreferencesGroup, Style, SwitchRow,
    icons::icon,
    navigation::{NavigationPage, page_title},
    style::{size, text},
};
use skaera::{prelude::*, *};
use std::path::{Path, PathBuf};

const PADDING: f32 = 20.;
const TOP: f32 = 8.;
const GAP: f32 = 16.;
/// A row and the line over it.
const ROW: f32 = skaera::widgets::preferences::ROW_HEIGHT + 1.;

const HEADING: f32 = 26.;
/// The least it is, for the folders to have room in its place.
const LEAST: f32 = 440.;
/// How many folders it offers.
pub(super) const FOLDERS: usize = 4;

/// How tall the window is with `folders` to offer.
pub(super) fn height(ask: &Ask, folders: usize) -> f32 {
    let list = |rows: usize| ROW * rows as f32 + GAP;
    let tall = size::header_height(false)
        + TOP
        + HEADING
        + skaera::widgets::input::entry::field_height(false)
        + GAP
        + HEADING
        + list(folders + 1)
        + if ask.choices.is_empty() {
            0.
        } else {
            list(ask.choices.len())
        }
        + PADDING
        - GAP;
    tall.max(LEAST)
}

impl Picker {
    /// The name, with the file type in it where there's more than one.
    pub(super) fn name_field(
        &self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let mut entry =
            skaera::widgets::Entry::new("file-name", self.name.clone()?).focus_ring(&self.ring);
        if self.ask.filters.len() > 1 {
            let filter = &self.ask.filters[self.ask.filter];
            let label = filter
                .extension()
                .map_or_else(|| filter.name.clone(), |extension| extension.to_uppercase());
            entry = entry.suffix(
                MenuButton::new("file-type")
                    .label(label)
                    .menu_label("File type")
                    .role(skaera::widgets::ButtonRole::Flat)
                    .menu(self.types_menu(cx))
                    // As far from the field's end as the name is from its start.
                    .wrap(|button| button.mr(-px(12.)))
                    .build(style, window, cx),
            );
        }
        Some(entry.build(style, cx))
    }

    pub(super) fn save_card(
        &mut self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> NavigationPage {
        let cancel = Button::new("save-card-cancel")
            .form_cancel()
            .label("Cancel")
            .on_click(cx.listener(|s, _, window, cx| s.cancel(window, cx)));
        let cancel_radius = cancel.radius();
        let cancel = self
            .ring
            .control(
                cancel.build(style),
                "save-card-cancel".into(),
                cancel_radius,
                cx,
            )
            .debug_selector(|| "cancel".into());
        let save = Button::new("save-card-accept")
            .form_action()
            .label(self.ask.accept.clone())
            .disabled(!self.can_finish(cx))
            .on_click(cx.listener(|s, _, window, cx| s.finish(window, cx)));
        let save_radius = save.radius();
        let save = self
            .ring
            .control(
                save.build(style),
                "save-card-accept".into(),
                save_radius,
                cx,
            )
            .debug_selector(|| "accept".into());
        // Cancel closes it, so there's no Close beside Save.
        let header = HeaderBar::new("form-header")
            .start_buttons(false)
            .end_buttons(false)
            .gap(px(8.))
            .start(cancel)
            .title(page_title("picker-title", self.ask.title.clone(), style))
            .end(save);
        let rows: Vec<_> = self
            .folders
            .iter()
            .enumerate()
            .map(|(at, path)| self.folder_row(at, path, style, cx))
            .collect();
        let another = ActionRow::new("Another folder")
            .id("another-folder")
            .prefix(icon("folder", 16.).text_color(style.muted))
            .on_click(cx.listener(|s, _, window, cx| s.browse_to_save(window, cx)))
            .build(style);
        let folders = PreferencesGroup::new()
            .heading("Save in")
            .rows(rows)
            .row(another);
        let name = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    // Over the field as a group's heading is over its rows.
                    .px(px(4.))
                    .text_size(text::SECONDARY.px())
                    .text_color(style.muted)
                    .child("Name"),
            )
            .children(self.name_field(style, window, cx));
        // In a window too short for it all, this scrolls and Save stays.
        let mut content = div()
            .id("save-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(PADDING))
            .pt(px(TOP))
            .pb(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(name)
            .child(folders.build(style));
        if !self.ask.choices.is_empty() {
            content = content.child(self.choice_rows(style, window, cx).build(style));
        }
        NavigationPage::new("form", self.ask.title.clone())
            .header(header)
            .content(content)
    }

    fn folder_row(
        &self,
        at: usize,
        path: &Path,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let place = self.setup.places.iter().find(|place| place.path == path);
        let (name, symbol) = match place {
            _ if path == self.setup.home => ("Home".into(), "house"),
            Some(place) => (place.name.clone(), place.icon),
            None => (crate::names::folder(path), "folder"),
        };
        let to: PathBuf = path.to_owned();
        let chosen = path == self.folder;
        ActionRow::new(name)
            .id(format!("save-in-{at}"))
            .prefix(icon(symbol, 16.).text_color(style.muted))
            .ticked(chosen)
            .on_click(cx.listener(move |s, _, _, cx| {
                s.folder = to.clone();
                cx.notify();
            }))
            .build(style)
            .when(chosen, |row| {
                row.debug_selector(move || format!("saving-in-{at}"))
            })
    }

    /// The app's own settings, a row each.
    fn choice_rows(
        &self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PreferencesGroup {
        let mut group = PreferencesGroup::new();
        for (at, choice) in self.ask.choices.iter().enumerate() {
            let id = choice.id.clone();
            let name = format!("choice-row-{at}");
            if choice.options.is_empty() {
                let row = SwitchRow::new(name, choice.label.clone(), choice.value == "true")
                    .on_toggle(cx.listener(move |s, on: &bool, _, cx| {
                        s.set_choice(&id, if *on { "true" } else { "false" }, cx)
                    }));
                group = group.row(row.build(style));
                continue;
            }
            let value = choice.options.iter().find(|(id, _)| *id == choice.value);
            let menu = skaera::widgets::Menu::new().items(view::choice_items(at, choice, cx));
            let button = MenuButton::new(format!("choice-menu-{at}"))
                .label(value.map(|(_, label)| label.clone()).unwrap_or_default())
                .menu_label(choice.label.clone())
                .menu(menu)
                .build(style, window, cx);
            let row = ActionRow::new(choice.label.clone()).id(name).suffix(button);
            group = group.row(row.build(style));
        }
        group
    }

    /// Another folder: the folders slide in over the form, from Home.
    pub(super) fn browse_to_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card = false;
        self.files_shown = true;
        self.back.clear();
        self.forward.clear();
        self.depth = DEPTH;
        self.run += 1;
        self.arrive(Place::Folder(self.setup.home.clone()), window, cx);
    }
    /// Back to the form, the folder on it as it was.
    pub(super) fn show_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card = true;
        self.searching = false;
        self.focus_name(window, cx);
        cx.notify();
    }
    /// Back to the form, to save in `folder`, which is then one it offers.
    pub(super) fn save_in(
        &mut self,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(folder) = folder {
            if !self.folders.contains(&folder) {
                self.folders.insert(0, folder.clone());
                self.folders.truncate(FOLDERS);
            }
            self.folder = folder;
        }
        self.show_form(window, cx);
    }
}
