use gpui::{
    div, prelude::*, px, rgb, uniform_list, Context, Div, KeyDownEvent, MouseButton,
    MouseDownEvent, Window,
};

use crate::app::{ColorRun, CortexApp};

const BG: u32 = 0x2b2b2b;
const PANEL: u32 = 0x3c3f41;
const BORDER: u32 = 0x515355;
const TEXT: u32 = 0xa9b7c6;
const DIM: u32 = 0x808080;
const ACCENT: u32 = 0xffc66d;
const CARET: u32 = 0xffffff;
const HEADER: u32 = 0x4e5254;

impl Render for CortexApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused {
            self.focus.focus(window, cx);
            self.focused = true;
        }

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                this.handle_key(event);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_sm()
            .child(title_bar(self.cache.symbol_count))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .overflow_hidden()
                    .child(structure_panel(self, cx))
                    .child(source_panel(self, cx)),
            )
            .child(problems_bar(self))
    }
}

const ERROR: u32 = 0xff6b68;

fn problems_bar(app: &CortexApp) -> Div {
    let diags = &app.cache.diags;
    let mut list = div()
        .id("problems-scroll")
        .overflow_y_scroll()
        .flex_1()
        .flex()
        .flex_col();
    for d in diags {
        list = list.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .px_4()
                .py_1()
                .child(div().text_color(rgb(ERROR)).child("●"))
                .child(div().text_color(rgb(DIM)).child(d.location.clone()))
                .child(d.message.clone()),
        );
    }

    let mut bar = div()
        .flex()
        .flex_col()
        .flex_none()
        .max_h(px(160.))
        .overflow_hidden()
        .bg(rgb(PANEL))
        .border_t_1()
        .border_color(rgb(BORDER))
        .child(panel_header(if diags.is_empty() {
            "PROBLEMS — none"
        } else {
            "PROBLEMS"
        }));
    if let Some(fix) = app
        .engine
        .quick_fixes(app.active, app.sel.pos)
        .into_iter()
        .next()
    {
        bar = bar.child(
            div()
                .px_4()
                .py_1()
                .text_color(rgb(ACCENT))
                .child(format!("Alt+Enter: {}", fix.title)),
        );
    }
    bar.child(list)
}

fn title_bar(symbols: usize) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_4()
        .py_2()
        .bg(rgb(HEADER))
        .border_b_1()
        .border_color(rgb(BORDER))
        .child(div().text_color(rgb(0xffffff)).child("Cortex"))
        .child(
            div()
                .text_color(rgb(DIM))
                .child(format!("semantic graph · {symbols} symbols · type to edit")),
        )
}

fn structure_panel(app: &CortexApp, cx: &mut Context<CortexApp>) -> Div {
    let rows: Vec<Div> = app
        .cache
        .defs
        .iter()
        .map(|d| {
            let (file, byte) = (d.file, d.byte);
            def_row(d.glyph, d.kind, &d.name, &d.path, d.refs).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.go_to(file, byte);
                    cx.notify();
                }),
            )
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .w(px(300.))
        .flex_none()
        .overflow_hidden()
        .bg(rgb(PANEL))
        .border_r_1()
        .border_color(rgb(BORDER))
        .child(panel_header("STRUCTURE"))
        .child(
            div()
                .id("structure-scroll")
                .overflow_y_scroll()
                .flex_1()
                .flex()
                .flex_col()
                .children(rows),
        )
}

fn def_row(glyph: &str, kind: &str, name: &str, path: &str, refs: usize) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px_4()
        .py_1()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    div()
                        .w(px(12.))
                        .text_color(rgb(ACCENT))
                        .child(glyph.to_string()),
                )
                .child(name.to_string())
                .child(div().text_color(rgb(DIM)).child(kind.to_string()))
                .child(div().text_color(rgb(DIM)).child(path.to_string())),
        )
        .child(div().text_color(rgb(DIM)).child(format!("{refs} refs")))
}

/// The source panel shows the active file, virtualized: only visible lines are
/// rendered, via `uniform_list` + `cx.processor` (which hands the closure the
/// live view state). This is what keeps scrolling fast on large files.
fn source_panel(app: &CortexApp, cx: &mut Context<CortexApp>) -> Div {
    let tabs = tab_bar(app, cx);
    let line_count = app.cache.lines.len().max(1);

    let list = uniform_list(
        "source",
        line_count,
        cx.processor(|this, range: std::ops::Range<usize>, _window, _cx| {
            let sel = this.sel;
            let selection = sel.range();
            range
                .filter_map(|i| {
                    let line = this.cache.lines.get(i)?;
                    let start = this.cache.starts[i];
                    let end = start + line.len();
                    let caret = (sel.pos >= start && sel.pos <= end).then(|| sel.pos - start);
                    let selected = selection.and_then(|(a, b)| {
                        let (lo, hi) = (a.max(start), b.min(end));
                        (lo < hi).then_some((lo - start, hi - start))
                    });
                    let runs = this.cache.runs.get(i).map(|r| r.as_slice()).unwrap_or(&[]);
                    let diags = this
                        .cache
                        .diag_runs
                        .get(i)
                        .map(|r| r.as_slice())
                        .unwrap_or(&[]);
                    Some(source_line(i + 1, line, runs, diags, selected, caret))
                })
                .collect::<Vec<_>>()
        }),
    )
    .h_full()
    .font_family("Menlo");

    div()
        .flex()
        .flex_col()
        .flex_1()
        .overflow_hidden()
        .child(tabs)
        .child(list)
}

/// A clickable tab per open file; the active one is highlighted.
fn tab_bar(app: &CortexApp, cx: &mut Context<CortexApp>) -> Div {
    let mut bar = div()
        .flex()
        .flex_row()
        .flex_none()
        .overflow_hidden()
        .bg(rgb(0x323232))
        .border_b_1()
        .border_color(rgb(BORDER));
    for (file, path) in &app.files {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let active = *file == app.active;
        let f = *file;
        let mut tab = div()
            .px_3()
            .py_1()
            .text_color(rgb(if active { 0xffffff } else { DIM }))
            .child(name)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.go_to(f, 0);
                    cx.notify();
                }),
            );
        if active {
            tab = tab.bg(rgb(PANEL)).border_b_1().border_color(rgb(ACCENT));
        }
        bar = bar.child(tab);
    }
    bar
}

fn gutter(n: usize) -> Div {
    div()
        .w(px(28.))
        .flex_none()
        .text_color(rgb(0x606366))
        .child(format!("{n}"))
}

const SELECTION: u32 = 0x2f4f73;

/// Whether a range list covers a byte column.
fn covers(ranges: &[(usize, usize)], col: usize) -> bool {
    ranges.iter().any(|(s, e)| col >= *s && col < *e)
}

/// The syntax color covering a byte column, if any.
fn color_at(runs: &[ColorRun], col: usize) -> Option<u32> {
    runs.iter()
        .find(|(s, e, _)| col >= *s && col < *e)
        .map(|(_, _, c)| *c)
}

/// Render one source line: split at syntax-color, diagnostic, selection, and
/// caret boundaries, painting each segment (foreground color, selection
/// background, red underline for diagnostics) and placing the caret bar.
fn source_line(
    n: usize,
    line: &str,
    runs: &[ColorRun],
    diags: &[(usize, usize)],
    selected: Option<(usize, usize)>,
    caret: Option<usize>,
) -> Div {
    let len = line.len();
    let mut cuts = vec![0, len];
    for (s, e, _) in runs {
        cuts.push(*s);
        cuts.push(*e);
    }
    for (s, e) in diags {
        cuts.push(*s);
        cuts.push(*e);
    }
    if let Some((a, b)) = selected {
        cuts.push(a);
        cuts.push(b);
    }
    if let Some(c) = caret {
        cuts.push(c.min(len));
    }
    cuts.retain(|&c| c <= len);
    cuts.sort_unstable();
    cuts.dedup();

    let mut content = div().flex().flex_row();
    for window in cuts.windows(2) {
        let (s, e) = (window[0], window[1]);
        if caret == Some(s) {
            content = content.child(caret_bar());
        }
        let mut span = div()
            .text_color(rgb(color_at(runs, s).unwrap_or(TEXT)))
            .child(line[s..e].to_string());
        if let Some((a, b)) = selected {
            if s >= a && e <= b {
                span = span.bg(rgb(SELECTION));
            }
        }
        if covers(diags, s) {
            span = span.border_b_1().border_color(rgb(ERROR));
        }
        content = content.child(span);
    }
    if caret == Some(len) {
        content = content.child(caret_bar());
    }

    let line_no = if diags.is_empty() {
        gutter(n)
    } else {
        gutter(n).text_color(rgb(ERROR))
    };
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_4()
        .gap_4()
        .child(line_no)
        .child(content)
}

fn caret_bar() -> Div {
    div().w(px(2.)).h(px(16.)).bg(rgb(CARET))
}

fn panel_header(label: &'static str) -> Div {
    div()
        .px_4()
        .py_1()
        .bg(rgb(0x343739))
        .border_b_1()
        .border_color(rgb(BORDER))
        .text_color(rgb(DIM))
        .text_xs()
        .child(label)
}
