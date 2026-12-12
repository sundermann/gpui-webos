//! Drop Four, a remote-first board game for one or two players.
#![cfg_attr(target_family = "wasm", no_main)]

mod art;
mod game;
mod view;

use std::time::Duration;

use anyhow::Result;
use gpui_webos::gpui::{
    AnyWindowHandle, Application, AsyncApp, Bounds, Context, FocusHandle, Keystroke, QuitMode,
    SharedString, Task, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, prelude::*, px,
    size,
};

use game::{Game, Player, Turn};

struct DropFour {
    game: Game,
    focus: FocusHandle,
    font: Option<SharedString>,
    computer: Option<Task<()>>,
}

impl DropFour {
    fn changed(&mut self, cx: &mut Context<Self>) {
        // Dropping the task cancels a pending reply when the menu opens or the round resets.
        self.computer = self.game.computer_turn().then(|| {
            cx.spawn(async |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(550))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.game.computer_move();
                    cx.notify();
                });
            })
        });
        cx.notify();
    }
}

#[cfg(not(target_family = "wasm"))]
fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(gpui_webos::application()?, None, smoke)
}

/// Register the preview server's font before GPUI draws its first frame.
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start(font: Vec<u8>) -> Result<(), wasm_bindgen::JsError> {
    gpui_webos::init_web_logging();
    let js_error = |error: anyhow::Error| wasm_bindgen::JsError::new(&format!("{error:#}"));
    let app = gpui_webos::application().map_err(js_error)?;
    let text = app.text_system();
    text.add_fonts(vec![font.into()]).map_err(js_error)?;
    let family = text
        .all_font_names()
        .into_iter()
        .next()
        .ok_or_else(|| wasm_bindgen::JsError::new("Invalid system font"))?;
    run(app, Some(family.into()), false).map_err(js_error)
}

fn run(app: Application, font: Option<SharedString>, smoke: bool) -> Result<()> {
    let error = std::rc::Rc::new(std::cell::RefCell::new(None));
    let launch_error = error.clone();
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1120.), px(630.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Drop Four".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    DropFour {
                        game: Game::new(),
                        focus,
                        font,
                        computer: None,
                    }
                })
            });
            cx.spawn(async move |cx| {
                let result = match opened.await {
                    Ok(window) if smoke => smoke_test(window, cx).await,
                    Ok(_) => return,
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    log::error!("Drop Four failed: {error:#}");
                    // AppKit terminates the process on quit, before run() can return an error.
                    #[cfg(target_os = "macos")]
                    if smoke {
                        std::process::exit(1);
                    }
                    launch_error.replace(Some(error));
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    if let Some(error) = error.take() {
        return Err(error);
    }
    Ok(())
}

async fn smoke_test(window: WindowHandle<DropFour>, cx: &mut AsyncApp) -> Result<()> {
    let handle: AnyWindowHandle = window.into();
    cx.background_executor().timer(Duration::from_secs(1)).await;
    // Test focus, Back propagation, and two CPU replies without moving between drops.
    for (keys, row) in [
        (&["down", "escape", "left", "enter"][..], 5),
        (&["enter"], 4),
    ] {
        for &key in keys {
            let stroke = Keystroke::parse(key)?;
            let handled =
                handle.update(cx, |_, window, cx| window.dispatch_keystroke(stroke, cx))?;
            anyhow::ensure!(handled, "unhandled key {key}");
        }
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let round = window.read_with(cx, |view, _| view.game.round)?;
        anyhow::ensure!(
            round.columns[2][row] == Some(Player::Gold)
                && round.columns[3][row] == Some(Player::Mint)
                && round.turn == Turn::Playing(Player::Gold),
            "expected both moves on row {row}"
        );
    }
    log::info!("Drop Four smoke passed");
    Ok(())
}
