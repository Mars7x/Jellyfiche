use super::*;
use jellyfiche_core::find::Query;
use skaera::widgets::TextInputEvent;
use skaera::{Focusable, HighlightStyle, Hsla, ListOffset, SharedString, StyledText};
use std::{ops::Range, sync::Arc};

type Matches = Arc<Vec<(usize, Range<usize>)>>;
pub(super) struct Find {
    pub field: Entity<TextInput>,
    pub matches: Matches,
    pub selected: usize,
    _watch: Subscription,
    pending: Option<skaera::Task<()>>,
}

impl Find {
    pub fn new(w: &mut Window, cx: &mut Context<Browser>) -> Self {
        let field = cx.new(|cx| TextInput::new("", "Find", cx));
        let watch = cx.subscribe(&field, |s, f, event: &TextInputEvent, cx| {
            let Some(q) = s.quick.as_mut() else { return };
            match event {
                TextInputEvent::Changed => q.search(&f.read(cx).text().to_owned(), cx),
                TextInputEvent::Submitted => q.step_match(true),
                TextInputEvent::Cancelled => q.find = None,
            }
            cx.notify();
        });
        field.read(cx).focus_handle(cx).focus(w);
        Self {
            field,
            matches: Default::default(),
            selected: 0,
            _watch: watch,
            pending: None,
        }
    }
    pub fn turn_button(
        &self,
        next: bool,
        style: &Style,
        cx: &mut Context<Browser>,
    ) -> impl IntoElement + use<> {
        let (id, icon, label) = if next {
            ("find-next", "go-next", "Next match")
        } else {
            ("find-previous", "go-previous", "Previous match")
        };
        Button::new(id)
            .size(ButtonSize::Icon)
            .flat()
            .touch(true)
            .icon(icon)
            .label(label)
            .disabled(self.matches.is_empty())
            .on_click(cx.listener(move |s, _, _, cx| {
                if let Some(q) = s.quick.as_mut() {
                    q.step_match(next);
                    cx.notify()
                }
            }))
            .build(style)
    }
}

impl Viewer {
    fn search(&mut self, words: &str, cx: &mut Context<Browser>) {
        let Some(Content::Text(lines)) = self.page.as_ref().map(|p| &p.content) else {
            return;
        };
        let Some(f) = &mut self.find else { return };
        f.pending = None;
        f.selected = 0;
        f.matches = Default::default();
        let Some(query) = Query::new(words) else {
            return;
        };
        let lines = lines.clone();
        let job = cx.background_spawn(async move {
            let mut hits = Vec::new();
            for i in 0..lines.count() {
                hits.extend(query.within(&lines.block(i)).into_iter().map(|r| (i, r)));
                if hits.len() >= 10000 {
                    break;
                }
            }
            hits
        });
        f.pending = Some(cx.spawn(async move |s, cx| {
            let matches = job.await;
            let _ = s.update(cx, |s, cx| {
                if let Some(q) = s.quick.as_mut()
                    && let Some(f) = &mut q.find
                {
                    f.matches = Arc::new(matches);
                    f.selected = f.matches.len().saturating_sub(1);
                    q.step_match(true);
                    cx.notify()
                }
            });
        }));
    }

    fn step_match(&mut self, next: bool) {
        let Some(f) = &mut self.find else { return };
        let n = f.matches.len();
        if n == 0 {
            return;
        }
        f.selected = (f.selected + if next { 1 } else { n - 1 }) % n;
        if let Some(list) = &self.lines {
            list.scroll_to(ListOffset {
                item_ix: f.matches[f.selected].0,
                offset_in_item: px(0.),
            })
        }
    }
}

pub(super) fn highlight(
    text: SharedString,
    i: usize,
    hits: &Option<(Matches, usize)>,
    accent: Hsla,
) -> StyledText {
    let text = StyledText::new(text);
    let Some((hits, selected)) = hits else {
        return text;
    };
    let start = hits.partition_point(|(block, _)| *block < i);
    text.with_highlights(
        hits[start..]
            .iter()
            .take_while(|(block, _)| *block == i)
            .enumerate()
            .map(|(n, (_, r))| {
                (
                    r.clone(),
                    HighlightStyle {
                        background_color: Some(accent.opacity(if start + n == *selected {
                            0.7
                        } else {
                            0.3
                        })),
                        ..Default::default()
                    },
                )
            }),
    )
}
