use gpui::{prelude::*, px, size, App, Bounds, WindowBounds, WindowOptions};
use gpui_platform::application;

mod app;
mod edit;
mod model;
mod view;

use app::CortexApp;

fn main() {
    // Open files passed on the command line (supported extensions only);
    // otherwise fall back to the built-in demo.
    let sources: Vec<(String, String)> = std::env::args()
        .skip(1)
        .filter(|p| cortex_core::Lang::from_path(p).is_some())
        .filter_map(|p| std::fs::read_to_string(&p).ok().map(|text| (p, text)))
        .collect();

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
        let sources = sources.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|cx| {
                    if sources.is_empty() {
                        CortexApp::new(cx)
                    } else {
                        CortexApp::with_sources(cx, sources)
                    }
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
