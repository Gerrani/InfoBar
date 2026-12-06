# InfoBar

A small, fast system monitor that sits on the Windows 11 taskbar. It shows hardware stats, Claude Code and Codex usage, and a power-mode switch. Hover over it for a detailed overview panel.

- **Light**: 0.5 MB exe, about 11 MB private memory, about 3 ms of CPU per second (0.02% of a 12-thread CPU).
- **No drivers, no admin, no WMI.** Hardware data is read locally. The only network use is one tiny live-usage check per minute for Claude and for Codex (can be turned off).
- **Fully configurable** from one JSON file. Changes apply as soon as you save.

## Install

### With the installer (any Windows 10/11 x64 PC)

1. Download `InfoBar-Setup-<version>.exe` from this repository's **Releases** page.
2. Run it. It installs for your user only (no admin) into `%LOCALAPPDATA%\Programs\InfoBar`.
   The installer is not code-signed, so Windows SmartScreen may say "Windows protected your PC": click **More info**, then **Run anyway**.
3. Choose the options:
   - **Start InfoBar with Windows** (on by default)
   - **Desktop shortcut**
   - **Real temperatures, CPU power and voltage** (Intel PCs only): asks for admin once, installs the signed PawnIO driver and the small sensor helper (see [Temperatures](#temperatures-cpu-cores-motherboard-cpu-power-and-voltage)).

Uninstall from **Settings > Apps > InfoBar**. Your settings stay in `%APPDATA%\InfoBar`.

### From source

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

This builds the app (needs Rust with the MSVC tools), copies it to `%LOCALAPPDATA%\Programs\InfoBar` and starts it. Right-click the bar and choose **Start with Windows** to run it at login.

### Build the installer

```powershell
powershell -ExecutionPolicy Bypass -File .\installer\build.ps1
```

Needs Rust and Inno Setup 6 (`winget install --id JRSoftware.InnoSetup -e`). Writes `dist\InfoBar-Setup-<version>.exe`.

## Use

| Action | Result |
|---|---|
| Hover the bar | Opens the overview panel |
| Click the bar | Pins or unpins the panel (a click outside closes it) |
| Click the **power** item | Switches to the next power mode |
| Click a power button in the panel | Sets that power mode |
| Right-click | Power mode, power plan, **Settings…**, settings file, reload, start with Windows, exit |
| Hover a bar in the usage charts | Shows that hour's or day's exact numbers |
| **Free up memory** (panel, Memory) | Trims idle memory from background apps and shows how much it freed |
| **Close** next to an app (panel, Memory) | Click once, then **Sure?** to close it, like clicking its X (it can still ask to save) |

### Memory tools

- The Memory section lists the 5 apps using the most memory (all their processes added up, the same number as Task Manager's Memory column). The list is read every 3 s, and only while the panel is open.
- **Free up memory** asks background apps to give back memory they are not using (`EmptyWorkingSet`). Nothing is closed or lost. It skips the app you are using and Windows itself. Apps reload what they need, so the effect is biggest when RAM is nearly full.
- **Close** is only offered for apps with a window. Windows parts and shared helpers (such as Edge WebView, used inside other apps) never get a Close button.
- For more speed, pick **Performance** in Power mode.

### Temperatures (CPU, cores, motherboard), CPU power and voltage

Windows does not report these (on many laptops its "thermal zone" is a fixed dummy value).
InfoBar reads them the way HWiNFO and TrafficMonitor do, through a signed driver:

```powershell
powershell -ExecutionPolicy Bypass -File .\install-sensors.ps1
```

One admin prompt. It:
1. installs the **PawnIO** driver (open source, signed; checked against its signature before it runs),
2. copies the small helper `infobar-sensors.exe` to `C:\Program Files\InfoBar` (only admins can change it there),
3. adds the Task Scheduler task **InfoBar Sensors**, which starts the helper with admin rights at sign-in.

The helper only reads (CPU MSRs through the official `IntelMSR` module, the chipset sensor through
`IntelPCHThermal`) once a second and shares the numbers in memory that InfoBar reads. InfoBar itself
stays a normal app. Bar items: `cpu_temp`, `board_temp`, `cpu_power`. Undo with `-Remove`.

After changing `src/bin/infobar-sensors.rs` or `src/sensorshm.rs`, run `install-sensors.ps1` again
(`install.ps1` does not touch the helper, because it runs with admin rights).

## Settings window

Right-click the bar and choose **Settings…** (or run `infobar.exe --settings`). Everything applies right away and is saved automatically.

| Tab | What you can change |
|---|---|
| What to show | Turn items on or off; put them on the left bar, the right bar (next to the tray), **Stacked** on a second line, or **Join** them to the item before ("CPU 56°C / Board 57°C"); pick Text / Graph / Bar / Ring; **drag a row by its handle** to change the order (the mouse wheel scrolls); items between two dividers show as one group card; click an icon to change its colour |
| Look & position | Main bar position, distance from the edge, gap from the tray, text and icon size, space between items, two-line text size, bold text, **icon style (3D / Flat / Classic)**, background, hide during fullscreen |
| More | Overview opens on hover or click, overview colours, update speed, live Claude / Codex usage, start with Windows, **check for updates**, open the settings file, reset to defaults |

### Updates

**Check for updates** (More tab, or right-click the bar) asks GitHub for the latest release. **Install update** downloads its Setup.exe, checks it against the SHA-256 checksum GitHub publishes (nothing is installed if it does not match), and runs it silently: InfoBar closes, updates and starts again, keeping your settings. On a PC with this project folder (where InfoBar was built from source), it instead compares the files in `src`, `Cargo.toml`, `Cargo.lock` and `install.ps1` with the installed app, and **Install update** runs `install.ps1` to rebuild it.

## Settings file

For anything the window doesn't cover, edit the file directly.

```
%APPDATA%\InfoBar\config.json
```

Right-click the bar and choose **Open settings file**. Save the file and the bar updates within a second. If the JSON has a mistake, the bar shows `settings error: line N` and keeps the last good settings. Delete the file to go back to the defaults.

### `bar`

| Key | Default | Meaning |
|---|---|---|
| `anchor` | `"left"` | `"left"` = start of the taskbar, `"right"` = just left of the tray |
| `offset` | `12` | Distance from the anchor edge |
| `item_spacing` | `12` | Space between items |
| `label_spacing` | `5` | Space between an icon and its value |
| `font`, `font_size`, `font_weight` | Segoe UI Variable Text, 12.5, 400 | Value text |
| `icon_font`, `icon_size` | Segoe Fluent Icons, 13 | Icons |
| `refresh_ms` | `1000` | How often sensors are read |
| `graph_width` | `34` | Length of `graph` / `bar` styles and the usage bars (Settings: "Bar and graph length", 12–80) |
| `hide_on_fullscreen` | `true` | Hide during fullscreen video and games |
| `background` | `"#00000001"` | `#RRGGBBAA`, for example `"#00000080"` for a dark pill |
| `corner_radius`, `padding_x` | `6`, `6` | Pill shape |
| `right_offset` | `8` | Gap between the right-side bar and the tray |
| `stack_scale` | `0.9` | Text size of items stacked on two lines (`below`) |
| `icon_style` | `"3d"` | `"3d"` = colour icons with depth and shine, `"flat"` = the same shapes in one colour, `"classic"` = Segoe Fluent glyphs. The CPU is a wide pink brain with signals running through it (more and faster when the CPU is busy), the disk is a wide open folder with a sheet of paper, the RAM stick is coral red, thermometers fill with heat (with a brain or board badge), the battery shows its charge |
| `animate_cpu` | `false` | Animate the CPU brain (4 frames a second when idle, 8 when busy; about 1% of one core). `false` = a still icon |

### `items`: what the bar shows, left to right

```json
{ "kind": "cpu", "style": "graph", "icon": "", "color": "#4CC2FF", "warn": 70, "crit": 90 }
```

| Key | Meaning |
|---|---|
| `kind` | See the list below |
| `style` | `text`, `graph` (mini history chart), `bar` (progress bar) or `ring` (circular gauge). Usage limits: `text`, `full` or `bar` |
| `icon` | Glyph from the icon font, or a real logo: `"logo:claude"`, `"logo:openai"`. Leave it out to use `label` instead |
| `label` | Text shown before the value, for example `"CPU"` |
| `color` | Colour for the icon, graph and ring |
| `warn`, `crit` | The value turns yellow or red at or above these numbers |
| `text` | For `text`: the text. For `clock`: a format such as `"%H:%M"` or `"%I:%M %p"` |
| `side` | `"right"` puts the item in a second bar next to the tray. Leave it out for the main bar |
| `below` | `true` puts the item on a second line, under the item before it |
| `join` | `true` draws the item right after the item before it, behind a slash and without its own icon |

**Live icons.** With the stock icons, the power gauge shows low / medium / high (green / blue / orange) for Efficiency / Balanced / Performance, and the battery icon shows the charge level and a bolt while charging.

**Kinds**

| Group | Kinds |
|---|---|
| Hardware | `cpu`, `cpu_freq`, `cpu_temp`, `gpu`, `gpu_temp`, `ram`, `ram_used`, `disk`, `net`, `net_down`, `net_up`, `battery`, `power_draw` (battery watts: `+15.0 W` charging, `8.2 W` draining) |
| Claude Code | `claude_limits` (style `text` = `5h 51% · 7d 42%`, `full` = `5h 51% used (3h 20m) · 7d 42% used (1d 23h)`, `bar` = two mini bars, `ring` = two small rings; `"hide_week": true` shows only the 5-hour limit, also a "7d" switch in Settings), `claude_5h`, `claude_7d`, `claude_5h_cost`, `claude_5h_tokens`, `claude_5h_reset`, `claude_5h_pct`, `claude_today_cost`, `claude_today_tokens`, `claude_week_cost` |
| Codex | `codex_limits` (same format), `codex_5h`, `codex_week`, `codex_5h_reset` |
| Other | `power`, `clock`, `text`, `sep` (thin divider) |

**Useful icons** (Segoe Fluent Icons)

| Code | Icon |
|---|---|
| `` | chip |
| `` | lightning bolt |
| `` | thermometer |
| `` | monitor |
| `` | memory |
| `` | drive |
| `` | up/down arrows |
| `` / `` | download / upload |
| `` | battery |
| `` | sparkle |
| `` | bot |
| `` | gauge |
| `` | clock |

### `popup`

The AI cards have a **Day / Week / Month** switch: tokens per hour (24 hours), per day (7 days) or per day (30 days). Hover a bar for its number. **All sensors** opens over the right-hand columns, so the pop-up keeps its size.

| Key | Default | Meaning |
|---|---|---|
| `trigger` | `"hover"` | `"hover"` or `"click"` |
| `hover_delay_ms` | `350` | Delay before the panel opens on hover |
| `width` | `360` | Width of one column |
| `sections` | `claude, codex, power, cpu, memory, gpu, disk, network, battery` | Which sections are shown. The layout is fixed: AI usage on the left, hardware tiles and Power mode (with the battery) in the middle, Memory and Sensors on the right. Cards keep their size as data changes. `"\|"` entries are ignored |
| `folded` | `[]` | Cards folded to one line: `claude`, `codex`, `power`, `memory`. Set with the chevron in each card's header |
| `history_seconds` | `60` | Length of the graph history |
| `theme` | `"auto"` | `"auto"`, `"dark"` or `"light"` |
| `opacity` | `1.0` | Panel background opacity |
| `fade_ms` | `120` | Fade-in time. `0` turns it off |

### `power`: automatic power mode

```json
"power": { "on_ac": "performance", "on_battery": "efficiency" }
```

| Key | Values | Meaning |
|---|---|---|
| `on_ac` | `efficiency`, `balanced`, `performance`, `""` | Mode applied when you plug in |
| `on_battery` | same | Mode applied when you unplug |

You normally don't edit this by hand. The panel's three buttons set the mode for the power source you're on now, and InfoBar saves it here automatically, including changes made in Windows Settings. When you plug in or unplug, InfoBar switches to the mode saved for the new source. It never changes the mode at start-up.

### `colors`

`value`, `label`, `warn`, `crit`. `"auto"` follows the Windows light or dark taskbar.

### `claude` / `codex`

| Key | Meaning |
|---|---|
| `enabled` | Turns the reader on or off |
| `dir` | Custom folder. Defaults are `%USERPROFILE%\.claude` and `%USERPROFILE%\.codex` (or `CODEX_HOME`) |
| `refresh_seconds` | How often the logs are checked (default 20) |
| `live` | `true` = ask the app's own server for live plan limits (see below) |
| `live_seconds` | Seconds between live checks (default 60, minimum 30) |
| `claude.budget_5h_usd` | Your own 5-hour budget. Turns on `claude_5h_pct` and fills the progress bar against it |
| `claude.prices` | USD per million tokens, matched against the model name. Used for the cost figures |

## Where the numbers come from

| Data | Source | Cost per read |
|---|---|---|
| CPU %, frequency, per-core, disk | Windows performance counters (PDH) | ~0.9 ms total |
| GPU % | GPU scheduler statistics (D3DKMT), the same source as Task Manager | 0.03 ms |
| Network | Per-adapter byte counters (GetIfEntry2) | microseconds |
| RAM, battery | GlobalMemoryStatusEx, GetSystemPowerStatus | microseconds |
| Claude Code | `~/.claude/projects/**/*.jsonl`, read incrementally on a background thread | only new lines |
| Codex | `~/.codex/sessions/**/*.jsonl` (`token_count` events include the real 5-hour and weekly limit %) | only new lines |
| Battery voltage and watts | Battery driver status (IOCTL_BATTERY_QUERY_STATUS), read only while the pop-up is open or a `power_draw` item is shown | ~1 ms |
| Power mode | powrprof overlay scheme (the same setting as the slider in Settings) | microseconds |

**Live limits (`claude_limits`, `codex_limits`).** Once a minute InfoBar asks for your real plan usage, using the same service each app uses itself:

| App | Service | Login used |
|---|---|---|
| Claude | `api.anthropic.com/api/oauth/usage` (what `/usage` shows) | `%USERPROFILE%\.claude\.credentials.json`, saved by Claude Code |
| Codex | `chatgpt.com/backend-api/wham/usage` | `%USERPROFILE%\.codex\auth.json`, saved by Codex |

The login is only read, never changed or stored, and is sent only to that app's own server. If a login has expired, open the app once and it renews it. The pop-up shows "Live · checked 20s ago" or why the check failed. When live data is missing, InfoBar falls back to Claude Code's saved copy in `.claude.json` (can be an hour old) and to the Codex logs. Set `"live": false` to turn the checks off. These services are internal to the apps and can change without notice.

**Claude cost is an estimate.** It is the API-equivalent price of your tokens, not your bill.

**Claude 5-hour window** follows the usual rule: a window starts at the hour of your first message after the previous window ended, and lasts 5 hours.

**CPU voltage** is not available: like CPU temperature, it needs a kernel driver. Battery voltage is shown instead.

**Temperatures:** Windows exposes no real CPU temperature without a kernel driver. `cpu_temp` and `gpu_temp` show `--` unless the GPU driver reports a temperature (many dedicated GPUs do; Intel integrated graphics does not).

## Debug

```powershell
.\target\release\infobar.exe --probe            # print every sensor and usage value
.\target\release\infobar.exe --probe --timing   # time each performance counter
```
