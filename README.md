# Personal Dashboard (v1.0.0)

A Rust dashboard that runs on your Fedora host and shows up in three places:
a desktop app (Windows, Ubuntu, Fedora), a browser, and your phone. All three
show the same web UI: the Command Center layout on wide screens, and the
stacked-cards layout on phones. Tailscale makes it reachable from anywhere
without opening your network.

## What works in this POC

| Widget | Status |
| --- | --- |
| Clock (12-hour) | Works |
| Weather | **Live** for a ZIP code (`WEATHER_ZIP`): now, the next 8 hours and 5 days from Open-Meteo, with icons, plus severe weather alerts from the National Weather Service. No account or key. |
| Calendar (work + Google) | **Live** from private ICS links. Handles recurring events, skipped instances, moved instances, and Outlook's Windows time zone names. |
| Plex server status + libraries | **Live** from Plex's local API |
| Plex now playing + recently played | **Live** from Plex's local API: what's playing every 10 seconds, the watch history every minute |
| Mail | Shortcuts to Work (Office 365), Gmail and Proton. No unread counts, so no sign-ins. |
| Leaf charging | Enter the battery level and plug-in time (the temperature band is picked from the coldest forecast hour while it charges); it works out when to stop at 85% (rates from the charging guide, high end in the cold), estimates the charge while it runs, and clears itself 30 minutes after the stop time. With Google set up, it adds a "Turn off car charger" event to Google Calendar at the stop time. NissanConnect no longer reports this car's battery. |
| Screensaver | A large clock, the weather (now and the next 5 hours, plus any alert) and, while a charge is set, its progress. Comes on after 5 minutes without input, or from the Screensaver button; any tap, click or key brings the dashboard back. Turned on by hand it keeps the screen awake and goes full screen where allowed. The content drifts a little each minute so nothing burns in. |
| Desktop webmail panel | Clicking a mail account opens its webmail in a docked window |
| Phone | Responsive layout, installable to the home screen. Mail taps open the Outlook and Gmail apps. |

Any section without settings shows sample data, marked with a "sample" badge.
If a live source fails, its last good data stays on screen with a warning.

## Layout

```
crates/dash-core     data model, ICS and Plex readers, charge math, sample data (with tests)
crates/dash-server   the host: JSON API, WebSocket live updates, serves the web UI
web/                 the UI: plain HTML/CSS/JS, no build step
desktop/             Tauri v2 desktop window (built separately)
deploy/              systemd user service for the Fedora host
docs/BUILD.md        full build, layout and deploy spec
```

## Run it on Windows (development)

Needs Rust (rustup, MSVC toolchain) and Visual Studio Build Tools with the
"Desktop development with C++" workload.

```powershell
cargo run -p dash-server          # http://127.0.0.1:8080, all sample data
cargo test -p dash-core           # parser tests
```

To see real data, create `dashboard.env` with the settings listed in
`docs/BUILD.md` (section 5). To edit the UI without rebuilding, set `DASH_WEB_DIR=web`
and refresh the browser.

For charging reminders, set up a Google client as described in
`docs/BUILD.md` (section 5), then sign in once:

```powershell
cargo run -p dash-server -- google-login    # saves google-token.json
```

The desktop window (needs WebView2, which comes with Windows 10 and 11):

```powershell
cargo install tauri-cli --version "^2"
cd desktop
cargo run                          # opens the dashboard from 127.0.0.1:8080
$env:DASHBOARD_URL="https://616home.tailbf31bc.ts.net/dashboard/"; cargo run   # use the Fedora host
cargo tauri build                  # .msi installer
```

Or save `{"host": "https://616home.tailbf31bc.ts.net/dashboard/"}` as `settings.json`
in `%APPDATA%\dev.personal.dashboard\`, or build the address in with
`DASHBOARD_HOST`. Installers for Windows, Fedora and Ubuntu:
`docs/desktop-builds.md`.

Server and app are both version 1.0.0, shown on the page and in the app's
title bar; `dashboard --version` prints the server's.

## Deploy on the Fedora host

Follow `docs/fedora-setup.md`: Tailscale, building, moving your settings
over from the PC, the systemd service, `tailscale serve`, and your phone.
The short version:

```bash
cargo build --release -p dash-server
# then follow the steps at the top of deploy/dashboard.service
```

On your phone, install Tailscale, open `https://616home.tailbf31bc.ts.net/dashboard/`,
and use "Add to Home Screen".

## Security notes

- The server listens on 127.0.0.1 only. `tailscale serve` is the only way in from other devices. Funnel stays off.
- Set `DASH_ALLOWED_USERS` to your Tailscale login to refuse anyone else on your tailnet.
  Requests from tagged Tailscale devices carry no login and are let through, as are local requests.
- `dashboard.env` holds tokens: keep it out of git (it's in `.gitignore`) and `chmod 600` it on Fedora.
  The same goes for `google-token.json`, which can create and change events in your Google Calendar.
- The charging endpoints only accept JSON, so a web form on another site can't post to them.
- The webmail windows in the desktop app get no app permissions.

## API

- `GET /api/snapshot`: everything on the dashboard as JSON
- `GET /api/ws`: the same snapshot, pushed on every change
- `POST /api/charge`: start a charge, `{"start_pct": 57, "band": "normal|cold|deep", "plugged_in_at": "21:00"}`
- `POST /api/charge/plugged-in`: plugged in at a different time, `{"plugged_in_at": "21:11"}`; the stop time moves
- `DELETE /api/charge`: cancel the charge and delete its reminder
- `GET /healthz`
