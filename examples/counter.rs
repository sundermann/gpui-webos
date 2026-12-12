//! A single-window counter for webOS remotes and pointer input.
#![cfg_attr(target_family = "wasm", no_main)]

use std::time::Duration;

use anyhow::Result;
use gpui_webos::gpui::{
    Application, Context, FocusHandle, QuitMode, SharedString, TitlebarOptions, Window,
    WindowOptions, div, prelude::*, px, rgb,
};

struct Counter {
    count: i32,
    focus: FocusHandle,
    font_family: Option<SharedString>,
}

impl Counter {
    fn step(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.count = self.count.saturating_add(delta);
        log::info!("counter={}", self.count);
        cx.notify();
    }
}

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .when_some(self.font_family.clone(), |root, family| {
                root.font_family(family)
            })
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &gpui_webos::gpui::KeyDownEvent, _, cx| {
                    match event.keystroke.key.as_str() {
                        "up" | "right" | "enter" | "space" => this.step(1, cx),
                        "down" | "left" => this.step(-1, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }),
            )
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x121b25))
            .text_color(rgb(0xf1f6fa))
            .child(
                div()
                    .w(px(620.0))
                    .p(px(48.0))
                    .rounded(px(24.0))
                    .bg(rgb(0x233144))
                    .flex()
                    .flex_col()
                    .gap(px(22.0))
                    .items_center()
                    .child(div().text_size(px(30.0)).child("GPUI on webOS"))
                    .child(
                        div()
                            .id("counter")
                            .px(px(58.0))
                            .py(px(14.0))
                            .rounded(px(12.0))
                            .bg(rgb(0x84dfbf))
                            .hover(|style| style.bg(rgb(0xa2f0d6)))
                            .text_color(rgb(0x11271f))
                            .text_size(px(68.0))
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx)))
                            .child(self.count.to_string()),
                    )
                    .child(div().text_size(px(20.0)).text_color(rgb(0xc2ccda)).child(
                        if cfg!(all(target_os = "linux", target_arch = "arm")) {
                            "Arrows to adjust · OK or click to add · Back to exit"
                        } else {
                            "Arrows to adjust · Enter or click to add"
                        },
                    )),
            )
    }
}

#[cfg(not(target_family = "wasm"))]
fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let smoke = std::env::args().any(|argument| argument == "--smoke");
    run(gpui_webos::application()?, None, smoke)
}

/// Use the system font supplied by the local preview server.
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start(font: Vec<u8>) -> Result<(), wasm_bindgen::JsError> {
    gpui_webos::init_web_logging();
    let js_error = |error: anyhow::Error| wasm_bindgen::JsError::new(&format!("{error:#}"));
    let application = gpui_webos::application().map_err(js_error)?;
    let text = application.text_system();
    text.add_fonts(vec![font.into()]).map_err(js_error)?;
    let family = text
        .all_font_names()
        .into_iter()
        .next()
        .ok_or_else(|| wasm_bindgen::JsError::new("Invalid system font"))?;
    run(application, Some(family.into()), false).map_err(js_error)
}

fn run(application: Application, font_family: Option<SharedString>, smoke: bool) -> Result<()> {
    let application = application.with_quit_mode(QuitMode::LastWindowClosed);
    let error = std::rc::Rc::new(std::cell::RefCell::new(None));
    let launch_error = error.clone();
    application.run(move |cx| {
        let opened = cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("GPUI on webOS".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    Counter {
                        count: 0,
                        focus,
                        font_family,
                    }
                })
            },
        );
        let executor = cx.background_executor().clone();
        cx.spawn(async move |cx| {
            let window = match opened.await {
                Ok(window) => window,
                Err(error) => {
                    log::error!("Failed to open the counter window: {error:#}");
                    launch_error.replace(Some(error));
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            if smoke {
                executor.timer(Duration::from_secs(1)).await;
                if let Err(error) = window.update(cx, |counter, _, cx| counter.step(1, cx)) {
                    launch_error.replace(Some(error));
                }
                executor.timer(Duration::from_secs(1)).await;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });

    if let Some(error) = error.take() {
        return Err(error);
    }
    Ok(())
}
