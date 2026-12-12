![GPUI on webOS](https://raw.githubusercontent.com/sundermann/gpui-webos/main/.github/assets/launcher.webp)

# gpui-webos

Build native LG webOS TV apps in Rust with [GPUI](https://github.com/zed-industries/gpui/tree/v0.3.0).
SDL-webOS opens a fullscreen Wayland window and maps remote and pointer input
to GPUI events. GPUI renders through wgpu using the TV’s EGL and OpenGL ES drivers.

[API reference](https://docs.rs/gpui-webos) ·
[Remote input](#webos-input-and-lifecycle) ·
[TV examples](#webos-examples)

## Build your first webOS TV app

**Remote Keys** displays the GPUI key names for your remote’s buttons.
Press **OK** and the screen will read “You pressed enter”.

- **Build** with Rust 1.100 or later, a shell with `curl` and `tar`, and Docker
  on ARM64 or x86-64. Linux users can also [use the SDK directly](#build-for-webos-without-docker).
- **Install** with the [webOS CLI](https://webostv.developer.lge.com/develop/tools/cli-dev-guide)
  after enabling Developer Mode on your TV and registering the device.

### Create the project

```sh
cargo new remote-keys
cd remote-keys
```

Replace the empty `[dependencies]` section in `Cargo.toml`. Import GPUI 0.3.0
through `gpui_webos::gpui` so your views use the same types as the backend.

```toml
[dependencies]
gpui-webos = "0.1"
anyhow = "1"
```

### Graphics patches for webOS

Add both patches to the same file, including for Docker builds. In a workspace,
put them in the **root `Cargo.toml`** because [Cargo ignores patches in dependencies](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html#the-patch-section).

```toml
[patch.crates-io]
wgpu = { git = "https://github.com/sundermann/wgpu", rev = "668219081552a33412d4094a7a3115f7ad55d07a" }
khronos-egl = { git = "https://github.com/zed-industries/khronos-egl", rev = "42214b36347b108fd9630ca6254b96dde59e04fe" }
```

The [wgpu patch](https://github.com/sundermann/wgpu/tree/668219081552a33412d4094a7a3115f7ad55d07a)
accepts the TV’s EGL window configuration and requests a Wayland back buffer.
The [EGL patch](https://github.com/zed-industries/khronos-egl/commit/42214b36347b108fd9630ca6254b96dde59e04fe)
handles driver calls that fail without setting an error code.

### Show remote input on screen

Replace `src/main.rs` with the code below. Give the view focus when the
window opens so the remote works before the first pointer click.

```rust,no_run
use gpui_webos::gpui::{
    FocusHandle, KeyDownEvent, QuitMode, SharedString, Window, WindowOptions, div, prelude::*, px,
    rgb,
};

struct RemoteKeys {
    focus: FocusHandle,
    label: SharedString,
}

impl Render for RemoteKeys {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x121b25))
            .text_color(rgb(0x84dfbf))
            .text_size(px(56.0))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if key != "escape" {
                    view.label = format!("You pressed {key}").into();
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(self.label.clone())
    }
}

fn main() -> anyhow::Result<()> {
    gpui_webos::application()?
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            cx.open_window(WindowOptions::default(), |window, cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                cx.new(|_| RemoteKeys {
                    focus,
                    label: "Press an arrow or OK".into(),
                })
            })
            .detach_and_log_err(cx);
        });
    Ok(())
}
```

Call `application()` once on the main thread. GPUI opens windows
asynchronously, so await the task or detach it as shown above.

### Prepare the webOS package

Cargo fetches the library as a dependency. To use the Dockerfile and packager
that ship with it, extract the release archive under `target`. Copy the
sample metadata and icon into your project.

```sh
mkdir -p target/webos
curl -fsSL https://crates.io/api/v1/crates/gpui-webos/0.1.0/download \
    | tar -xz -C target/webos --strip-components=1
cp -R target/webos/examples/webos .
```

In `webos/appinfo.json`, set `id` to `com.example.remotekeys`, `title` to
`Remote Keys` and `vendor` to your name. Leave `main` set to `app`. The packager
stores the executable under that name in the IPK.

### Build the IPK with Docker

Build the image once. It supplies Rust, the ARMv7 soft-float target and the
[buildroot-nc4 SDK](https://github.com/openlgtv/buildroot-nc4/releases/tag/2026.11-webos).

```sh
docker build -t gpui-webos-build target/webos
```

Run these two commands after each code change to cross-compile and package
the app. Keep the executable’s symbol table intact for the ARM checks.

```sh
docker run --rm -v "$PWD:/work" gpui-webos-build \
    cargo build --release --target armv7-unknown-linux-gnueabi

docker run --rm -v "$PWD:/work" gpui-webos-build \
    python3 target/webos/tools/package.py \
    --binary target/armv7-unknown-linux-gnueabi/release/remote-keys \
    --appinfo webos/appinfo.json --icon webos/icon.png
```

Commit the generated `Cargo.lock` to keep the same dependency versions in CI.

### Install and launch on the TV

Replace `tv` with your device name in the webOS CLI.

```sh
ares-install -d tv dist/com.example.remotekeys_0.1.0_arm.ipk
ares-launch -d tv com.example.remotekeys
```

Press **Up** to see “You pressed up”. Try **OK**, then press **Back** to exit.

## webOS input and lifecycle

| Remote input | GPUI event | How to handle it |
| --- | --- | --- |
| Direction pad | `up`, `down`, `left`, `right` | Move focus or change the selection in `on_key_down`. |
| OK | `enter` | Activate the focused item. |
| Back | `escape` | Dismiss a dialog, go back one screen or exit. |
| Magic Remote pointer | Mouse movement, clicks and scrolling | Use GPUI’s pointer and click handlers. |

An unhandled **Back** requests window closure. If you dismiss a dialog or
return to a previous screen, call `cx.stop_propagation()` to keep the app
open. At the root screen, let `escape` propagate as Remote Keys does.

### Configure SDL-webOS

By default, the app receives Back and cloud gaming is disabled. To change
SDL settings before initialization, use `application_with_hints` in place of
`application`. For example, this sets a three-second cursor timeout.

```rust,no_run
use gpui_webos::hints::Hint;
use std::time::Duration;

fn tv_application() -> anyhow::Result<gpui_webos::gpui::Application> {
    gpui_webos::application_with_hints(&[Hint::CursorSleepTime(Duration::from_secs(3))])
}
```

See [`Hint`](https://docs.rs/gpui-webos/latest/gpui_webos/hints/enum.Hint.html)
for window types, key policies and custom SDL hints. Later hints override
earlier ones. Environment variables and SDL override-priority hints take
precedence. Only the SDL backend accepts nonempty hints.

### Window and lifecycle

- Use one fullscreen window. Draw menus, dialogs and popups inside it.
- GPUI uses LG Smart UI as the system font and reports a dark appearance.
  The backend supports text input, IME composition and the clipboard.
- Drawing pauses while the window is hidden or minimized. GPUI receives
  foreground and background lifecycle events.
- Native file dialogs, system menus, credential storage, screen capture
  and accessibility integration are unavailable on the TV backend.

## Build for webOS without Docker

On Linux, install Rust 1.100 or later, CMake, pkg-config, gawk, curl, Python 3
and standard build tools. Extract the [ARM TV SDK](https://github.com/openlgtv/buildroot-nc4/releases/tag/2026.11-webos),
run `relocate-sdk.sh` in its final location and export `WEBOS_SDK` pointing
to that directory.

After [preparing the package](#prepare-the-webos-package), run these commands
from your app directory. Then [install the IPK](#install-and-launch-on-the-tv).

```sh
rustup target add armv7-unknown-linux-gnueabi
bash target/webos/tools/build-webos.sh --bin remote-keys
python3 target/webos/tools/package.py \
    --binary target/armv7-unknown-linux-gnueabi/release/remote-keys \
    --appinfo webos/appinfo.json --icon webos/icon.png
```

The build links SDL-webOS and the SDK’s glibc polyfills statically. The TV
supplies Wayland, EGL and OpenGL ES. The build uses the bundled SDL archive
when available. Otherwise it builds [SDL-webOS](https://github.com/webosbrew/SDL-webOS/tree/2961f861e962fcf9ddc2b4f1ab278e64baccd2c2)
with CMake.

| Environment variable | Use |
| --- | --- |
| `GPUI_WEBOS_BUILD_DIR` | Share a writable SDL build cache. Populate it before building from source offline. |
| `SDL_SOURCE` | Build from a local SDL-webOS source tree. |
| `SDL_WEBOS_PREFIX` | Use a static installation with `lib/libSDL2.a` and a webOS-enabled `include/SDL2/SDL_config.h`. |

## webOS examples

Run the examples from a **gpui-webos source checkout** or use the
[crate archive](#prepare-the-webos-package) you extracted for Remote Keys.
For the archive only, start in `remote-keys` and restore the original manifest
once so the examples use the TV graphics patches.

```sh
cd target/webos
cp Cargo.toml.orig Cargo.toml
cargo fetch --target armv7-unknown-linux-gnueabi
```

Build the image once for both examples. Replace `tv` with your device name.

```sh
docker build -t gpui-webos-build .
```

### Play Drop Four on a TV

[Drop Four](https://docs.rs/crate/gpui-webos/latest/source/examples/drop_four/main.rs)
is an offline game. Line up four discs horizontally, vertically or diagonally.
Play against the CPU or choose **Options → Play with a friend** to share
one remote. Scores carry over until you change modes or close the app.

| Remote | Keyboard | Action |
| --- | --- | --- |
| Left / Right | Left / Right | Choose a column. The ring marks where the disc will land. |
| OK | Enter or Space | Drop a disc, confirm a choice or play again. |
| Up / Down | Up / Down | Open Options and move between choices. |
| Back | Escape | Close Options. From the board, exit on webOS. |

You can also click a column with the Magic Remote. The
[GPUI view](https://docs.rs/crate/gpui-webos/latest/source/examples/drop_four/view.rs)
scales the board to the display and animates each drop. The
[pixel art](https://docs.rs/crate/gpui-webos/latest/source/examples/drop_four/art.rs)
uses GPUI’s canvas. Test the
[game rules](https://docs.rs/crate/gpui-webos/latest/source/examples/drop_four/game.rs)
without a display using `cargo test --locked --example drop_four`.

```sh
docker run --rm -v "$PWD:/work" gpui-webos-build \
    cargo build --locked --release --target armv7-unknown-linux-gnueabi --example drop_four
docker run --rm -v "$PWD:/work" gpui-webos-build \
    python3 tools/package.py \
    --binary target/armv7-unknown-linux-gnueabi/release/examples/drop_four \
    --appinfo examples/drop_four/appinfo.json --icon examples/drop_four/icon.png
ares-install -d tv dist/org.gpui.webos.dropfour_0.1.0_arm.ipk
ares-launch -d tv org.gpui.webos.dropfour
```

### Run the counter on a TV

The [counter](https://docs.rs/crate/gpui-webos/latest/source/examples/counter.rs)
shows how to share an action between the remote and pointer. Use the arrows
to adjust the value. OK or a click adds one. Back exits. The Docker image
builds this example by default.

```sh
docker run --rm -v "$PWD:/work" gpui-webos-build
docker run --rm -v "$PWD:/work" gpui-webos-build \
    python3 tools/package.py \
    --binary target/armv7-unknown-linux-gnueabi/release/examples/counter \
    --appinfo examples/webos/appinfo.json --icon examples/webos/icon.png
ares-install -d tv dist/org.gpui.webos.counter_0.1.0_arm.ipk
ares-launch -d tv org.gpui.webos.counter
```

## License

`gpui-webos` is licensed under [Apache-2.0](https://docs.rs/crate/gpui-webos/latest/source/LICENSE).
The packager includes the backend and SDL license notices in the IPK.
Pass `--notice` for each additional license file your app needs.

## Other platforms

Use a desktop or browser to iterate on the UI. Test the physical remote,
lifecycle transitions and graphics driver on a TV.

### Desktop

Run `cargo run` from `remote-keys` and use the arrow keys and Enter. To try
the examples, run either command from the checkout or extracted crate.

```sh
cargo run --locked --example drop_four
cargo run --locked --example counter
```

| Platform | Requirements |
| --- | --- |
| macOS | GPUI’s native Metal backend |
| Windows | MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK with `fxc.exe` for Direct3D 11 shaders |
| Linux | Desktop SDL2, Wayland and a wgpu-compatible driver |

### Browser (WebAssembly)

With Python 3.11 or later installed, run the preview and open the printed URL.
On Windows, you can use `py -3` in place of `python3`.

```sh
rustup target add wasm32-unknown-unknown
python3 scripts/preview-web.py
```

Add `--example drop_four` to preview the game. The default is the counter.
The helper installs a matching `wasm-bindgen` CLI if needed and serves the
preview on loopback. Use `--port` to change the port or `--font` to choose a
local TTF or OTF instead of Arial or DejaVu Sans. Stop it with Ctrl+C.

Browser builds use a single thread and try WebGPU, then WebGL2. For your own
app, add `wasm-bindgen = "0.2"` for the WebAssembly target and register font
bytes before opening a window. See the [counter entry point](https://docs.rs/crate/gpui-webos/latest/source/examples/counter.rs)
and [preview page](https://docs.rs/crate/gpui-webos/latest/source/examples/web/index.html)
for the Rust and JavaScript setup.
