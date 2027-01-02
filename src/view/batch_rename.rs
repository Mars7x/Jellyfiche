//! The dialog for renaming several items: find and replace, or a pattern,
//! with every new name previewed as it is typed.
use super::*;
use crate::batch_rename::{DATE, NAME, NUMBER, Order};

/// How many renames the preview lists before summing up the rest.
const PREVIEW_ROWS: usize = 6;

impl Browser {
    /// A field of the dialog, its label above it.
    fn batch_field(
        &self,
        id: &'static str,
        label: &'static str,
        field: Entity<TextInput>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = dialog_style();
        skaera::widgets::Entry::new(id, field)
            .label(label)
            .touch(self.touch)
            .focus_ring(&self.ring)
            .build(&style, cx)
    }

    /// A small button that puts a pattern piece at the cursor.
    fn batch_piece(
        &self,
        id: &'static str,
        label: &'static str,
        piece: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = dialog_style();
        let button = skaera::widgets::Button::new(id)
            .size(skaera::widgets::ButtonSize::Small)
            .icon("plus")
            .label(label)
            .touch(self.touch)
            .on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.dispatch(Cmd::BatchInsert(piece), w, cx)
            }))
            .build(&style)
            .debug_selector(move || id.into());
        self.ring.control(
            button,
            id.into(),
            skaera::widgets::style::radius::COMPACT,
            cx,
        )
    }

    fn batch_line(label: &'static str, content: impl IntoElement) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .w(px(96.))
                    .flex_none()
                    .text_size(skaera::widgets::text::BODY.px())
                    .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                    .child(label),
            )
            .child(div().flex_1().min_w_0().child(content))
    }

    pub(super) fn batch_rename_body(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(batch) = &self.batch else {
            return div();
        };
        let pattern = batch.pattern;
        let order = batch.order;
        let (find, with, template) = (
            batch.find.clone(),
            batch.with.clone(),
            batch.template.clone(),
        );
        let items = batch.items.clone();
        let (names, problem) = self.batch_plan(cx).unwrap_or_default();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_M))
            .child(self.segmented(
                "batch-mode",
                usize::from(pattern),
                [
                    ("batch-replace", "Replace", Cmd::BatchMode(false)),
                    ("batch-pattern", "Pattern", Cmd::BatchMode(true)),
                ],
                false,
                w,
                cx,
            ));
        if pattern {
            let pieces = div()
                .flex()
                .gap(px(SPACE_S))
                .child(self.batch_piece("batch-number", "Number", NUMBER, cx))
                .child(self.batch_piece("batch-name", "Name", NAME, cx))
                .child(self.batch_piece("batch-date", "Date", DATE, cx));
            body = body
                .child(self.batch_field("batch-template", "New names", template, cx))
                .child(Self::batch_line("Add", pieces))
                .child(Self::batch_line(
                    "Number by",
                    self.segmented(
                        "batch-order",
                        match order {
                            Order::Shown => 0,
                            Order::Name => 1,
                            Order::Modified => 2,
                        },
                        [
                            ("batch-shown", "As shown", Cmd::BatchOrder(Order::Shown)),
                            ("batch-by-name", "Name", Cmd::BatchOrder(Order::Name)),
                            (
                                "batch-by-date",
                                "Modified",
                                Cmd::BatchOrder(Order::Modified),
                            ),
                        ],
                        false,
                        w,
                        cx,
                    ),
                ));
        } else {
            body = body
                .child(self.batch_field("batch-find", "Find", find, cx))
                .child(self.batch_field("batch-with", "Replace with", with, cx));
        }
        // Each item, as it is and as it will be, on a group's card.
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, (item, name)) in items.iter().zip(&names).take(PREVIEW_ROWS).enumerate() {
            let same = &item.name == name;
            rows.push(
                div()
                    .debug_selector(move || format!("batch-row-{i}"))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(34.))
                    .text_size(skaera::widgets::text::BODY.px())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                            .child(label(&item.name)),
                    )
                    .child(
                        icon(if same { "minus" } else { "arrow-right" }, 14.)
                            .flex_none()
                            .text_color(skaera::widgets::Style::with_current(|s| s.muted)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(same, |s| {
                                s.text_color(skaera::widgets::Style::with_current(|s| s.muted))
                            })
                            .child(if same {
                                "Unchanged".to_string()
                            } else {
                                label(name)
                            }),
                    )
                    .into_any_element(),
            );
        }
        if items.len() > PREVIEW_ROWS {
            rows.push(
                div()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .text_size(skaera::widgets::text::BODY.px())
                    .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                    .child(format!(
                        "And {} more",
                        properties::grouped((items.len() - PREVIEW_ROWS) as u64)
                    ))
                    .into_any_element(),
            );
        }
        let style = dialog_style();
        let preview = div().debug_selector(|| "batch-preview".into()).child(
            skaera::widgets::PreferencesGroup::new()
                .rows(rows)
                .build(&style),
        );
        body = body.child(preview);
        if let Some(problem) = problem {
            body = body.child(
                skaera::widgets::inline_error("batch-problem", problem, &style)
                    .debug_selector(|| "batch-problem".into()),
            );
        }
        body
    }
}
