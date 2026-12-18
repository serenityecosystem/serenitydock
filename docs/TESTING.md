# 🧪 Testing

**English** · [Bahasa Indonesia](TESTING.id.md)

## 🤖 Automated

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same commands on Windows x64, Windows ARM64 and Linux (core crates).

A few tests need a real Windows desktop (DWM and a GPU), so they cannot run in CI. Run them on a developer PC:

```powershell
cargo test -p sd-win --test surfaces -- --ignored --test-threads=1
```

| Test | What it checks |
|---|---|
| `every_backdrop_mode_applies_and_draws` | all four backdrops can be applied and text can be drawn without errors |
| `surfaces_do_not_leak_handles_or_gdi_objects` | 25 create-use-destroy cycles of a window + surface; kernel handle, GDI object and USER object counts must stay flat |

The sensor test that checks for handle leaks (`counters_open_and_close_without_leaking_handles`, 1000 PDH query cycles) runs automatically in Windows CI.

## ✅ Manual checklist, Phase 6a

Ticked boxes have been confirmed on the test PC (from reports and screenshots). Unticked ones are waiting to be tested.

The labels below are the English ones (Settings › General › **Language** › English). With Bahasa Indonesia selected, the same items carry the Indonesian labels listed in [TESTING.id.md](TESTING.id.md).

### 6a.1 · New indicators and logo

- [ ] `sd-probe` shows 14 indicators, including "RAM used" (example: 5.5 GB) and "GPU power" (NVIDIA, example: 85 W).
- [x] Compact notch view: the RAM row reads "RAM 5.5 GB (62%)". (Since 6a.3 only with **Indicators in the notch** on.)
- [ ] Notch panel: the Memory and network row holds RAM used, RAM load, Download, Upload; the Power row holds Total and GPU.
- [ ] Turn "RAM used" off in the panel: the compact row changes to "RAM 62%".
- [x] Tray icon without a frame, white on a dark taskbar and dark on a light taskbar; it switches when the Windows theme changes.
- [ ] Settings window: strong blur, the logo above the version number, no Touch mode option any more.
- [x] App icons on the bar keep their real image after changing any setting. If a letter still shows, the log has a `no icon for app` line with the app's name.
- [x] The Start button sits in the middle together with the app icons (Center alignment) and on the left (Left alignment).
- [x] The notch touches the top edge of the screen and the bar the bottom edge, with no gap. Push the pointer all the way up in the middle of the screen: the notch opens. Push all the way down: the pointer is over the bar.
- [ ] Bar position Top: the bar touches the top edge, the notch hangs right below it.

### 6a.2 · Tray area

- [x] Tray icons appear at the right end of the bar; those set in Windows to "show on the taskbar" are on the bar, the rest behind the ⌃ chevron.
- [x] Click the chevron: the hidden icons panel opens above the chevron; click again or move the pointer away: the panel closes.
- [ ] Left-click an icon (for example Discord, Steam): the app opens just like from the Windows taskbar. Double-click works too.
- [ ] Right-click an icon: the app's menu appears and items can be chosen.
- [x] Serenity Dock's own icon is in the tray area and its right-click menu works.
- [ ] Close a tray app (Quit from its menu): its icon leaves the bar within a few seconds.
- [ ] Turn off **Show bar**: the tray area goes away with the bar and the Windows tray is complete as usual.
- [ ] Quit Serenity Dock: the Windows taskbar comes back with all its tray icons.
- [ ] Restart Explorer (Task Manager › Windows Explorer › Restart): within a few seconds the tray icons appear on the bar again.
- [ ] Task Manager: memory and handle count of `serenitydock.exe` stay stable after opening and closing the tray panel 20 times.
- [ ] Every tray icon that is on the Windows taskbar shows up (compare after turning off Show bar).
- [ ] Network, volume and battery icons (if any) at the right end of the bar; a click opens Quick Settings. Change the volume: the icon follows within two seconds.
- [ ] Press the Windows key and click the Start button on the bar many times: the Windows taskbar does not appear (at most a brief flash).
- [x] The hidden icons chevron is a thin chevron, pointing up while closed and down while the panel is open.

### 6a.2 · Fixes after the first test

- [ ] Left-click the Windows Security icon: the app opens. Right-click: its menu appears.
- [ ] Open the chevron panel, then click the desktop or another window: the panel closes.
- [ ] The network icon shows Wi-Fi or cable while online, and changes when the cable is pulled or Wi-Fi is turned off (within 2 seconds).
- [ ] Open Start, then click a running app on the dock: Start closes and the app is in front with focus.
- [ ] Maximize several windows; they all stop exactly at the top edge of the dock.
- [ ] Open Start, Search (Win+S), Task View (Win+Tab) and Win+D: the dock stays.
- [ ] Settings window: the minimize button works, its button is on the dock, and a click on the dock opens it again.

### 6a.2 · Second fixes: blur, tray panel, screen area, settings

**Tray panel**
- [ ] Open the ⌃ chevron panel, left-click an icon inside it: the app reacts and the panel **stays open**.
- [ ] Right-click an icon inside the panel: the app's menu appears and the panel **stays open** below it, also while the pointer moves onto the menu. Choose a menu item or click outside: menu and panel close.
- [ ] Right-click an icon whose menu is slow to appear (Medal, Electron apps) and one with no menu at all: the panel stays open. Go back to the panel and leave again: the panel closes.
- [ ] Move the pointer out of the panel: the panel closes right away, with no delay.
- [ ] Panel open, then left- or right-click anywhere on the dock: the panel closes right away.
- [ ] Panel open, then left- or right-click on the empty desktop: the panel closes instantly (no longer waiting for the pointer to move).
- [ ] Left-click the Cryptomator icon (and other Java apps): its window comes to the front.

**Blur**
- [ ] The settings window, the tray panel and the right-click menus use blur; text stays easy to read over a busy wallpaper as well as a white window. (Strengthened in the third fixes.)

**Right-click menus**
- [x] Right-click an empty part of the dock: a menu appears without Quit. (Its contents changed again in the third fixes.)
- [ ] Right-click an app icon: Open new window, Pin or Unpin, Close window. No Quit.
- [ ] Right-click the Serenity Dock icon in the tray area: Settings, Start with Windows, Quit Serenity Dock. This is the only place to quit.
- [ ] The menu closes when an item is chosen, on a click outside the menu, and when the pointer leaves the menu.

**Screen area and Start**
- [ ] Maximize a window that has never been maximized: its bottom edge lands exactly on the top line of the dock, with no empty space.
- [ ] Restore and maximize again several times: it never goes behind the dock.
- [ ] Press the Windows key or click the Start button on the dock: the Start menu appears right above the dock line.
- [ ] Quick Settings (click the network icon) and the Notification Center also appear above the dock line.
- [ ] The dock's height equals the previous height of the Windows taskbar (48 px at 100% scale).
- [ ] Bar position Top: the Windows taskbar stays hidden, maximized windows stop below the top dock.
- [ ] Turn off "Show bar": the Windows taskbar comes back with its original settings.
- [ ] Quit from the tray menu: the Windows taskbar returns to how it was, including auto-hide if it was on before.

**Settings**
- [ ] The window is more compact (about 660 × 440 at 100% scale).
- [ ] Opacity, Blur and Corners are sliders: a click anywhere on the track jumps there, dragging left and right changes the value and the bar follows right away.
- [ ] Drag a slider past the window's edge: the value stops at 0 or the maximum, it does not get stuck.
- [ ] The Taskbar page holds only Show bar, Position and Icon alignment.
- [ ] Task Manager: memory and handles of `serenitydock.exe` stay stable after opening and closing the right-click menu 20 times.

### 6a.2 · Third fixes: frosted glass, system icons, dock line

**Our own frosted glass**
- [ ] The dock's right-click menu and the tray panel look like the Windows 11 desktop right-click menu: the colours of the wallpaper and the windows behind show through, blurred (not solid black), rounded corners, text stays clear.
- [ ] The settings window uses the same glass, slightly denser so small text stays readable.
- [ ] Windows Transparency effects turned off: menus and panel become solid, no errors.

**Menus**
- [ ] Right-click an empty part of the dock: only Task Manager and Show desktop.
- [ ] Right-click the notch: nothing happens, and the desktop's right-click menu is no longer covered by a Serenity Dock menu.
- [ ] Settings and Quit are only in the Serenity Dock icon's menu in the tray area.

**Tray panel**
- [ ] The Windows volume icon is no longer in the panel (it is already at the right end of the bar).
- [ ] While the microphone is in use (for example recording audio), a microphone icon appears on the bar, outside the panel, the same size as the network and volume icons next to it, and goes away when the microphone is no longer in use.
- [ ] Icons in the panel are 16 px like in Windows, laid out in a nearly square grid (example: 13 icons become 4 columns), tight and aligned.
- [ ] If some other system icon is still in the wrong place: the log has a `tray icon added` line with that icon's `id` and `exe`.

**Dock line**
- [ ] The dock spans the full screen width with square corners, like the Windows taskbar.
- [ ] Maximize a window: the window's bottom line and the dock's top line meet exactly, with no gap and no overlap (zoom into a screenshot to be sure).
- [ ] Change the display scale (100% to 125%) and maximize again: still exact.
- [ ] Switch "Show smaller taskbar buttons" between Always and Never while a window is maximized: window and dock move together, and the lines still meet exactly in both modes.
- [ ] The log has a `dock placed` line; the `dock` value starts right below `work_area` (dock y = y + work area height).

**Dock icon position and order**
- [ ] The Start button and the app icons sit exactly in the middle of the screen (measured over the full dock width, not affected by the width of the tray area).
- [ ] Open a new app: its icon appears on the far right, and the whole group shifts a little to stay centred. Close an app: the group recentres.
- [ ] Drag an app icon left or right: the other icons move aside; let go, and the new order stays. A plain click without dragging still opens/activates the app.
- [ ] The Start button cannot be dragged and is always leftmost in the group.
- [ ] The dragged order of pinned apps is saved in `config.toml` and stays the same after Serenity Dock restarts.
- [ ] Many apps open until they almost touch the tray: the group moves left just enough and does not cover the tray.

**Sizes follow Windows** (Settings › Personalization › Taskbar › Taskbar behaviors › Show smaller taskbar buttons)
- [ ] **Never**: app icons on the dock are 24 px in a 40 px button; tray panel cells are 32 px.
- [ ] **Always**: within 2 seconds the app icons shrink (16 px in a 32 px button), and the bar and tray panel cells get tighter too. The dock's height and the maximized window boundary stay the same, as on the Windows 11 taskbar.
- [ ] **When taskbar is full**: normal icons; open many apps until the dock is full, the icons shrink by themselves, then return to normal after a few are closed.
- [ ] Older Windows versions with the Small/Medium/Large setting (`TaskbarSi`): the dock and the maximized window boundary follow at 32, 48 or 72 px.

### Tray, taskbar, focus and admin audit

Prepare one ordinary app (for example Notepad) and one app run with **Run as administrator** (for example Command Prompt: right-click › Run as administrator). Logs are in `%LOCALAPPDATA%\SerenityDock\logs\`.

**Admin apps and Start**
- [x] Click the admin Command Prompt window until it is active, then click the Start button on the dock: Start opens.
- [x] With the admin window still active, press the Windows key on the keyboard: Start opens. (If not, note it; the physical key is handled by Windows itself, not by SerenityDock.)
- [ ] Admin window active, click the Notepad icon on the dock: Notepad comes to the front with focus.
- [ ] Minimize the admin Command Prompt, then click its icon on the dock: the window comes back and is active (without Alt+Tab).
- [ ] Minimize the admin Command Prompt, then right-click its icon › Restore: the window comes back.
- [ ] Admin window active, right-click an empty part of the dock › Show desktop: the desktop shows.
- [ ] After all of the steps above, the Windows and Alt keys do not feel stuck (type normally in Notepad).

**Start open, then right-click the dock**
- [ ] Open Start (Windows key), then right-click an empty part of the dock: Start closes and the dock menu appears, not covered by Start.
- [ ] Open Start, then right-click an app icon on the dock: Start closes and the app's menu appears.

**App icon right-click menu (like the Windows taskbar)**
- [ ] App with one window: the app's name, Pin to taskbar/Unpin from taskbar, Restore/Minimize/Maximize (the ones that do not apply are greyed out), Close window.
- [ ] App with several windows (for example two Notepad windows): a list of window titles at the top; choosing one brings that window to the front; there is Close all windows.
- [ ] Click the app's name in the menu: a new window of that app opens.

**Icons when the size changes**
- [ ] Switch "Show smaller taskbar buttons" Always ↔ Never five times in a row: every icon keeps its real image, no letters or odd characters.
- [ ] Switch the display scale 100% ↔ 125%: icons stay correct.
- [ ] Open a heavy app (for example Photoshop or a game launcher): if its icon is not ready yet, the dock briefly shows a plain window shape, then switches to the real icon within a few seconds.

**Tray panel, from the screen recording**
- [ ] Open the panel, right-click the Serenity Dock icon inside it: the Serenity Dock menu appears and the panel stays open. Choose an item: that item runs.
- [ ] Right-click Medal, then move the pointer back and forth between the panel and its menu (the menu overlaps the panel): the panel stays open until you click somewhere else.
- [ ] The same for Cryptomator (a Java menu under the pointer) and Claude.
- [ ] After the app's menu is closed with Esc, the panel is still open; a click on the desktop closes it.
- [ ] Panel open for a few minutes without touching it: the icons inside do not flicker in and out.

**Tray**
- [ ] Compare the tray icons with the Windows taskbar (turn off Show bar for a moment): every app that is there is also in SerenityDock, including apps that were already running before SerenityDock started.
- [ ] Icon order on the bar and in the panel: the app opened earliest on the left, the newest on the right. Open and close the panel, change the icon size, restart Explorer: the order stays the same.
- [ ] Press the Windows key a few times, then open a new tray app (for example Discord): its icon still shows up in SerenityDock (within about 2 seconds at most).
- [ ] Force-stop a tray app through Task Manager: its icon disappears within about 2 seconds.

**The Windows taskbar stays hidden**
- [x] Lock the screen (Win+L) and sign in again: the Windows taskbar does not appear (at most for a moment).
- [ ] Unplug and plug in a second monitor, or change the resolution: the Windows taskbar does not appear; if it briefly does, the log has `Windows taskbar was visible again; hidden` and it goes away within 2 seconds.
- [x] Restart Explorer: the Windows taskbar stays hidden, dock and tray recover.

**Memory**
- [ ] Task Manager › Details › the GDI objects and Handles columns for `serenitydock.exe`: note them, then change the icon size 20 times and open and close the tray panel 20 times. The numbers go back to the starting range and do not keep climbing.

### Updating from a zip

- [ ] `powershell -ExecutionPolicy Bypass -File scripts\update-from-zip.ps1` prints the name of the zip it used and "Updated". If there is no zip, the script stops with a clear message without touching the repo.

### Notch without indicators (default)

- [ ] Hover the notch: it opens small with only a large clock and the date, no sensor rows.
- [ ] Click the notch: it does not open the indicator panel.
- [ ] Settings › Notch › **Indicators in the notch** turned on: the sensor rows and the panel are back as before.

### Dragging files onto the dock

- [ ] Drag a file from File Explorer onto the icon of an open app and hold for a moment: the app's window comes to the front, and the file can then be dropped into it.
- [ ] Drop a file onto a pinned app icon (for example Notepad, VS Code, Photoshop): the file opens in that app. Several files at once work too.
- [ ] While dragging over an icon, the cursor shows the copy sign; over an empty part of the dock or a Store app icon, the not-allowed sign.
- [ ] Task Manager: memory and handles stay stable after dragging files onto the dock 20 times.

### 6a.3 · Mini mode

- [ ] Right-click the Serenity Dock tray icon › **Mini mode**: a small table appears at the top right of the screen, on a frosted-glass background.
- [ ] Layout: a row of column headers (LOAD, TEMP, CLOCK, FAN, POWER) above the CPU and GPU rows; a separator line; then the headers RAM, RAM LOAD, DOWN, UP, TOTAL POWER above the SYSTEM row. All columns are equally wide, numbers exactly centred in their column, thin lines between columns.
- [ ] Load and temperature colours: green up to 60, turning yellow towards 70, orange towards 75–80, red from 80 up. Clock, fan, network and power use the normal text colour.
- [ ] Values update every sensor interval, also while the notch is closed.
- [ ] Drag the mini window to a second monitor (and a third, if there is one) and let go: the window moves and stays there. Restart: it appears on that monitor.
- [ ] Monitors with different scales (for example 100% and 150%): after being dropped there, size and text follow that monitor's scale and stay sharp.
- [ ] Drag the mini window somewhere else and let go; restart Serenity Dock: the window appears at its last place.
- [ ] Drag it partly off screen and let go: the window moves back fully onto the screen.
- [ ] Click the mini window or another window: focus does not move to the mini window.
- [ ] Right-click the mini window: the menu **Always on top** and **Close mini mode**. Turn Always on top off: other windows can cover it. Turn it on again: back on top.
- [ ] Settings › Sensors: the **Mini mode** and **Mini mode always on top** toggles work and are saved in `config.toml` (`[mini]`).
- [ ] Mini mode off and the notch closed: CPU of `serenitydock.exe` goes back to 0% (sensors stop reading).
- [ ] Change the display scale: the mini window adjusts its size and stays sharp.
- [ ] Task Manager: memory and handles stay stable after turning mini mode on and off 20 times.

### Language and tooltips

**Language**
- [ ] Settings › General › **Language** › English: the window title, page names, labels, hints and options switch to English right away, without a restart.
- [ ] After switching to English: the dock right-click menu, the app icon menu, the Serenity Dock tray icon menu, the mini mode menu, the mini mode column headers (LOAD, TEMP, FAN, POWER, RAM LOAD, DOWN, UP, TOTAL POWER, SYSTEM) and the notch (panel, "Reading sensors…", "Off") are all in English.
- [ ] The date in the notch keeps following the Windows language.
- [ ] `config.toml` has `language = "en"` under `[general]`; after Serenity Dock restarts, the language is still English. Back to Indonesian: `language = "id"`.
- [ ] Set `language` to an unknown value: the app keeps running and the log records "config change ignored".

**Tooltips**
- [ ] Rest the pointer for about half a second on an app's tray icon on the bar: a frosted-glass tooltip appears above the icon with that app's text (for example Discord's name and status). An app without text: its program name.
- [ ] The same for icons inside the ⌃ chevron panel.
- [ ] The ⌃ chevron: "Show hidden icons" while the panel is closed, "Hide icons" while it is open.
- [ ] The network/volume/battery button: one line per item, for example "Network: Connected over Wi-Fi", "Volume: 40%" or "Muted", "Battery: 80% (charging)".
- [ ] After switching the language back to Bahasa Indonesia, the chevron and system tooltips follow in Indonesian.
- [ ] The tooltip goes away when the pointer moves on, on a left or right click, and when the panel closes. Near the screen edge, the tooltip is not cut off.
- [ ] Bar position Top: the tooltip appears below the icon.
- [ ] Task Manager: memory, handles and GDI objects of `serenitydock.exe` stay stable after showing a tooltip 50 times.

### 6a.1 · Settings, tray, autostart

Run `cargo run --release`.

**Tray icon**
- [x] The Serenity Dock logo appears in the tray area (possibly inside the ^ chevron).
- [ ] Click the icon: the settings window opens in the middle of the screen and is active.
- [ ] Right-click the icon: the menu Settings, Start with Windows, Quit Serenity Dock.
- [ ] Restart Explorer (Task Manager › Windows Explorer › Restart): the tray icon appears again.

**Settings window**
- [ ] Five pages on the left; the active page has a blue line. (Since the language setting, the General page holds Language, Start with Windows and Settings file.)
- [ ] The window can be moved by its title row; the ✕ button and Esc close it; Alt+F4 closes only this window, the app keeps running.
- [ ] Appearance: change Theme, Background, Opacity, Corners; bar and notch change right away.
- [ ] Taskbar: Position Top, then Bottom; the bar moves along.
- [ ] Notch: turn off "Open on hover"; the notch opens only with a click.
- [ ] Sensors: change Read interval to 2 s; the graphs in the panel move more slowly.
- [ ] General: "Open" opens `config.toml`.
- [ ] One second after a change, `config.toml` holds the new value.

**Start with Windows**
- [ ] Turn it on from the settings window or the tray menu.
- [ ] `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v SerenityDock` shows the path of `serenitydock.exe`.
- [ ] Turn it off again: the same command prints "unable to find".

## ✅ Manual checklist, Phase 5

Run `cargo run --release`.

**Three levels**
- [x] The closed notch is a pill holding the clock.
- [x] Hover the notch: it opens to the compact view (clock, date, CPU, GPU, RAM rows).
- [x] Click the open notch: it widens into a panel with four rows (CPU, GPU, Memory and network, Power).
- [x] The animation from compact to panel is smooth, text does not overlap.
- [x] Click the top row of the panel (the clock): back to the compact view.
- [x] Move the pointer away from the notch: back to the pill.

**Panel contents**
- [x] Every tile holds a name, a value and a switch; the values match `sd-probe`.
- [x] The graph in each tile grows every second while the notch is open.
- [x] CPU fan and Power start with a ≈ sign (estimate).
- [x] The hovered tile changes colour.

**Switches**
- [x] Click the "Temp" tile in the CPU row: the switch turns off, the value becomes "Off", the graph goes away. The CPU row in the compact view no longer shows the temperature.
- [x] About a second later `config.toml` has `cpu_temp = false`.
- [x] Click again: it turns on, the value is back.
- [x] Turn off every indicator: the compact view reads "All indicators are off. Click to turn them on."
- [x] Quit the app right after pressing a switch, then start it again: the change was saved.

## ✅ Manual checklist, Phase 4b

Preparation, once:

```powershell
winget install Microsoft.DotNet.SDK.8
winget install PawnIO
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
cargo build --release --workspace
target\release\serenitydock.exe --install-helper
```

**Installation**
- [x] `dotnet test helper/SerenityDock.HwHelper.Tests` passes.
- [x] `--install-helper` shows one UAC prompt and then prints "Done".
- [x] Task Scheduler › Task Scheduler Library › SerenityDock shows the `HwHelper` task.

**Readings**
- [x] `target\release\sd-probe.exe --samples 8`: CPU temperature now comes from `LibreHardwareMonitor`, not `ACPI zone`. (The helper needs a few seconds to start, hence 8 samples.)
- [x] Run `target\release\serenitydock.exe` and open the notch. Within about 5 seconds the CPU row shows the real CPU temperature; CPU fan and power appear if the motherboard reports them.
- [x] Task Manager › Details: `SerenityDock.HwHelper.exe` runs while the notch is open.
- [x] Close the notch for a minute: the helper's CPU drops to 0%.
- [x] Quit Serenity Dock: `SerenityDock.HwHelper.exe` also leaves Task Manager within a few seconds.

**Safe failure**
- [x] `sensors.use_hardware_helper = false`, then restart the app: the helper is not started, the Phase 4a indicators still show.
- [x] `--uninstall-helper`, then run the app and open the notch: no error on screen; the log records "hardware helper not installed" once.
- [x] Force-stop `SerenityDock.HwHelper.exe` through Task Manager while the notch is open: the helper's values disappear within a few seconds, the app keeps running, and then the helper is started again automatically.

## ✅ Manual checklist, Phase 4a

**sd-probe**
- [x] `cargo run --release -p sd-probe` shows a table of every indicator. Send the output: the table shows which sources work on your PC.
- [x] CPU load, RAM, upload and download are filled (source sysinfo).
- [x] CPU clock is filled (source PDH).
- [x] With an NVIDIA GPU: GPU temperature, load and clock are filled (source NVML). Fan RPM is filled with driver 535 or newer while the fan is spinning.
- [ ] Without an NVIDIA GPU: GPU load is still filled (source PDH); GPU temperature, clock and fan are empty.
- [ ] Laptop without a charger: Power is filled (source battery). With a charger: empty.

**Notch**
- [x] Open the notch: after about a second, two indicator rows appear below the date and update every second.
- [x] `[sensors.indicators]` with `cpu_load = false`: the CPU value disappears from the notch.
- [x] All indicators `false`: the notch reads "All indicators are off".
- [x] `sensors.interval_ms = 3000`: values change every three seconds.
- [x] Notch closed: Task Manager shows CPU of `serenitydock.exe` back at 0%.

## ✅ Manual checklist, Phase 3

Run `cargo run --release`. Before starting, note the positions of your desktop icons and your Windows taskbar settings (Settings › Personalization › Taskbar).

**Bar contents**
- [x] On the first run, the apps pinned to the Windows taskbar appear on the bar.
- [x] Open windows appear with their icons; one app with several windows has only one button.
- [x] The active app has a slightly lighter background and a longer indicator line.
- [x] Opening and closing apps makes buttons appear and disappear in less than half a second.
- [x] UWP or Store apps (Calculator, Settings, Terminal) show with the right icon.

**Clicks**
- [x] Click a pinned app that is not open yet: the app opens.
- [x] Click an app that is open in the background: its window comes to the front.
- [x] Click the active app: its window is minimized. Click again: it comes back.
- [x] App with two windows: repeated clicks switch between them.
- [x] Click the Start button: the Start menu opens. (Since 6a the button is in the middle with the app icons.)
- [x] Right-click an icon: a menu appears. Try "Pin to bar", then "Unpin from bar"; the change is saved in `config.toml`.
- [x] Right-click an empty part of the bar: a menu appears; nothing quits straight away. (Since 6a a right-click on the notch opens no menu.)

**Screen area**
- [x] Maximize a window: its bottom edge stops above the bar, not covered.

**Windows taskbar** (since 6a.2 always hidden while the bar shows)
- [x] Choose Quit from the tray icon menu: the Windows taskbar returns to how it was.
- [x] Press Ctrl+Alt+Shift+R: the app quits and the taskbar comes back.
- [x] Force-stop through Task Manager. The taskbar stays hidden. Run `serenitydock --restore-taskbar`: the taskbar comes back. Repeat, then run plain `serenitydock`: the taskbar is also restored at start.
- [x] Restart Explorer (Task Manager › Windows Explorer › Restart): the bar stays in place and the taskbar mode is applied again.

**Full screen**
- [x] A full-screen YouTube video (F11 or the fullscreen button) or a game: bar and notch go away, then come back when leaving full screen.

**Efficiency**
- [x] While idle, CPU of `serenitydock.exe` stays at 0% in Task Manager.

## ✅ Manual checklist, Phase 2

Run `cargo run --release`, then check one by one. Please note anything that does not match, with a screenshot and the log contents (`serenitydock --paths` shows where they are).

**Basic look**
- [x] The bar appears at the bottom with rounded corners. (Since 6a the bar replaces the Windows taskbar.)
- [x] A pill-shaped notch appears at the top centre of the screen and shows the clock.
- [x] Clicks on the bar or the notch do not steal focus from the active window.

**Notch**
- [x] When the pointer goes over the notch, it widens with a slight bounce and shows a large clock and the date.
- [x] When the pointer leaves, the notch goes back to the pill.
- [ ] On a touch screen, a tap opens the notch. (The test PC has no touch screen.)
- [x] The clock changes exactly at the turn of the minute.

**Live settings** (edit `config.toml` and save; changes apply within about 1 second)
- [x] `backdrop = "mica"`, `"acrylic"`, `"glass"`, `"solid"`: each looks different.
- [x] `opacity = 0.2` then `1.0`: the colour layer thins and then thickens.
- [x] `backdrop = "glass"` with `blur = 0` then `blur = 100`: the blur strength changes (Windows 11 only).
- [x] `corner_radius = 0` then `24`: the bar's corners change.
- [x] `theme = "light"` then `"dark"`.
- [x] `[taskbar] edge = "top"`: the bar moves to the top and the notch drops below it.
- [x] Fill the file with broken text: the app keeps running with the last look, and the log records "config change ignored".

**System**
- [x] Settings › Personalization › Colors › Transparency effects turned off: the bar becomes solid. Turned on again: the blur is back.
- [x] Windows light/dark mode switched (with `theme = "system"`): the colours follow.
- [x] Display scale changed from 100% to 150%: bar and notch adjust their size and stay sharp.
- [x] Running `serenitydock.exe` a second time: the second instance exits right away.
- Replaced in Phase 3 and 6a: a right-click on the bar opens a menu; quitting is only from the tray icon menu.

**Efficiency**
- [x] While idle (no hover), Task Manager shows 0% CPU for `serenitydock.exe`.
- [x] Note the "Memory" figure in Task Manager while idle.

**Windows 10** (if available)
- [ ] Mica/Acrylic/Glass modes fall back to DWM acrylic. Corners stay rounded although the edge is not as smooth as on Windows 11; this is a limit of Windows 10.
