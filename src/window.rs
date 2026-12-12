use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use futures::channel::oneshot;
use gpui::*;
use gpui_renderer_wgpu::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle as RawHandle,
};
use sdl2::{
    event::{Event, WindowEvent},
    keyboard::Keycode,
    mouse::MouseWheelDirection,
    video::{FullscreenType, Window as SdlWindow},
};

use crate::{input, platform::Display};

type Callback<T> = Option<Box<dyn FnMut(T)>>;
type Signal = Option<Box<dyn FnMut()>>;
type ResizeCallback = Box<dyn FnMut(Size<Pixels>, f32)>;

#[derive(Default)]
struct Callbacks {
    frame: Callback<RequestFrameOptions>,
    input: Option<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active: Callback<bool>,
    visibility: Callback<WindowVisibility>,
    hover: Callback<bool>,
    resize: Option<ResizeCallback>,
    moved: Signal,
    display: Signal,
    close: Option<Box<dyn FnOnce()>>,
    should_close: Option<Box<dyn FnMut() -> bool>>,
}

#[derive(Debug, Clone, Copy)]
struct WaylandHandles {
    surface: NonNull<std::ffi::c_void>,
    display: NonNull<std::ffi::c_void>,
}

impl WaylandHandles {
    fn new(window: &SdlWindow) -> Result<Self> {
        let RawWindowHandle::Wayland(surface) = window.window_handle()?.as_raw() else {
            anyhow::bail!("SDL-webOS must provide a Wayland window");
        };
        let RawDisplayHandle::Wayland(display) = window.display_handle()?.as_raw() else {
            anyhow::bail!("SDL-webOS must provide a Wayland display");
        };
        Ok(Self {
            surface: surface.surface,
            display: display.display,
        })
    }
}

// wgpu consumes these raw Wayland handles. SDL objects remain on the main thread,
// and the wgpu surface is released before either native handle is destroyed.
unsafe impl Send for WaylandHandles {}
unsafe impl Sync for WaylandHandles {}

impl HasWindowHandle for WaylandHandles {
    fn window_handle(&self) -> Result<RawHandle<'_>, HandleError> {
        Ok(unsafe { RawHandle::borrow_raw(WaylandWindowHandle::new(self.surface).into()) })
    }
}

impl HasDisplayHandle for WaylandHandles {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe { DisplayHandle::borrow_raw(WaylandDisplayHandle::new(self.display).into()) })
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    logical: Size<Pixels>,
    physical: Size<DevicePixels>,
    scale: f32,
}

impl Geometry {
    fn read(window: &SdlWindow) -> Self {
        let (width, height) = window.size();
        let mut physical_width = 0;
        let mut physical_height = 0;
        // SDL_GetWindowSizeInPixels works for a Wayland window owned by wgpu.
        unsafe {
            sdl2::sys::SDL_GetWindowSizeInPixels(
                window.raw(),
                &mut physical_width,
                &mut physical_height,
            );
        }
        let physical_width = if physical_width > 0 {
            physical_width
        } else {
            width as i32
        };
        let physical_height = if physical_height > 0 {
            physical_height
        } else {
            height as i32
        };
        Self {
            logical: size(px(width as f32), px(height as f32)),
            physical: size(DevicePixels(physical_width), DevicePixels(physical_height)),
            scale: if width > 0 {
                physical_width as f32 / width as f32
            } else {
                1.0
            },
        }
    }
}

#[derive(Clone)]
pub(crate) struct NativeWindow(pub(crate) Rc<WindowState>);

pub(crate) struct WindowState {
    // Drop the surface before destroying the SDL window.
    renderer: RefCell<WgpuRenderer>,
    sdl: RefCell<SdlWindow>,
    handles: WaylandHandles,
    pub(crate) id: u32,
    pub(crate) app_handle: AnyWindowHandle,
    display: Rc<Display>,
    geometry: Cell<Geometry>,
    initial_show: bool,
    visible: Cell<bool>,
    active: Cell<bool>,
    hovered: Cell<bool>,
    closed: Cell<bool>,
    mouse: Cell<Point<Pixels>>,
    keyboard: Cell<(Modifiers, Capslock)>,
    callbacks: RefCell<Callbacks>,
    input_handler: RefCell<Option<PlatformInputHandler>>,
    frame_pending: Cell<bool>,
    force_frame: Cell<bool>,
    next_frame: Cell<Instant>,
}

impl NativeWindow {
    pub(crate) fn new(
        video: &sdl2::VideoSubsystem,
        gpu: GpuContext,
        display: Rc<Display>,
        app_handle: AnyWindowHandle,
        options: WindowParams,
    ) -> Result<Self> {
        let title = options.titlebar.and_then(|bar| bar.title);
        let (width, height) = display.native_size();
        let mut builder = video.window(title.as_deref().unwrap_or("GPUI"), width, height);
        builder
            .position_centered()
            .allow_highdpi()
            .fullscreen_desktop();
        if options.is_resizable {
            builder.resizable();
        }
        if !options.show {
            builder.hidden();
        }
        let sdl = builder
            .build()
            .context("creating the SDL-webOS fullscreen window")?;
        let handles = WaylandHandles::new(&sdl)?;
        let geometry = Geometry::read(&sdl);
        let renderer = WgpuRenderer::new(
            gpu,
            &handles,
            WgpuSurfaceConfig {
                size: geometry.physical,
                transparent: false,
                preferred_present_mode: None,
            },
            None,
        )
        .context("initializing GPUI's Wayland GPU renderer")?;
        log::info!(
            "SDL {} window {:?}, GPU {:?}",
            video.current_video_driver(),
            geometry.physical,
            renderer.gpu_specs()
        );
        Ok(Self(Rc::new(WindowState {
            renderer: RefCell::new(renderer),
            handles,
            id: sdl.id(),
            app_handle,
            display,
            geometry: Cell::new(geometry),
            initial_show: options.show,
            visible: Cell::new(options.show),
            active: Cell::new(sdl.has_input_focus()),
            hovered: Cell::new(sdl.has_mouse_focus()),
            closed: Cell::new(false),
            mouse: Cell::new(Point::default()),
            keyboard: Cell::default(),
            callbacks: RefCell::default(),
            input_handler: RefCell::default(),
            frame_pending: Cell::new(true),
            force_frame: Cell::new(true),
            next_frame: Cell::new(Instant::now()),
            sdl: RefCell::new(sdl),
        })))
    }
}

impl WindowState {
    fn with_callback<C: ?Sized, R>(
        &self,
        slot: impl Fn(&mut Callbacks) -> &mut Option<Box<C>>,
        invoke: impl FnOnce(&mut C) -> R,
    ) -> Option<R> {
        let mut callback = slot(&mut self.callbacks.borrow_mut()).take()?;
        // A GPUI callback can update the window and register another callback.
        let result = invoke(&mut *callback);
        let mut callbacks = self.callbacks.borrow_mut();
        let slot = slot(&mut callbacks);
        if slot.is_none() {
            *slot = Some(callback);
        }
        Some(result)
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.get() && !self.closed.get()
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.visible.get() && !self.closed.get()
    }

    pub(crate) fn show(&self, visible: bool) {
        if visible {
            self.sdl.borrow_mut().show();
        } else {
            self.sdl.borrow_mut().hide();
        }
    }

    pub(crate) fn activate(&self) {
        self.sdl.borrow_mut().raise();
    }

    pub(crate) fn request_close(&self) {
        if self.closed.get()
            || self.with_callback(
                |callbacks| &mut callbacks.should_close,
                |callback| callback(),
            ) == Some(false)
        {
            return;
        }
        log::debug!("closing webOS window {}", self.id);
        self.closed.set(true);
        let close = self.callbacks.borrow_mut().close.take();
        if let Some(close) = close {
            close();
        }
    }

    pub(crate) fn time_until_frame(&self) -> Option<Duration> {
        (self.is_visible() && self.frame_pending.get()).then(|| {
            self.next_frame
                .get()
                .saturating_duration_since(Instant::now())
        })
    }

    pub(crate) fn frame_if_due(&self) {
        if self.time_until_frame().is_some_and(|time| time.is_zero()) {
            self.frame_pending.set(false);
            self.next_frame
                .set(Instant::now() + self.display.interval());
            let force_render = self.force_frame.replace(false);
            self.with_callback(
                |callbacks| &mut callbacks.frame,
                |frame| {
                    frame(RequestFrameOptions {
                        require_presentation: true,
                        force_render,
                        signal_source: FrameRequestSource::LocalSchedule,
                        ..Default::default()
                    });
                },
            );
        }
    }

    fn force_frame(&self) {
        self.frame_pending.set(true);
        self.force_frame.set(true);
    }

    fn set_visible(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
            self.with_callback(
                |callbacks| &mut callbacks.visibility,
                |callback| {
                    callback(if visible {
                        WindowVisibility::Visible
                    } else {
                        WindowVisibility::Hidden
                    });
                },
            );
            if visible {
                self.force_frame();
            }
        }
    }

    fn update_geometry(&self) {
        let geometry = Geometry::read(&self.sdl.borrow());
        if self.geometry.replace(geometry) != geometry {
            self.renderer
                .borrow_mut()
                .update_drawable_size(geometry.physical);
            self.with_callback(
                |callbacks| &mut callbacks.resize,
                |callback| {
                    callback(geometry.logical, geometry.scale);
                },
            );
            self.force_frame();
        }
    }

    fn dispatch(&self, event: PlatformInput) -> bool {
        self.with_callback(
            |callbacks| &mut callbacks.input,
            |callback| {
                let result = callback(event);
                !result.propagate || result.default_prevented
            },
        )
        .unwrap_or(false)
    }

    fn update_keyboard(&self, mask: sdl2::keyboard::Mod) -> Modifiers {
        let state = input::keyboard_state(mask);
        if self.keyboard.replace(state) != state {
            self.dispatch(PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                modifiers: state.0,
                capslock: state.1,
            }));
        }
        state.0
    }

    fn edit_text(&self, edit: impl FnOnce(&mut PlatformInputHandler)) {
        let handler = self.input_handler.borrow_mut().take();
        if let Some(mut handler) = handler {
            edit(&mut handler);
            let mut slot = self.input_handler.borrow_mut();
            if slot.is_none() {
                *slot = Some(handler);
            }
        }
    }

    fn native_event(&self, event: WindowEvent) {
        match event {
            WindowEvent::Close => self.request_close(),
            WindowEvent::Shown | WindowEvent::Restored | WindowEvent::Maximized => {
                self.set_visible(true);
                self.update_geometry();
            }
            WindowEvent::Hidden | WindowEvent::Minimized => self.set_visible(false),
            WindowEvent::Exposed => self.force_frame(),
            WindowEvent::SizeChanged(..) | WindowEvent::Resized(..) => self.update_geometry(),
            WindowEvent::Moved(..) => {
                self.with_callback(|callbacks| &mut callbacks.moved, |callback| callback());
            }
            WindowEvent::DisplayChanged(_) => {
                self.update_geometry();
                self.with_callback(|callbacks| &mut callbacks.display, |callback| callback());
            }
            WindowEvent::FocusGained | WindowEvent::FocusLost => {
                let active = event == WindowEvent::FocusGained;
                self.active.set(active);
                self.with_callback(
                    |callbacks| &mut callbacks.active,
                    |callback| callback(active),
                );
                if !active {
                    self.update_keyboard(sdl2::keyboard::Mod::NOMOD);
                }
            }
            WindowEvent::Enter | WindowEvent::Leave => {
                let hovered = event == WindowEvent::Enter;
                self.hovered.set(hovered);
                self.with_callback(
                    |callbacks| &mut callbacks.hover,
                    |callback| callback(hovered),
                );
                if !hovered {
                    self.dispatch(PlatformInput::MouseExited(MouseExitEvent {
                        position: self.mouse.get(),
                        modifiers: self.keyboard.get().0,
                        ..Default::default()
                    }));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn event(&self, event: Event) {
        if self.closed.get() {
            return;
        }
        let position = |x: i32, y: i32| {
            log::trace!("SDL pointer position ({x}, {y})");
            let position = point(px(x as f32), px(y as f32));
            self.mouse.set(position);
            position
        };
        let modifiers = self.keyboard.get().0;
        match event {
            Event::Window { win_event, .. } => self.native_event(win_event),
            Event::KeyDown {
                keycode,
                keymod,
                repeat,
                ..
            } => {
                let modifiers = self.update_keyboard(keymod);
                if let Some(code) = keycode {
                    let handled = self.dispatch(PlatformInput::KeyDown(KeyDownEvent {
                        keystroke: input::keystroke(code, modifiers),
                        is_held: repeat,
                        prefer_character_input: false,
                    }));
                    if !handled && !repeat && matches!(code, Keycode::AC_BACK | Keycode::ESCAPE) {
                        self.request_close();
                    }
                }
            }
            Event::KeyUp {
                keycode, keymod, ..
            } => {
                let modifiers = self.update_keyboard(keymod);
                if let Some(code) = keycode {
                    self.dispatch(PlatformInput::KeyUp(KeyUpEvent {
                        keystroke: input::keystroke(code, modifiers),
                    }));
                }
            }
            Event::TextInput { text, .. } => {
                self.edit_text(|handler| handler.replace_text_in_range(None, &text));
            }
            Event::TextEditing {
                text,
                start,
                length,
                ..
            } => {
                self.edit_text(|handler| {
                    let range = input::composition_range(&text, start, length);
                    handler.replace_and_mark_text_in_range(None, &text, range);
                });
            }
            Event::MouseMotion {
                x, y, mousestate, ..
            } => {
                self.dispatch(PlatformInput::MouseMove(MouseMoveEvent {
                    position: position(x, y),
                    pressed_button: input::pressed_button(mousestate),
                    modifiers,
                }));
            }
            Event::MouseButtonDown {
                mouse_btn,
                clicks,
                x,
                y,
                ..
            } => {
                if let Some(button) = input::mouse_button(mouse_btn) {
                    log::trace!("SDL mouse button down: {button:?}");
                    self.dispatch(PlatformInput::MouseDown(MouseDownEvent {
                        position: position(x, y),
                        button,
                        click_count: clicks.into(),
                        modifiers,
                        first_mouse: !self.active.get(),
                    }));
                }
            }
            Event::MouseButtonUp {
                mouse_btn,
                clicks,
                x,
                y,
                ..
            } => {
                if let Some(button) = input::mouse_button(mouse_btn) {
                    log::trace!("SDL mouse button up: {button:?}");
                    self.dispatch(PlatformInput::MouseUp(MouseUpEvent {
                        position: position(x, y),
                        button,
                        click_count: clicks.into(),
                        modifiers,
                    }));
                }
            }
            Event::MouseWheel {
                precise_x,
                precise_y,
                direction,
                mouse_x,
                mouse_y,
                ..
            } => {
                let sign = if direction == MouseWheelDirection::Flipped {
                    -1.0
                } else {
                    1.0
                };
                self.dispatch(PlatformInput::Scroll(ScrollEvent {
                    position: position(mouse_x, mouse_y),
                    delta: ScrollDelta::Lines(point(precise_x * sign, precise_y * sign)),
                    modifiers,
                    ..Default::default()
                }));
            }
            _ => {}
        }
    }
}

impl Drop for WindowState {
    fn drop(&mut self) {
        self.sdl.get_mut().subsystem().text_input().stop();
        self.renderer.get_mut().destroy();
        if let Some(close) = self.callbacks.get_mut().close.take() {
            close();
        }
    }
}

impl HasWindowHandle for NativeWindow {
    fn window_handle(&self) -> Result<RawHandle<'_>, HandleError> {
        self.0.handles.window_handle()
    }
}
impl HasDisplayHandle for NativeWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.handles.display_handle()
    }
}

impl PlatformWindow for NativeWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.content_size())
    }
    fn is_maximized(&self) -> bool {
        self.is_fullscreen() || self.0.sdl.borrow().is_maximized()
    }
    fn window_bounds(&self) -> WindowBounds {
        if self.is_fullscreen() {
            WindowBounds::Fullscreen(self.bounds())
        } else {
            WindowBounds::Windowed(self.bounds())
        }
    }
    fn content_size(&self) -> Size<Pixels> {
        self.0.geometry.get().logical
    }
    fn resize(&mut self, size: Size<Pixels>) {
        let result = self.0.sdl.borrow_mut().set_size(
            f32::from(size.width).round().max(1.0) as u32,
            f32::from(size.height).round().max(1.0) as u32,
        );
        if let Err(error) = result {
            log::warn!("SDL resize failed: {error}");
        }
    }
    fn scale_factor(&self) -> f32 {
        self.0.geometry.get().scale
    }
    fn appearance(&self) -> WindowAppearance {
        WindowAppearance::Dark
    }
    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.0.display.clone())
    }
    fn mouse_position(&self) -> Point<Pixels> {
        self.0.mouse.get()
    }
    fn modifiers(&self) -> Modifiers {
        self.0.keyboard.get().0
    }
    fn capslock(&self) -> Capslock {
        self.0.keyboard.get().1
    }
    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        self.0.input_handler.replace(Some(input_handler));
    }
    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.0.input_handler.take()
    }
    fn prompt(
        &self,
        _: PromptLevel,
        _: &str,
        _: Option<&str>,
        _: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        None
    }
    fn activate(&self) {
        self.0.activate();
    }
    fn is_active(&self) -> bool {
        self.0.is_active()
    }
    fn visibility(&self) -> WindowVisibility {
        if self.0.is_visible() {
            WindowVisibility::Visible
        } else {
            WindowVisibility::Hidden
        }
    }
    fn is_hovered(&self) -> bool {
        self.0.hovered.get()
    }
    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }
    fn set_title(&mut self, title: &str) {
        if let Err(error) = self.0.sdl.borrow_mut().set_title(title) {
            log::warn!("SDL set_title failed: {error}");
        }
    }
    fn set_background_appearance(&self, _: WindowBackgroundAppearance) {}
    fn minimize(&self) {
        self.0.sdl.borrow_mut().minimize();
    }
    fn zoom(&self) {
        self.0.sdl.borrow_mut().maximize();
    }
    fn toggle_fullscreen(&self) {
        let mode = if self.is_fullscreen() {
            FullscreenType::Off
        } else {
            FullscreenType::Desktop
        };
        if let Err(error) = self.0.sdl.borrow_mut().set_fullscreen(mode) {
            log::warn!("SDL fullscreen change failed: {error}");
        }
    }
    fn is_fullscreen(&self) -> bool {
        self.0.sdl.borrow().fullscreen_state() != FullscreenType::Off
    }
    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        let window = Rc::downgrade(&self.0);
        Some(Rc::new(move || {
            if let Some(window) = window.upgrade() {
                window.frame_pending.set(true);
            }
        }))
    }
    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.0.callbacks.borrow_mut().frame = Some(callback);
    }
    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        self.0.callbacks.borrow_mut().input = Some(callback);
    }
    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.callbacks.borrow_mut().active = Some(callback);
    }
    fn on_visibility_change(&self, callback: Box<dyn FnMut(WindowVisibility)>) {
        self.0.callbacks.borrow_mut().visibility = Some(callback);
    }
    fn on_hover_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.callbacks.borrow_mut().hover = Some(callback);
    }
    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.0.callbacks.borrow_mut().resize = Some(callback);
    }
    fn on_moved(&self, callback: Box<dyn FnMut()>) {
        self.0.callbacks.borrow_mut().moved = Some(callback);
    }
    fn on_display_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.callbacks.borrow_mut().display = Some(callback);
    }
    fn on_should_close(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.callbacks.borrow_mut().should_close = Some(callback);
    }
    fn on_hit_test_window_control(&self, _: Box<dyn FnMut() -> Option<WindowControlArea>>) {}
    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.callbacks.borrow_mut().close = Some(callback);
    }
    fn on_appearance_changed(&self, _: Box<dyn FnMut()>) {}
    fn draw(&self, scene: &Scene) {
        if !self.0.is_visible() {
            return;
        }
        let mut renderer = self.0.renderer.borrow_mut();
        if renderer.device_lost() {
            if let Err(error) = renderer.recover(&self.0.handles) {
                log::warn!("GPU recovery failed: {error:#}");
                self.0
                    .next_frame
                    .set(Instant::now() + Duration::from_millis(250));
            }
            self.0.force_frame();
        } else {
            let presented = renderer.draw(scene);
            if presented {
                log::debug!("presented GPUI frame");
            }
            if !presented || renderer.needs_redraw() {
                self.schedule_frame();
            }
        }
    }
    fn schedule_frame(&self) {
        self.0.frame_pending.set(true);
    }
    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.renderer.borrow().sprite_atlas().clone()
    }
    fn is_subpixel_rendering_supported(&self) -> bool {
        self.0.renderer.borrow().supports_dual_source_blending()
    }
    fn map_window(&mut self) -> Result<()> {
        if self.0.initial_show {
            self.0.show(true);
        }
        Ok(())
    }
    fn gpu_specs(&self) -> Option<GpuSpecs> {
        self.0.renderer.borrow().gpu_specs()
    }
    fn update_ime_position(&self, bounds: Bounds<Pixels>) {
        let rect = sdl2::rect::Rect::new(
            f32::from(bounds.origin.x) as i32,
            f32::from(bounds.origin.y) as i32,
            f32::from(bounds.size.width).max(1.0) as u32,
            f32::from(bounds.size.height).max(1.0) as u32,
        );
        self.0.sdl.borrow().subsystem().text_input().set_rect(rect);
    }
    fn show_soft_keyboard(&self) {
        self.0.sdl.borrow().subsystem().text_input().start();
    }
    fn hide_soft_keyboard(&self) {
        self.0.sdl.borrow().subsystem().text_input().stop();
    }
    fn text_input_state_changed(&self, change: TextInputStateChange) {
        match change {
            TextInputStateChange::FocusGained => self.show_soft_keyboard(),
            TextInputStateChange::FocusLost => self.hide_soft_keyboard(),
            _ => {}
        }
    }
}
