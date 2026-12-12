use std::{mem::MaybeUninit, ops::Range, ptr};

use gpui::{Capslock, Keystroke, Modifiers, MouseButton};
use sdl2::{
    EventPump,
    event::Event,
    keyboard::{Keycode, Mod},
    mouse, sys,
};

pub(crate) struct NativeEvents {
    // Keeps SDL's singleton event pump alive on the main thread.
    _pump: EventPump,
}

impl NativeEvents {
    pub(crate) fn new(pump: EventPump) -> Self {
        Self { _pump: pump }
    }

    pub(crate) fn poll(&mut self) -> Option<Event> {
        self.read(None)
    }

    pub(crate) fn wait_timeout(&mut self, millis: i32) -> Option<Event> {
        self.read(Some(millis))
    }

    fn read(&mut self, timeout: Option<i32>) -> Option<Event> {
        // SAFETY: the event pump is owned by this thread. SDL initializes the event
        // when it reports success. Key fields are accessed only on keyboard events.
        let mut raw = MaybeUninit::uninit();
        unsafe {
            let ready = match timeout {
                Some(millis) => sys::SDL_WaitEventTimeout(raw.as_mut_ptr(), millis),
                None => sys::SDL_PollEvent(raw.as_mut_ptr()),
            };
            if ready != 1 {
                return None;
            }
            let mut raw = raw.assume_init();
            let kind = raw.type_;
            if kind == sys::SDL_EventType::SDL_KEYDOWN as u32
                || kind == sys::SDL_EventType::SDL_KEYUP as u32
            {
                // SDL-webOS adds scancodes absent from rust-sdl2's sys enum.
                // Read the integer representation before converting the event.
                let scan = ptr::addr_of!(raw.key.keysym.scancode).cast::<u32>().read();
                const SDL_SCANCODE_WEBOS_BACK: u32 = 482;
                if scan == SDL_SCANCODE_WEBOS_BACK {
                    raw.key.keysym.scancode = sys::SDL_Scancode::SDL_SCANCODE_AC_BACK;
                    raw.key.keysym.sym = Keycode::AC_BACK.into_i32();
                } else if sdl2::keyboard::Scancode::from_i32(scan as i32).is_none() {
                    raw.key.keysym.scancode = sys::SDL_Scancode::SDL_SCANCODE_UNKNOWN;
                }
            }
            Some(Event::from_ll(raw))
        }
    }
}

// SDL reports character offsets, GPUI's input handler takes UTF-16 code units.
pub(crate) fn composition_range(text: &str, start: i32, length: i32) -> Option<Range<usize>> {
    let start = usize::try_from(start).ok()?;
    let length = usize::try_from(length).ok()?;
    let mut chars = text.chars();
    let offset = chars
        .by_ref()
        .take(start)
        .map(char::len_utf16)
        .sum::<usize>();
    let span = chars.take(length).map(char::len_utf16).sum::<usize>();
    Some(offset..offset + span)
}

pub(crate) fn keyboard_state(mask: Mod) -> (Modifiers, Capslock) {
    (
        Modifiers {
            control: mask.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD),
            alt: mask.intersects(Mod::LALTMOD | Mod::RALTMOD),
            shift: mask.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD),
            platform: mask.intersects(Mod::LGUIMOD | Mod::RGUIMOD),
            function: false,
        },
        Capslock {
            on: mask.contains(Mod::CAPSMOD),
        },
    )
}

pub(crate) fn keystroke(code: Keycode, modifiers: Modifiers) -> Keystroke {
    let key = match code {
        Keycode::AC_BACK | Keycode::ESCAPE => "escape".into(),
        Keycode::RETURN | Keycode::KP_ENTER => "enter".into(),
        Keycode::SPACE => "space".into(),
        Keycode::PAGEUP => "pageup".into(),
        Keycode::PAGEDOWN => "pagedown".into(),
        Keycode::LCTRL | Keycode::RCTRL => "control".into(),
        Keycode::LALT | Keycode::RALT => "alt".into(),
        Keycode::LSHIFT | Keycode::RSHIFT => "shift".into(),
        Keycode::LGUI | Keycode::RGUI => "super".into(),
        _ => code.name().to_lowercase(),
    };
    // SDL TextInput carries the driver-resolved text, including IME commits.
    Keystroke {
        key,
        modifiers,
        key_char: None,
    }
}

pub(crate) fn mouse_button(button: mouse::MouseButton) -> Option<MouseButton> {
    Some(match button {
        mouse::MouseButton::Left => MouseButton::Left,
        mouse::MouseButton::Right => MouseButton::Right,
        mouse::MouseButton::Middle => MouseButton::Middle,
        mouse::MouseButton::X1 => MouseButton::Navigate(gpui::NavigationDirection::Back),
        mouse::MouseButton::X2 => MouseButton::Navigate(gpui::NavigationDirection::Forward),
        mouse::MouseButton::Unknown => return None,
    })
}

pub(crate) fn pressed_button(state: mouse::MouseState) -> Option<MouseButton> {
    state.pressed_mouse_buttons().find_map(mouse_button)
}

pub(crate) fn cursor(style: gpui::CursorStyle) -> mouse::SystemCursor {
    use gpui::CursorStyle::*;
    use mouse::SystemCursor as S;
    match style {
        IBeam | IBeamCursorForVerticalLayout => S::IBeam,
        Crosshair => S::Crosshair,
        ClosedHand | OpenHand | PointingHand | DragLink | DragCopy => S::Hand,
        ResizeLeft | ResizeRight | ResizeLeftRight | ResizeColumn => S::SizeWE,
        ResizeUp | ResizeDown | ResizeUpDown | ResizeRow => S::SizeNS,
        ResizeUpLeftDownRight => S::SizeNWSE,
        ResizeUpRightDownLeft => S::SizeNESW,
        OperationNotAllowed => S::No,
        Arrow | ContextualMenu => S::Arrow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_converts_scalar_indices_to_utf16_and_clamps_to_text() {
        let text = "a😀木";
        assert_eq!(composition_range(text, 1, 1), Some(1..3));
        assert_eq!(composition_range(text, 2, 9), Some(3..4));
        assert_eq!(composition_range(text, 5, 0), Some(4..4));
        assert_eq!(composition_range(text, -1, 0), None);
        assert_eq!(composition_range(text, 0, -1), None);
    }

    #[test]
    fn remote_keys_use_gpui_binding_names() {
        for (code, expected) in [
            (Keycode::UP, "up"),
            (Keycode::DOWN, "down"),
            (Keycode::LEFT, "left"),
            (Keycode::RIGHT, "right"),
            (Keycode::RETURN, "enter"),
            (Keycode::KP_ENTER, "enter"),
            (Keycode::AC_BACK, "escape"),
            (Keycode::ESCAPE, "escape"),
        ] {
            let key = keystroke(code, Modifiers::default());
            assert_eq!(key.key, expected);
            assert_eq!(key.key_char, None);
        }
    }

    #[test]
    fn text_is_committed_separately_from_shortcuts() {
        let (modifiers, capslock) = keyboard_state(Mod::RCTRLMOD | Mod::LSHIFTMOD | Mod::CAPSMOD);
        let key = keystroke(Keycode::A, modifiers);
        assert!(key.modifiers.control && key.modifiers.shift && capslock.on);
        assert!(!key.modifiers.alt && !key.modifiers.platform);
        assert_eq!(key.key, "a");
        assert_eq!(key.key_char, None);
    }

    #[test]
    fn extra_pointer_buttons_navigate() {
        assert_eq!(mouse_button(mouse::MouseButton::Unknown), None);
        assert_eq!(
            mouse_button(mouse::MouseButton::Left),
            Some(MouseButton::Left)
        );
        assert_eq!(
            mouse_button(mouse::MouseButton::X1),
            Some(MouseButton::Navigate(gpui::NavigationDirection::Back))
        );
        assert_eq!(
            mouse_button(mouse::MouseButton::X2),
            Some(MouseButton::Navigate(gpui::NavigationDirection::Forward))
        );
    }
}
