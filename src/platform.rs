use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    ffi::OsString,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow, ensure};
use futures::channel::oneshot;
use gpui::*;
use gpui_renderer_wgpu::{CosmicTextSystem, GpuContext};
use sdl2::{VideoSubsystem, event::Event, mouse::Cursor};

use crate::{
    dispatcher::Dispatcher,
    hints, input,
    window::{NativeWindow, WindowState},
};

#[derive(Debug)]
pub(crate) struct Display {
    bounds: Bounds<Pixels>,
    dimensions: (u32, u32),
    refresh: Option<Duration>,
}

impl Display {
    fn new(video: &VideoSubsystem) -> Result<Self> {
        let bounds = video.display_bounds(0).map_err(anyhow::Error::msg)?;
        let refresh = video.current_display_mode(0).ok().and_then(|mode| {
            (mode.refresh_rate > 0)
                .then(|| Duration::from_secs_f64(1.0 / f64::from(mode.refresh_rate)))
        });
        Ok(Self {
            bounds: Bounds::new(
                Point::default(),
                size(px(bounds.width() as f32), px(bounds.height() as f32)),
            ),
            dimensions: (bounds.width(), bounds.height()),
            refresh,
        })
    }

    pub(crate) fn native_size(&self) -> (u32, u32) {
        self.dimensions
    }

    pub(crate) fn interval(&self) -> Duration {
        self.refresh.unwrap_or(Duration::from_micros(16_667))
    }
}

impl PlatformDisplay for Display {
    fn id(&self) -> DisplayId {
        DisplayId::new(0)
    }
    fn uuid(&self) -> Result<uuid::Uuid> {
        // webOS exposes one compositor display to the application.
        Ok(uuid::Uuid::from_u128(
            0x7b89a65a_73b6_47e7_a4c1_0fb431013fc5,
        ))
    }
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }
    fn refresh_interval(&self) -> Option<Duration> {
        self.refresh
    }
}

type ForegroundQueue = PriorityQueueReceiver<RunnableVariant>;
type LifecycleCallback = Box<dyn FnMut(AppLifecyclePhase)>;

pub(crate) struct WebOsPlatform {
    gpu: GpuContext,
    cursor: RefCell<Option<(CursorStyle, Cursor)>>,
    pump: RefCell<Option<input::NativeEvents>>,
    event_queue: RefCell<Option<ForegroundQueue>>,
    quit_callback: RefCell<Option<Box<dyn FnMut() -> bool>>>,
    lifecycle_callback: RefCell<Option<LifecycleCallback>>,
    window: RefCell<Weak<WindowState>>,
    quit_requested: Cell<bool>,
    restore_cursor: Cell<bool>,
    display: Rc<Display>,
    text: Arc<CosmicTextSystem>,
    dispatcher: Arc<Dispatcher>,
    video: VideoSubsystem,
    sdl: sdl2::Sdl,
}

impl WebOsPlatform {
    pub(crate) fn new(extra_hints: &[(&str, Cow<'_, str>)]) -> Result<Self> {
        sdl2::hint::set("SDL_VIDEODRIVER", "wayland");
        sdl2::hint::set(hints::WEBOS_ACCESS_POLICY_KEYS_BACK, "true");
        sdl2::hint::set(hints::WEBOS_CLOUDGAME_ACTIVE, "false");
        for (name, value) in extra_hints {
            sdl2::hint::set(name, value);
        }
        let sdl = sdl2::init()
            .map_err(anyhow::Error::msg)
            .context("initializing SDL-webOS")?;
        let video = sdl
            .video()
            .map_err(anyhow::Error::msg)
            .context("connecting to the webOS compositor")?;
        ensure!(
            video.current_video_driver() == "wayland",
            "SDL-webOS requires the Wayland video driver"
        );
        video.text_input().stop();
        let display = Rc::new(Display::new(&video)?);
        let event_subsystem = sdl.event().map_err(anyhow::Error::msg)?;
        let pump = sdl.event_pump().map_err(anyhow::Error::msg)?;
        let (dispatcher, event_queue) = Dispatcher::new(&event_subsystem)?;
        // GPUI needs an installed family name for .SystemUIFont.
        let system_font = if cfg!(target_arch = "arm") {
            "LG Smart UI"
        } else {
            "DejaVu Sans"
        };
        Ok(Self {
            gpu: GpuContext::default(),
            cursor: RefCell::default(),
            pump: RefCell::new(Some(input::NativeEvents::new(pump))),
            event_queue: RefCell::new(Some(event_queue)),
            quit_callback: RefCell::default(),
            lifecycle_callback: RefCell::default(),
            window: RefCell::default(),
            quit_requested: Cell::new(false),
            restore_cursor: Cell::new(false),
            display,
            text: Arc::new(CosmicTextSystem::new(system_font)),
            dispatcher,
            video,
            sdl,
        })
    }

    fn window(&self) -> Option<Rc<WindowState>> {
        self.window.borrow().upgrade()
    }

    fn event(&self, event: Event) {
        match event {
            Event::Quit { .. } => {
                if let Some(window) = self.window() {
                    window.request_close();
                } else {
                    self.quit();
                }
                return;
            }
            Event::AppWillEnterBackground { .. } => self.lifecycle(AppLifecyclePhase::Inactive),
            Event::AppDidEnterBackground { .. } => self.lifecycle(AppLifecyclePhase::Background),
            Event::AppWillEnterForeground { .. } => self.lifecycle(AppLifecyclePhase::Foreground),
            Event::AppDidEnterForeground { .. } => self.lifecycle(AppLifecyclePhase::Active),
            Event::AppTerminating { .. } => self.quit(),
            Event::MouseMotion { .. } if self.restore_cursor.replace(false) => {
                self.sdl.mouse().show_cursor(true);
            }
            _ => {}
        }

        let window_id = match &event {
            Event::Window { window_id, .. }
            | Event::KeyDown { window_id, .. }
            | Event::KeyUp { window_id, .. }
            | Event::TextInput { window_id, .. }
            | Event::TextEditing { window_id, .. }
            | Event::MouseMotion { window_id, .. }
            | Event::MouseButtonUp { window_id, .. }
            | Event::MouseButtonDown { window_id, .. }
            | Event::MouseWheel { window_id, .. } => *window_id,
            _ => return,
        };
        if let Some(window) = self.window().filter(|window| window.id == window_id) {
            window.event(event);
        }
    }

    fn lifecycle(&self, phase: AppLifecyclePhase) {
        if let Some(callback) = self.lifecycle_callback.borrow_mut().as_mut() {
            callback(phase);
        }
    }
}

impl Platform for WebOsPlatform {
    fn platform_info(&self) -> PlatformInfo {
        PlatformInfo {
            os: OperatingSystem::Linux,
            target: PlatformTarget::Native,
        }
    }

    fn background_executor(&self) -> BackgroundExecutor {
        BackgroundExecutor::new(self.dispatcher.clone())
    }
    fn foreground_executor(&self) -> ForegroundExecutor {
        ForegroundExecutor::new(self.dispatcher.clone())
    }
    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        self.text.clone()
    }

    fn run(&self, on_finish_launching: Box<dyn FnOnce()>) {
        let mut pump = self
            .pump
            .take()
            .expect("the SDL event pump can only be run once");
        let mut queue = self
            .event_queue
            .take()
            .expect("the GPUI event queue can only be run once");
        on_finish_launching();

        while !self.quit_requested.get() {
            // Keep timers, input and drawing responsive even under a flood of tasks.
            let mut work_remaining = true;
            for _ in 0..64 {
                let Ok(Some(runnable)) = queue.try_pop() else {
                    work_remaining = false;
                    break;
                };
                runnable.run();
            }
            for _ in 0..64 {
                let Some(event) = pump.poll() else {
                    break;
                };
                self.event(event);
                if self.quit_requested.get() {
                    break;
                }
            }
            if self.quit_requested.get() {
                break;
            }
            let window = self.window();
            if let Some(window) = &window {
                window.frame_if_due();
            }
            if work_remaining || self.quit_requested.get() {
                continue;
            }

            // SDL user events wake the loop when a thread enqueues main-thread work.
            // A bounded wait also recovers if SDL's event queue rejected a wake.
            let wait = window
                .and_then(|window| window.time_until_frame())
                .unwrap_or(Duration::from_secs(1));
            if wait.is_zero() {
                continue;
            }
            if let Some(event) = pump.wait_timeout(wait.as_millis().clamp(1, 1000) as i32) {
                self.event(event);
            }
        }

        if let Some(mut callback) = self.quit_callback.take() {
            callback();
        }
    }

    fn quit(&self) {
        self.quit_requested.set(true);
        self.dispatcher.wake();
    }

    fn restart(&self, _: Option<PathBuf>, _: Vec<OsString>) {
        log::warn!("Restart is managed by the webOS launcher");
    }
    fn activate(&self, _: bool) {
        if let Some(window) = self.window() {
            window.activate();
        }
    }
    fn hide(&self) {
        if let Some(window) = self.window() {
            window.show(false);
        }
    }
    fn hide_other_apps(&self) {}
    fn unhide_other_apps(&self) {}

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        vec![self.display.clone()]
    }
    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.display.clone())
    }
    fn on_displays_changed(&self, _: Box<dyn FnMut()>) {}
    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.window()
            .filter(|window| window.is_active())
            .map(|window| window.app_handle)
    }
    fn open_window(
        &self,
        handle: AnyWindowHandle,
        options: WindowParams,
    ) -> Result<Box<dyn PlatformWindow>> {
        ensure!(
            self.window().is_none(),
            "webOS supports a single GPUI top-level window"
        );
        ensure!(
            options.kind == WindowKind::Normal,
            "webOS supports normal top-level GPUI windows"
        );
        let window = NativeWindow::new(
            &self.video,
            self.gpu.clone(),
            self.display.clone(),
            handle,
            options,
        )?;
        *self.window.borrow_mut() = Rc::downgrade(&window.0);
        Ok(Box::new(window))
    }
    fn window_appearance(&self) -> WindowAppearance {
        WindowAppearance::Dark
    }

    fn open_url(&self, url: &str) {
        if let Err(error) = sdl2::url::open_url(url) {
            log::warn!("Can't open URL: {error}");
        }
    }
    fn on_open_urls(&self, _: Box<dyn FnMut(Vec<String>)>) {}
    fn register_url_scheme(&self, _: &str) -> Task<Result<()>> {
        Task::ready(Err(anyhow!("URL schemes are managed by webOS")))
    }
    fn prompt_for_paths(
        &self,
        _: PathPromptOptions,
    ) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>> {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(Ok(None));
        rx
    }
    fn prompt_for_new_path(
        &self,
        _: &Path,
        _: Option<&str>,
    ) -> oneshot::Receiver<Result<Option<PathBuf>>> {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(Ok(None));
        rx
    }
    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }
    fn reveal_path(&self, _: &Path) {}
    fn open_with_system(&self, _: &Path) {}

    fn on_quit(&self, callback: Box<dyn FnMut() -> bool>) {
        self.quit_callback.replace(Some(callback));
    }
    fn on_reopen(&self, _: Box<dyn FnMut()>) {}
    fn on_system_sleep(&self, _: Box<dyn FnMut()>) {}
    fn on_system_wake(&self, _: Box<dyn FnMut()>) {}
    fn on_app_lifecycle(&self, callback: Box<dyn FnMut(AppLifecyclePhase)>) {
        self.lifecycle_callback.replace(Some(callback));
    }
    fn set_menus(&self, _: Vec<Menu>, _: &Keymap) {}
    fn set_dock_menu(&self, _: Vec<MenuItem>, _: &Keymap) {}
    fn on_app_menu_action(&self, _: Box<dyn FnMut(&dyn Action)>) {}
    fn on_will_open_app_menu(&self, _: Box<dyn FnMut()>) {}
    fn on_validate_app_menu_command(&self, _: Box<dyn FnMut(&dyn Action) -> bool>) {}
    fn thermal_state(&self) -> ThermalState {
        ThermalState::Nominal
    }
    fn on_thermal_state_change(&self, _: Box<dyn FnMut()>) {}
    fn prevent_idle_sleep(&self, _: &str) -> Task<Result<ActivityGuard>> {
        Task::ready(Err(anyhow!("webOS controls the TV's sleep policy")))
    }
    fn compositor_name(&self) -> &'static str {
        "webOS Wayland"
    }
    fn app_path(&self) -> Result<PathBuf> {
        std::env::current_exe()?
            .parent()
            .map(Path::to_owned)
            .context("application directory")
    }
    fn path_for_auxiliary_executable(&self, name: &str) -> Result<PathBuf> {
        let path = self.app_path()?.join(name);
        ensure!(
            path.is_file(),
            "no auxiliary executable at {}",
            path.display()
        );
        Ok(path)
    }

    fn set_cursor_style(&self, style: CursorStyle) {
        let mut current = self.cursor.borrow_mut();
        if current
            .as_ref()
            .is_some_and(|(previous, _)| *previous == style)
        {
            return;
        }
        if let Ok(cursor) = Cursor::from_system(input::cursor(style)) {
            cursor.set();
            *current = Some((style, cursor));
        }
    }
    fn hide_cursor_until_mouse_moves(&self) {
        self.restore_cursor.set(true);
        self.sdl.mouse().show_cursor(false);
    }
    fn is_cursor_visible(&self) -> bool {
        self.sdl.mouse().is_cursor_showing()
    }
    fn should_auto_hide_scrollbars(&self) -> bool {
        true
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        let clipboard = self.video.clipboard();
        if !clipboard.has_clipboard_text() {
            return None;
        }
        clipboard
            .clipboard_text()
            .ok()
            .map(ClipboardItem::new_string)
    }
    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(text) = item.text()
            && let Err(error) = self.video.clipboard().set_clipboard_text(&text)
        {
            log::warn!("Unable to write to the SDL clipboard: {error}");
        }
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn read_from_primary(&self) -> Option<ClipboardItem> {
        None
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn write_to_primary(&self, _: ClipboardItem) {}
    #[cfg(target_os = "macos")]
    fn read_from_find_pasteboard(&self) -> Option<ClipboardItem> {
        None
    }
    #[cfg(target_os = "macos")]
    fn write_to_find_pasteboard(&self, _: ClipboardItem) {}
    fn write_credentials(&self, _: &str, _: &str, _: &[u8]) -> Task<Result<()>> {
        Task::ready(Err(anyhow!("webOS credential storage is unavailable")))
    }
    fn read_credentials(&self, _: &str) -> Task<Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Err(anyhow!("webOS credential storage is unavailable")))
    }
    fn delete_credentials(&self, _: &str) -> Task<Result<()>> {
        Task::ready(Err(anyhow!("webOS credential storage is unavailable")))
    }

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(SdlKeyboard)
    }
    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }
    fn on_keyboard_layout_change(&self, _: Box<dyn FnMut()>) {}
}

struct SdlKeyboard;

impl PlatformKeyboardLayout for SdlKeyboard {
    fn id(&self) -> &str {
        "sdl"
    }
    fn name(&self) -> &str {
        "SDL system layout"
    }
}
