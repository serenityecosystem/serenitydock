# 🧱 Serenity Dock architecture

**English** · [Bahasa Indonesia](ARCHITECTURE.id.md)

## 🎯 Technical goals

- Fully native Rust: the `windows` crate for Win32/WinRT, Windows.UI.Composition + Direct2D + DirectWrite for rendering, no WebView.
- Idle memory target of 25 to 40 MB and CPU close to zero. Frames are rendered only while something animates or data changes.
- One code base for x64 and ARM64.
- Never leave the system in a broken state: the built-in taskbar and the AppBar are always restored, including after a crash or a forced kill.

## 🎨 Rendering

Every surface (bar, notch) is a `WS_EX_NOREDIRECTIONBITMAP` popup window whose content comes from a Windows.UI.Composition visual tree:

```text
root (container, clip rounded-rect anti-aliased)
├── backdrop  wallpaper blur (Mica) / host backdrop (Acrylic) / host backdrop + Gaussian blur (Glass)
├── tint      theme colour at the user's opacity
├── content   Direct2D drawing surface (text, icons)
└── outline   1 px line along the edge
```

Why Windows.UI.Composition rather than plain DirectComposition:
- It provides the *host backdrop brush* and the *blurred wallpaper brush*, the same materials Windows 11 uses for Acrylic and Mica, so the effect can be combined with our own rounded corners and an adjustable blur.
- Composition runs on the DWM thread, so while nothing changes our process uses no CPU at all.

The capability table per Windows version lives in `sd-core::backdrop`. In short, Windows 10 does not allow those brushes on desktop windows, so there DWM acrylic (fixed blur) is used with corners from a window region.

Animation: the springs in `sd-core::spring` are computed on the UI thread only while something moves. During that time the loop is paced by `DwmFlush` (one step per vblank); once the springs are at rest, the loop goes back to sleep in `GetMessage`.

## 🧭 Taskbar

- **Window list.** An out-of-context WinEvent hook (create, destroy, show, hide, title, minimize, cloak, foreground) only marks that something changed. The window list is rescanned once after 60 ms without a new event, so a burst of events from a browser changing tab titles does not trigger dozens of scans.
- **App identity.** The window's AppUserModelID when it has one (Store apps, Chrome, Terminal), otherwise the executable path. The result is cached per HWND and dropped as soon as the window is gone.
- **AppBar.** Our own bar window is registered as an AppBar. `ABM_SETPOS` is sent only when the band changes, because every call forces Windows to rearrange all maximized windows. Its handle is recorded in `state\appbar.toml` so the next start can clean up a band left behind after a forced kill.
- **Windows taskbar.** While the bar shows at the bottom, the Windows taskbar is hidden without auto-hide, so its space (the band) stays reserved by Windows; the dock takes that band and does not register a second AppBar. The band is measured from the work area (`sd-core::taskbar::band_from_work_area`): that is exactly where Windows stops maximized windows, in every taskbar size and at every scale. In the Top position, the taskbar is auto-hidden and the dock reserves its own AppBar. The original state is read once and written to `state\taskbar-backup.toml` before the first change. Restoring runs without a lock and is safe to call many times: from the Quit menu, the panic hook, `WM_ENDSESSION`, the emergency hotkey, the next start, and `--restore-taskbar`.

## 🔔 Tray area

While the Windows taskbar is hidden, `sd-win::trayhost` creates a hidden window of class `Shell_TrayWnd` in our own process, so `Shell_NotifyIcon` messages from other apps reach us. Every `WM_COPYDATA` is forwarded unchanged to Explorer's taskbar (with `SendMessageTimeout`), so the Windows tray and the AppBar answers stay exactly as they would without us. Message contents are parsed by `sd-core::tray` (pure logic, tested with byte buffers, malformed input becomes an error). The sender's icon is copied straight away (`CopyIcon`) into a value that destroys it itself, the queue is limited to 512 messages, and the model to 128 icons. When the host stops or the app crashes, our window disappears and Windows goes back to Explorer's; apps are asked to register their icons again through `TaskbarCreated`.

## 🌐 Language and tooltips

- Every text of Serenity Dock's own (settings, dock and tray menus, mini mode, notch, tooltips) lives in `sd-core::i18n` as a `Tr { id, en }` pair. Every place that draws text picks its language with `Tr::get(general.language)`, so switching the language takes effect on the next draw without a restart. The date in the notch keeps following the Windows language.
- Tray area tooltips appear after the pointer rests for 500 ms on an app icon, the ⌃ chevron or the system button, on the bar as well as in the panel. Their position is computed by `sd-core::tooltip::place` (centred on the icon, on the side away from the dock's edge, always on screen) and their size is measured with DirectWrite (`sd-win::text::Text::measure`). The content is the app's own tooltip text (which stays in the app's language), or its program name when the app gives no text. A tooltip is a frosted-glass window that never takes focus and goes away with its value when the pointer leaves, on a click, when a menu or the panel opens or closes, and when settings change.

## 🧩 Crate layers

```text
sd-app ──► sd-win ──► windows crate
   │          │
   ├──► sd-sensors
   ├──► sd-log
   ▼          ▼
        sd-core  (no unsafe, no Win32)
```

| Crate | Contents | `unsafe` |
|---|---|---|
| `sd-core` | settings schema, migration, atomic storage, debounce, sensor IDs, pure geometry, bilingual texts (`i18n`), layout of settings, notch, mini mode and tooltips, tray parser and model | forbidden |
| `sd-log` | `tracing` subscriber, rotating log file | forbidden |
| `sd-sensors` | reading model, provider trait, chain and circuit breaker, polling thread, sysinfo and NVML providers, helper protocol | forbidden |
| `helper/` (.NET 8) | hardware helper based on LibreHardwareMonitor, run separately with admin rights | C# `unsafe` only for the shared memory pointer |
| `sd-win` | windows, composition, text, DWM, OS info, AppBar, Windows taskbar, window tracker, icons, click watch, drop target (files dragged onto the dock), tray host, system status (network, volume, battery), autostart; PDH and battery providers, helper bridge (shared memory, pipe), task installation | allowed, `// SAFETY:` required |
| `sd-app` | message loop, thread wiring, CLI | only through the crates above |

Dependencies always point inwards: `sd-core` knows nothing about Windows, so all logic that can be tested without the OS goes there.

## 🧵 Threads

| Thread | Job |
|---|---|
| UI | taskbar, notch, settings, mini mode, menu and tooltip windows, input, rendering. Sleeps while nothing changes. |
| Shell | hidden window with its own message loop: AppBar, `TaskbarCreated`, `WM_ENDSESSION`, WinEvent hook, emergency hotkey. Stays responsive even when the UI is busy. |
| Sensor | polling every 500 to 5000 ms, only for active indicators. See [SENSORS.md](SENSORS.md). |
| Saver | writes `config.toml` after a debounce (300 ms of quiet, at most 2 s). |

Threads talk through fixed-capacity channels plus `PostMessageW` to wake the UI thread. There are no unbounded queues.

## 📏 Code rules

- `unwrap`, `expect`, `panic!`, `todo!` and `dbg!` are rejected by clippy outside tests.
- Every `unsafe` block carries a `// SAFETY:` comment (`clippy::undocumented_unsafe_blocks = deny`).
- Every Windows resource is wrapped in an RAII type that releases it in `Drop`: handles, HICON, GDI objects, PDH queries, hooks, SHM mappings, pipes, and per-thread COM initialisation.
- OS errors become a `Result` with context. At thread boundaries, the error is logged and the failing component is disabled; the app does not go down with it.
- The release profile uses `panic = "unwind"` so the panic hook gets the chance to restore the taskbar.

## ✅ Phases and verification gates

The list of phases, their contents, status and completion criteria is in [ROADMAP.md](ROADMAP.md). The manual test checklist per phase is in [TESTING.md](TESTING.md).

Gates that apply to every phase:

1. `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test` green in CI for Windows x64, Windows ARM64 and Linux.
2. Unit tests for the core logic of that phase.
3. Error path tests: malformed input, missing resources, failure in the middle of an operation.
4. Manual checklist on a real Windows PC.
