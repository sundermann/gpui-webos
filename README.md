![GPUI on webOS](https://raw.githubusercontent.com/sundermann/gpui-webos/main/.github/assets/launcher.webp)

# gpui-webos

Build native LG webOS TV apps in Rust with [GPUI](https://github.com/zed-industries/gpui/tree/v0.3.0).
SDL-webOS opens a fullscreen Wayland window and maps remote and pointer input
to GPUI events. GPUI renders through wgpu using the TV’s EGL and OpenGL ES drivers.

[API reference](https://docs.rs/gpui-webos) ·
[Remote input](#webos-input-and-lifecycle) ·
[TV examples](#webos-examples)

## Add gpui-webos to your app

Use Rust 1.100 or later and import GPUI through `gpui_webos::gpui` so your
views use the same types as the backend.

```toml
[dependencies]
gpui-webos = "0.1"
```

Add both webOS graphics patches to the root `Cargo.toml` of your app or
workspace.
[Cargo patch documentation](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html#the-patch-section)

```toml
[patch.crates-io]
wgpu = { git = "https://github.com/sundermann/wgpu", rev = "668219081552a33412d4094a7a3115f7ad55d07a" }
khronos-egl = { git = "https://github.com/zed-industries/khronos-egl", rev = "42214b36347b108fd9630ca6254b96dde59e04fe" }
```

## webOS examples

- **Counter** shows how to share an action between the remote and pointer.
  [Source](https://docs.rs/crate/gpui-webos/latest/source/examples/counter.rs) ·
  [App manifest and icon](https://docs.rs/crate/gpui-webos/latest/source/examples/webos/)
- **Drop Four** demonstrates a responsive layout, animation and drawing on a
  GPUI canvas.
  [Source, app manifest and icon](https://docs.rs/crate/gpui-webos/latest/source/examples/drop_four/)

From a source checkout, cross-compile both examples with Docker on ARM64 or
x86-64. The image includes Rust, the ARMv7 target and the webOS SDK.

```sh
docker build -t gpui-webos-build .
docker run --rm -v "$PWD:/work" gpui-webos-build \
    cargo build --locked --release --target armv7-unknown-linux-gnueabi --examples
```

The binaries are in `target/armv7-unknown-linux-gnueabi/release/examples`.
The CI workflow shows how the included packager builds IPKs from the example
files. [Example packaging in CI](https://github.com/sundermann/gpui-webos/blob/main/.github/workflows/ci.yml)

## webOS input and lifecycle

Call `gpui_webos::application()` on the main thread. Await or detach
`open_window`’s task and give the view focus when the window opens so the
remote works immediately. [Counter source](https://docs.rs/crate/gpui-webos/latest/source/examples/counter.rs)

| Remote input | GPUI event | How to handle it |
| --- | --- | --- |
| Direction pad | `up`, `down`, `left`, `right` | Move focus or change the selection in `on_key_down`. |
| OK | `enter` | Activate the focused item. |
| Back | `escape` | Dismiss a dialog, go back one screen or exit. |
| Magic Remote pointer | Mouse movement, clicks and scrolling | Use GPUI’s pointer and click handlers. |

An unhandled Back requests window closure. Call `cx.stop_propagation()` after
handling Back inside a dialog or screen. Let it propagate at the root screen
to allow the app to close.

Use one fullscreen window and draw dialogs and popups inside it. Drawing
pauses while hidden or minimized, and GPUI receives foreground and background
lifecycle events. The backend supports text input, IME composition and the
clipboard. Native file dialogs, system menus, credential storage, screen
capture and accessibility integration are unavailable.

By default, the app receives Back and cloud gaming is disabled. Use
`application_with_hints` to change SDL settings before initialization.
[Available hints](https://docs.rs/gpui-webos/latest/gpui_webos/hints/enum.Hint.html)

## Build for webOS without Docker

On Linux, install CMake, pkg-config, gawk, curl and standard build tools.
Extract the ARM TV SDK, run `relocate-sdk.sh` in its final location and export
`WEBOS_SDK` to that directory.
[ARM TV SDK](https://github.com/openlgtv/buildroot-nc4/releases/tag/2026.11-webos)

Build the examples from a source checkout.

```sh
rustup target add armv7-unknown-linux-gnueabi
bash tools/build-webos.sh --locked --examples
```

For your own app, run the checkout’s `tools/build-webos.sh` from your app
directory with your Cargo build arguments, such as `--bin my-app`.

Release crates bundle the static SDL-webOS library. Source checkouts build
SDL-webOS with CMake by default.

| Environment variable | Use |
| --- | --- |
| `GPUI_WEBOS_BUILD_DIR` | Share a writable SDL build cache. Populate it before building from source offline. |
| `SDL_SOURCE` | Build from a local SDL-webOS source tree. |
| `SDL_WEBOS_PREFIX` | Use a static installation with `lib/libSDL2.a` and a webOS-enabled `include/SDL2/SDL_config.h`. |

## Desktop and browser development

Run the examples from a source checkout with
`cargo run --locked --example counter` or `cargo run --locked --example drop_four`.
Run Drop Four’s game logic tests without a display using
`cargo test --locked --example drop_four`.

| Platform | Requirements |
| --- | --- |
| macOS | GPUI’s native Metal backend |
| Windows | MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK with `fxc.exe` for Direct3D 11 shaders |
| Linux | Desktop SDL2, Wayland and a wgpu-compatible driver |

To preview the examples in a browser, install Python 3.11 or later and run
the following from the checkout. Open the printed URL.
On Windows, use `py -3` if `python3` is unavailable.

```sh
rustup target add wasm32-unknown-unknown
python3 scripts/preview-web.py
```

The preview defaults to Counter. Pass `--example drop_four` to run Drop Four
or `--help` to see preview options. For your own WebAssembly app, use
`wasm-bindgen` and register font bytes before opening a window.
[Rust entry point](https://docs.rs/crate/gpui-webos/latest/source/examples/counter.rs) ·
[Preview page](https://docs.rs/crate/gpui-webos/latest/source/examples/web/index.html)

Test remote input, lifecycle transitions and graphics on a physical TV.

## License

The packager includes the backend and SDL license notices in the IPK. Pass
`--notice` for each additional license file your app needs.
[Apache-2.0 license](https://docs.rs/crate/gpui-webos/latest/source/LICENSE)
