#![doc = include_str!("../README.md")]

#[cfg(target_os = "linux")]
mod dispatcher;
pub mod hints;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
mod platform;
#[cfg(target_os = "linux")]
mod window;

pub use gpui;

/// Send log messages and panic reports to the browser console.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use gpui_platform_web::init_logging as init_web_logging;

use std::rc::Rc;

/// Creates a GPUI application on the main thread.
///
/// On webOS, set `APPID` and the Wayland environment before calling this.
/// The SDL backend supports one live top-level window. macOS and Windows
/// use their native GPUI backends. Browser builds use single-threaded GPUI.
/// In a browser, register a font with the application's text system before
/// opening a window. The browser cannot enumerate installed fonts for GPUI.
///
/// # Errors
///
/// Returns an error if the native platform cannot be initialized.
pub fn application() -> anyhow::Result<gpui::Application> {
    application_with_hints(&[])
}

/// Applies webOS hints before initializing SDL. Later hints override earlier
/// ones. Environment variables and SDL override-priority hints take precedence.
///
/// # Errors
///
/// Returns an error for invalid hints, if the platform does not support SDL
/// hints, or if [`application`] cannot initialize the display.
pub fn application_with_hints(hints: &[hints::Hint<'_>]) -> anyhow::Result<gpui::Application> {
    let hints = hints
        .iter()
        .copied()
        .map(hints::Hint::encode)
        .collect::<anyhow::Result<Vec<_>>>()?;
    #[cfg(target_os = "linux")]
    let platform = platform::WebOsPlatform::new(&hints)?;
    #[cfg(not(target_os = "linux"))]
    anyhow::ensure!(hints.is_empty(), "SDL hints require the webOS backend");
    #[cfg(target_os = "macos")]
    let platform = gpui_platform_macos::MacPlatform::new(false);
    #[cfg(target_os = "windows")]
    let platform = gpui_platform_windows::WindowsPlatform::new(false)?;
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    let platform = gpui_platform_web::WebPlatform::new(false);
    Ok(gpui::Application::with_platform(Rc::new(platform)))
}
