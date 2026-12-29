//! Dialogs over the window, and their departure: every one Skaera's
//! (`Dialog`, `AlertDialog`, `ShortcutsDialog`), its words and answers
//! Jellyfiche's.
use super::*;
use crate::ShownDialog;
use jellyfiche_core::progress::Doing;
use skaera::widgets::motion::{self, Phase};
use skaera::widgets::{
    ActionRow, AlertDialog, Button, ButtonRole, CheckRow, ComparedFile, Dialog, PreferencesGroup,
    ResponseAppearance, ShortcutsDialog,
};

impl Browser {
    /// The quick view, covering the window. It opens and closes by itself.
    pub(super) fn quick_view(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let quick = self.quick.clone()?;
        let (phone, touch, keyboard) = (self.phone, self.touch, self.keyboard);
        quick.update(cx, |quick, cx| {
            (quick.phone, quick.touch, quick.keyboard) = (phone, touch, keyboard);
            // On its way back, the folder under it can be used already.
            let quick = motion::layer(cx.entity()).inert(quick.is_closing());
            let place = div().absolute().inset_0().child(quick);
            Some(place.into_any_element())
        })
    }

    pub(super) fn dialog_copy(&self, s: &Surface) -> (&'static str, String) {
        match s {
            Surface::Inspect(_) | Surface::InspectMany(_) => ("Properties", String::new()),
            Surface::Location => ("Location", String::new()),
            Surface::Search => ("Search", String::new()),
            Surface::NewFolder => ("New folder", String::new()),
            Surface::NewFile => (
                "New file",
                "Create an empty file. Keep .txt for a text file, or choose another extension."
                    .into(),
            ),
            Surface::Rename(e) => ("Rename", label(&e.name)),
            Surface::BatchRename => (
                "Rename items",
                self.batch
                    .as_ref()
                    .map(|b| format!("{} items", properties::grouped(b.items.len() as u64)))
                    .unwrap_or_default(),
            ),
            Surface::Settings => ("Settings", String::new()),
            Surface::Compress(items, _) => (
                "Compress",
                format!(
                    "Create an archive from {} selected {} in this folder.",
                    properties::grouped(items.len() as u64),
                    crate::names::items_word(items.len())
                ),
            ),
            Surface::Notice(m) => ("File operation", m.clone()),
            Surface::CloseBusy => (
                "Close Jellyfiche?",
                "A file operation is still running.".into(),
            ),
            Surface::About => ("About Jellyfiche", String::new()),
            Surface::Shortcuts => ("Keyboard shortcuts", String::new()),
            Surface::QuickLook(_) => ("Quick look", String::new()),
            Surface::Login => (
                "Log in",
                self.login
                    .as_ref()
                    .map(|l| format!("{} asks who is connecting.", l.uri))
                    .unwrap_or_default(),
            ),
            Surface::Question(_, _, text, _) => ("Connect to server", text.clone()),
            Surface::ArchivePassword(path, _) => (
                "Password required",
                format!(
                    "“{}” is password-protected.",
                    path.file_name().map(label).unwrap_or_default()
                ),
            ),
            Surface::Unlock(id) => (
                "Unlock drive",
                format!(
                    "Enter the passphrase for {}.",
                    self.drives
                        .iter()
                        .find(|d| &d.id == id)
                        .map_or_else(|| "this drive".into(), |d| format!("“{}”", d.name))
                ),
            ),
            Surface::Conflict(transfer, names) => {
                let folder = transfer
                    .sources()
                    .1
                    .file_name()
                    .map_or_else(|| "this folder".into(), |n| format!("“{}”", label(n)));
                match &names[..] {
                    [one] => (
                        "Item already exists",
                        format!(
                            "“{}” is already in {folder}. Replacing moves the existing one to Trash.",
                            label(one)
                        ),
                    ),
                    [first, rest @ ..] => (
                        "Items already exist",
                        format!(
                            "“{}” and {} more are already in {folder}. Replacing moves the existing ones to Trash.",
                            label(first),
                            rest.len()
                        ),
                    ),
                    [] => ("Items already exist", String::new()),
                }
            }
            Surface::Skip(_, problem) => (
                if problem.moving {
                    "Can’t move an item"
                } else {
                    "Can’t copy an item"
                },
                "Skip it to carry on with the rest.".into(),
            ),
            Surface::Skipped(items) => (
                "Skipped items",
                match items.first().map(|item| item.doing) {
                    Some(Doing::Moving) => {
                        "Everything else was moved. These are still where they were."
                    }
                    Some(Doing::Extracting) => "Everything else was extracted. These weren’t.",
                    _ => "Everything else was copied. These weren’t.",
                }
                .into(),
            ),
            Surface::Program(path, _) => (
                "Run this program?",
                format!(
                    "Only run programs you trust. This one can change your files.\n\n{}",
                    path.display()
                ),
            ),
            Surface::Image(path) => (
                "Mount this disk image?",
                format!("Only mount images you trust.\n\n{}", path.display()),
            ),
            Surface::EmptyTrash(plan) => (
                "Empty Trash?",
                format!(
                    "Permanently delete {} and {} contents from this Trash location? This cannot be undone.",
                    properties::items(plan.entries.len()),
                    if plan.entries.len() == 1 {
                        "its"
                    } else {
                        "their"
                    },
                ),
            ),
        }
    }

    /// The dialog open, or fading out as it was (Skaera's `Presence`).
    pub(super) fn dialogs(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self
            .surface
            .as_ref()
            .filter(|surface| surface.is_dialog() && !matches!(surface, Surface::QuickLook(_)))
            .map(|surface| ShownDialog {
                surface: surface.clone(),
                field: self.field.clone(),
                serial: self.dialog_serial,
            });
        self.dialog.sync(open.as_ref(), self.animations);
        let (shown, phase) = self
            .dialog
            .shown()
            .map(|(shown, phase)| (shown.clone(), phase))?;
        Some(self.overlay(shown, phase, w, cx))
    }

    /// What a dialog's button does: `cmd`, while the dialog's still open.
    pub(super) fn act(
        &self,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let browser = cx.entity().downgrade();
        move |w, cx| {
            let _ = browser.update(cx, |s, cx| {
                if s.surface.is_some() {
                    s.dispatch(cmd.clone(), w, cx)
                }
            });
        }
    }

    fn overlay(
        &mut self,
        shown: ShownDialog,
        phase: Phase,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ShownDialog {
            surface: s,
            field,
            serial,
        } = shown;
        let (title, msg) = self.dialog_copy(&s);
        let style = dialog_style();
        let close = self.act(Cmd::Close, cx);
        let dialog = match &s {
            Surface::Settings => self.settings_dialog(phase, w, cx),
            Surface::About => self.about_dialog(title, phase, w, cx),
            Surface::Shortcuts => ShortcutsDialog::new("dialog-surface")
                .sections(crate::shortcuts::sections())
                .sheet(self.phone)
                .phase(phase)
                .touch(self.touch)
                .focus_ring(&self.ring)
                .on_close(close)
                .into_any_element(),
            Surface::Notice(_)
            | Surface::CloseBusy
            | Surface::Program(..)
            | Surface::Image(_)
            | Surface::EmptyTrash(_)
            | Surface::Conflict(..)
            | Surface::Question(..)
            | Surface::Skip(..)
            | Surface::Skipped(_)
            | Surface::ArchivePassword(..) => self.alert(&s, field, title, msg, phase, w, cx),
            // It isn't a dialog's to draw.
            Surface::QuickLook(_) => div().into_any_element(),
            Surface::Inspect(_) | Surface::InspectMany(_) => {
                self.info_dialog(&s, title, msg, phase, w, cx)
            }
            _ => self.form_dialog(&s, field, title, msg, phase, &style, w, cx),
        };
        // Each dialog opened is drawn under an id of its own, so one opened
        // as another closes takes the keyboard as it comes, as the first
        // did (Skaera's dialog takes it once, kept under its id).
        div()
            .id(("dialog", serial))
            .absolute()
            .inset_0()
            .child(dialog)
            .into_any_element()
    }

    /// A question to answer: Skaera's `AlertDialog`, its answers Jellyfiche's
    /// commands.
    #[allow(clippy::too_many_arguments)]
    fn alert(
        &self,
        s: &Surface,
        field: Option<Entity<TextInput>>,
        title: &'static str,
        msg: String,
        phase: Phase,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use ResponseAppearance::{Default as Plain, Destructive, Suggested};
        let mut answers: Vec<(SharedString, &str, ResponseAppearance, Cmd)> = Vec::new();
        let mut alert = AlertDialog::new("dialog-surface", title);
        let mut default = None;
        let mut close = "dismiss";
        match s {
            Surface::Notice(_) => {
                answers.push(("dismiss".into(), "Close", Plain, Cmd::Close));
                default = Some("dismiss");
            }
            Surface::CloseBusy => {
                answers.push(("dismiss".into(), "Keep open", Plain, Cmd::Close));
                answers.push((
                    "stop-and-close".into(),
                    "Stop and close",
                    Destructive,
                    Cmd::StopAndClose,
                ));
                answers.push((
                    "close-when-done".into(),
                    "Close when done",
                    Suggested,
                    Cmd::CloseWhenDone,
                ));
                default = Some("close-when-done");
            }
            Surface::Program(path, file) => {
                answers.push(("dismiss".into(), "Cancel", Plain, Cmd::Close));
                answers.push((
                    "run-program".into(),
                    "Run",
                    Destructive,
                    Cmd::RunProgram(path.clone(), file.clone()),
                ));
            }
            Surface::Image(path) => {
                answers.push(("dismiss".into(), "Cancel", Plain, Cmd::Close));
                answers.push((
                    "mount-image".into(),
                    "Mount",
                    Destructive,
                    Cmd::MountImage(path.clone()),
                ));
            }
            Surface::EmptyTrash(plan) => {
                alert = alert.icon("trash-2");
                answers.push(("dismiss".into(), "Cancel", Plain, Cmd::Close));
                answers.push((
                    "empty-trash".into(),
                    "Empty Trash",
                    Destructive,
                    Cmd::ConfirmEmpty(plan.clone()),
                ));
            }
            Surface::Conflict(transfer, _) => {
                use crate::operations::Conflict;
                // Skip differs from Cancel only when other items can still go.
                if transfer.sources().0.len() > 1 {
                    answers.push((
                        "conflict-skip".into(),
                        "Skip",
                        Plain,
                        Cmd::Resolve(transfer.clone(), Conflict::Skip),
                    ));
                }
                answers.push((
                    "conflict-keep".into(),
                    "Keep both",
                    Plain,
                    Cmd::Resolve(transfer.clone(), Conflict::KeepBoth),
                ));
                answers.push((
                    "conflict-replace".into(),
                    "Replace",
                    Suggested,
                    Cmd::Resolve(transfer.clone(), Conflict::Replace),
                ));
                default = Some("conflict-replace");
                if let Some([existing, incoming]) = &self.conflict_files {
                    let side = |facts: &crate::ConflictFile, caption: &'static str| {
                        ComparedFile::new(caption, facts.size.clone(), facts.modified.clone())
                            .icon(facts.icon)
                            .newer(facts.newer)
                    };
                    alert = alert.compare(
                        side(existing, "Already there"),
                        side(
                            incoming,
                            if incoming.newer {
                                "Coming in, newer"
                            } else {
                                "Coming in"
                            },
                        ),
                    );
                }
            }
            // As GNOME's: the password between the question and its
            // answers, Extract the suggested one.
            Surface::ArchivePassword(..) => {
                answers.push(("dismiss".into(), "Cancel", Plain, Cmd::Close));
                answers.push(("extract".into(), "Extract", Suggested, Cmd::Apply));
                default = Some("extract");
                if let Some(field) = &field {
                    alert = alert.extra_child(
                        PasswordEntry::new("editor", field.clone())
                            .error(self.name_error.clone())
                            .touch(self.touch)
                            .focus_ring(&self.ring)
                            .build(&dialog_style(), w, cx),
                    );
                }
            }
            Surface::Skip(id, problem) => {
                use jellyfiche_core::progress::Answer;
                let alike = self.skip_alike;
                close = "skip-stop";
                answers.push((close.into(), "Stop", Plain, Cmd::Answer(*id, Answer::Stop)));
                answers.push((
                    "skip-retry".into(),
                    "Try again",
                    Plain,
                    Cmd::Answer(*id, Answer::Retry),
                ));
                answers.push((
                    "skip".into(),
                    "Skip",
                    Suggested,
                    Cmd::Answer(*id, Answer::Skip { alike }),
                ));
                default = Some("skip");
                let style = dialog_style();
                let browser = cx.entity().downgrade();
                let every = CheckRow::new("skip-alike", "Skip every item with this problem", alike)
                    .focus_ring(&self.ring)
                    .on_toggle(move |on, _, cx| {
                        let on = *on;
                        let _ = browser.update(cx, |s, cx| {
                            s.skip_alike = on;
                            cx.notify();
                        });
                    })
                    .build(&style, cx);
                alert = alert.extra_child(
                    PreferencesGroup::new()
                        .rows([
                            problem_row("skip-item", &problem.path, &problem.reason),
                            every.into_any_element(),
                        ])
                        .build(&style),
                );
            }
            Surface::Skipped(items) => {
                /// More than anyone reads: the rest are counted.
                const SHOWN: usize = 200;
                answers.push(("dismiss".into(), "Close", Plain, Cmd::Close));
                if items.iter().all(|item| item.doing != Doing::Extracting) {
                    answers.push((
                        "retry-skipped".into(),
                        "Try again",
                        Suggested,
                        Cmd::RetrySkipped(items.clone()),
                    ));
                }
                default = Some("dismiss");
                let mut rows: Vec<AnyElement> = items
                    .iter()
                    .take(SHOWN)
                    .enumerate()
                    .map(|(i, item)| {
                        problem_row(&format!("skipped-{i}"), &item.source, &item.reason)
                    })
                    .collect();
                if let Some(more) = items.len().checked_sub(SHOWN).filter(|more| *more > 0) {
                    rows.push(
                        ActionRow::new(format!("And {more} more"))
                            .id("skipped-more")
                            .build(&dialog_style())
                            .into_any_element(),
                    );
                }
                alert = alert.extra_child(
                    self.dialog_scroll
                        .attach(div().id("skipped-items"))
                        .max_h(px(280.))
                        .child(PreferencesGroup::new().rows(rows).build(&dialog_style())),
                );
            }
            Surface::Question(uri, login, question, choices) => {
                const IDS: [&str; 4] = [
                    "question-choice-0",
                    "question-choice-1",
                    "question-choice-2",
                    "question-choice-3",
                ];
                answers.push(("dismiss".into(), "Cancel", Plain, Cmd::Close));
                let choices = choices.iter().enumerate().take(IDS.len());
                // The dialog has its own Cancel.
                for (i, choice) in choices.filter(|(_, choice)| !choice.starts_with("Cancel")) {
                    let chosen = crate::network::Choice {
                        question: question.clone(),
                        chosen: i,
                    };
                    let cmd = Cmd::ConnectTo(uri.clone(), login.clone(), Some(chosen));
                    // None is what Enter does: trusting a server that isn't
                    // known, or no longer is who it was, is to be meant.
                    answers.push((IDS[i].into(), choice.as_str(), Plain, cmd));
                }
            }
            _ => unreachable!(),
        }
        let commands: Vec<(SharedString, Cmd)> = answers
            .iter()
            .map(|(id, _, _, cmd)| (id.clone(), cmd.clone()))
            .collect();
        let on_close = commands
            .iter()
            .find(|(id, _)| id == close)
            .map_or(Cmd::Close, |(_, cmd)| cmd.clone());
        let browser = cx.entity().downgrade();
        for (id, label, look, _) in answers {
            alert = alert.response(id, label.to_owned(), look);
        }
        alert
            .when(!msg.is_empty(), |alert| alert.body(msg))
            .when_some(default, |alert, id| alert.default_response(id))
            .close_response(close)
            .phase(phase)
            .touch(self.touch)
            .focus_ring(&self.ring)
            .on_response(move |id, w, cx| {
                let Some((_, cmd)) = commands.iter().find(|(answer, _)| answer == id) else {
                    return;
                };
                let _ = browser.update(cx, |s, cx| {
                    if s.surface.is_some() {
                        s.dispatch(cmd.clone(), w, cx)
                    }
                });
            })
            .on_close(self.act(on_close, cx))
            .into_any_element()
    }

    /// A form: Skaera's `Dialog` with Cancel and its action in its header,
    /// what it asks for under it.
    #[allow(clippy::too_many_arguments)]
    fn form_dialog(
        &mut self,
        s: &Surface,
        field: Option<Entity<TextInput>>,
        title: &'static str,
        msg: String,
        phase: Phase,
        style: &skaera::widgets::Style,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let action = match s {
            Surface::NewFolder | Surface::NewFile => "Create",
            Surface::Compress(..) => "Compress",
            Surface::Rename(_) | Surface::BatchRename => "Rename",
            Surface::Login => "Log in",
            Surface::Unlock(_) => "Unlock",
            _ => "Go",
        };
        // Nor is there anything to do while every name stays as it is.
        let batch_problem = matches!(s, Surface::BatchRename)
            && self.batch_plan(cx).is_some_and(|(names, problem)| {
                let items = self.batch.iter().flat_map(|batch| &batch.items);
                problem.is_some()
                    || self
                        .batch
                        .as_ref()
                        .is_some_and(|batch| batch.awaits_dates(cx))
                    || items.map(|item| &item.name).eq(&names)
            });
        let mut dialog = Dialog::new("dialog-surface")
            .title(title)
            .when(!msg.is_empty(), |dialog| dialog.description(msg.clone()))
            .cancel("Cancel")
            .action("apply", action, ResponseAppearance::Suggested)
            .action_enabled(self.name_error.is_none() && !batch_problem)
            .action_busy(matches!(s, Surface::Unlock(_)) && self.unlocking)
            .on_action(self.act(Cmd::Apply, cx))
            .on_close(self.act(Cmd::Close, cx))
            .sheet(self.phone)
            .phase(phase)
            .touch(self.touch)
            .focus_ring(&self.ring);
        if !msg.is_empty() {
            dialog = dialog.child(skaera::widgets::dialog::body(msg, style));
        }
        if matches!(s, Surface::BatchRename) {
            return dialog
                .child(self.batch_rename_body(w, cx))
                .into_any_element();
        }
        if matches!(s, Surface::Login) {
            return dialog.child(self.login_body(w, cx)).into_any_element();
        }
        if let Some(field) = &field {
            // A dialog's one field, its error (a name that can't be used)
            // under it; a drive's passphrase is a password entry.
            let error = self.name_error.clone();
            let entry = if field.read(cx).is_secret() {
                PasswordEntry::new("editor", field.clone())
                    .error(error)
                    .touch(self.touch)
                    .focus_ring(&self.ring)
                    .build(style, w, cx)
            } else {
                skaera::widgets::Entry::new("editor", field.clone())
                    .error(error)
                    .touch(self.touch)
                    .focus_ring(&self.ring)
                    .build(style, cx)
            };
            dialog = dialog.child(entry);
        }
        if let Surface::Compress(_, format) = s {
            // Exclusive choices: radio rows in a group, then a footnote.
            let formats = [
                ("archive-zip", "ZIP", archive::Format::Zip),
                ("archive-zst", "tar.zst Fast", archive::Format::TarZst),
            ];
            let rows: Vec<_> = formats
                .into_iter()
                .enumerate()
                .map(|(index, (id, title, choice))| {
                    let this = cx.weak_entity();
                    RadioRow::new(id, title, *format == choice, index + 1, formats.len())
                        .focus_ring(&self.ring)
                        .on_activate(move |_, w, cx| {
                            this.update(cx, |s, cx| s.dispatch(Cmd::ArchiveFormat(choice), w, cx))
                                .ok();
                        })
                        .build(style, cx)
                })
                .collect();
            dialog = dialog
                .child(
                    skaera::widgets::PreferencesGroup::new()
                        .rows(rows)
                        .build(style),
                )
                .child(
                    skaera::widgets::Footnote::new(if *format == archive::Format::Zip {
                        "Widely supported. The .zip extension is added automatically."
                    } else {
                        "Fast Zstandard compression. The .tar.zst extension is added \
                         automatically."
                    })
                    .build(style),
                );
        }
        dialog.into_any_element()
    }

    /// Properties: Skaera's `Dialog` with a close button in
    /// its header, what it shows under it, and its file's Open with and
    /// Open at its foot.
    fn info_dialog(
        &self,
        s: &Surface,
        title: &'static str,
        msg: String,
        phase: Phase,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inset = w.client_inset().map(f32::from).unwrap_or(0.);
        let height = f32::from(w.viewport_size().height) - 2. * inset;
        let style = dialog_style();
        let mut dialog = Dialog::new("dialog-surface")
            .title(title)
            .close_button(true)
            .on_close(self.act(Cmd::Close, cx))
            .sheet(self.phone)
            .phase(phase)
            .touch(self.touch)
            .focus_ring(&self.ring);
        if !msg.is_empty() {
            dialog = dialog
                .description(msg.clone())
                .child(skaera::widgets::dialog::body(msg, &style));
        }
        match s {
            Surface::Inspect(e) => dialog
                .child(self.properties_body(e, height))
                .when(!e.directory, |dialog| {
                    dialog.child(self.file_actions(
                        Some(Cmd::Launch(e.clone(), true)),
                        Cmd::Launch(e.clone(), false),
                        cx,
                    ))
                })
                .into_any_element(),
            Surface::InspectMany(entries) => dialog
                .child(self.properties_many_body(entries, height))
                .into_any_element(),
            _ => unreachable!(),
        }
    }

    /// A file's Open with and Open, along a dialog's foot.
    fn file_actions(&self, open_with: Option<Cmd>, open: Cmd, cx: &mut Context<Self>) -> Div {
        let style = dialog_style();
        let mut button = |id: &'static str, label: &'static str, role: ButtonRole, cmd: Cmd| {
            let act = self.act(cmd, cx);
            let element = Button::new(id)
                .role(role)
                .touch(self.touch)
                .label(label)
                .on_click(move |_, w, cx| act(w, cx))
                .build(&style)
                .debug_selector(move || id.into());
            self.ring.control(element, id.into(), RADIUS_BUTTON, cx)
        };
        let open_with =
            open_with.map(|cmd| button("open-with", "Open with", ButtonRole::Neutral, cmd));
        let open = button("open", "Open", ButtonRole::Primary, open);
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(SPACE_S))
            .children(open_with)
            .child(open)
    }

    /// One item's Properties: its icon and name, a preview, and its facts
    /// in rows, scrolling when they don't fit.
    fn properties_body(&self, e: &Entry, height: f32) -> impl IntoElement {
        let mut body = self
            .dialog_scroll
            .attach(div().id("properties-content"))
            .debug_selector(|| "properties-content".into())
            .flex()
            .flex_col()
            .min_h_0()
            .max_h(px((height - 140.).max(60.)))
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(kind(e), 20.))
                    .child(
                        div()
                            .min_w_0()
                            .text_size(skaera::widgets::text::BODY.px())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(properties_title(e)),
                    ),
            );
        if let Some(Preview::Image(image)) = self.previews.get(&e.name) {
            body = body.child(
                img(image.original.clone())
                    .w_full()
                    .h(px(160f32.min(height / 4.)))
                    .object_fit(ObjectFit::Contain),
            );
        }
        if let Some(Preview::Failed(reason)) = self.previews.get(&e.name) {
            body = body.child(
                div()
                    .text_size(skaera::widgets::text::BODY.px())
                    .text_color(rgb(MUTED()))
                    .font_weight(FontWeight::NORMAL)
                    .child(format!("Preview unavailable: {reason}")),
            );
        }
        match &self.details {
            None => body.child("Reading properties\u{2026}"),
            Some(Err(err)) => body.child(div().text_color(rgb(ERROR())).child(err.clone())),
            Some(Ok(details)) => {
                // At the top of a drive, what its files add up to is their
                // contents, not the room they take: on btrfs and the like,
                // shared and compressed data take less, as Space shows.
                let root = details.1.is_some();
                let size = self.folder_size.as_ref().map(|m| {
                    if root {
                        ("Contents", m.describe_items())
                    } else {
                        ("Size", m.describe())
                    }
                });
                let mut rows: Vec<(&str, String)> = details.0.clone();
                // Size sits after Location, where files show theirs.
                if let Some(size) = size {
                    rows.insert(rows.len().min(2), size);
                }
                body.child(property_rows(rows, details.1))
            }
        }
    }

    /// Several items' Properties: how many of each, where, and what they
    /// add up to, counted through every folder as it goes.
    fn properties_many_body(&self, entries: &[Entry], height: f32) -> impl IntoElement {
        let all_folders = entries.iter().all(|e| e.directory);
        let mut body = self
            .dialog_scroll
            .attach(div().id("properties-content"))
            .debug_selector(|| "properties-content".into())
            .flex()
            .flex_col()
            .min_h_0()
            .max_h(px((height - 140.).max(60.)))
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(if all_folders { "folder" } else { "copy" }, 20.))
                    .child(
                        div()
                            .min_w_0()
                            .text_size(skaera::widgets::text::BODY.px())
                            .font_weight(FontWeight::SEMIBOLD)
                            .debug_selector(|| "properties-title".into())
                            .child(properties::items(entries.len())),
                    ),
            );
        if let Some(Ok(details)) = &self.details {
            let mut rows: Vec<(&str, String)> = details.0.clone();
            if let Some(size) = &self.folder_size {
                rows.insert(1, ("Size", size.describe()));
            }
            body = body.child(property_rows(rows, None));
        }
        body
    }
}

/// An item that couldn't be copied, and why: a row called `id`.
fn problem_row(id: &str, path: &Path, reason: &str) -> AnyElement {
    let style = dialog_style();
    let name = path.file_name().map(label).unwrap_or_default();
    let symbol = crate::file_types::icon(&crate::file_types::type_key(
        path.file_name().unwrap_or_default(),
    ));
    ActionRow::new(name)
        .id(id.to_owned())
        .prefix(skaera::widgets::icons::icon(symbol, 16.).text_color(style.muted))
        .subtitle(match path.parent().and_then(Path::file_name) {
            Some(folder) => format!("In {}. {reason}.", label(folder)),
            None => format!("{reason}."),
        })
        .build(&style)
        .into_any_element()
}

/// Properties' facts as rows of a group (Skaera's `PreferencesGroup` of
/// `ActionRow`s): each its name, and its value at its end. A path, which can
/// be any length, goes on the line under its name and wraps there. A drive's
/// Space is a bar filled to how much of `space` is used.
fn property_rows(rows: Vec<(&str, String)>, space: Option<crate::properties::Space>) -> Div {
    let style = dialog_style();
    skaera::widgets::PreferencesGroup::new()
        .rows(
            rows.into_iter()
                .map(|(name, value)| {
                    let row = skaera::widgets::ActionRow::new(name.to_string())
                        .id(format!("property-row-{name}"));
                    match (name, space) {
                        ("Location" | "Link target", _) => row.subtitle(value),
                        ("Space", Some(space)) => row.suffix(space_value(space)),
                        _ => row.suffix(row_value(value, name)),
                    }
                    .build(&style)
                    .into_any_element()
                })
                .collect::<Vec<_>>(),
        )
        .build(&style)
}

/// A fact's value at its row's end, selectable by its name in tests.
fn row_value(value: String, name: &str) -> AnyElement {
    let selector = format!("property-{name}");
    div()
        .min_w_0()
        .text_size(skaera::widgets::text::BODY.px())
        .text_color(rgb(MUTED()))
        .debug_selector(move || selector.clone())
        .child(value)
        .into_any_element()
}

/// Properties' Space row for a drive: its size, a bar filled to how much is
/// used, and under its ends, used and free.
fn space_value(space: crate::properties::Space) -> Div {
    let fraction = if space.total == 0 {
        0.
    } else {
        space.used as f32 / space.total as f32
    };
    // What's free, of how much, over a bar filled to what's used: the used
    // figure itself would be a third number the other two already give.
    div()
        .debug_selector(|| "properties-space".into())
        .w(px(180.))
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .text_size(skaera::widgets::text::BODY.px())
        .child(space.describe())
        .child(skaera::widgets::ProgressBar::new(fraction).build(&dialog_style()))
}
