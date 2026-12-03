# Personal Dashboard (proof of concept)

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
| Plex now playing + recently played | **Live** from Tautulli, with instant updates through a Tautulli webhook |
| Mail | Shortcuts to Work (Office 365), Gmail and Proton. No unread counts, so no sign-ins. |
| Leaf charging | Enter the battery level and plug-in time (the temperature band is picked from the live weather); it works out when to stop at 85% (rates from the charging guide, high end in the cold), estimates the charge while it runs, and clears itself 30 minutes after the stop time. With Google set up, it adds a "Turn off car charger" event to Google Calendar at the stop time. NissanConnect no longer reports this car's battery. |
| Desktop webmail panel | Clicking a mail account opens its webmail in a docked window |
| Phone | Responsive layout, installable to the home screen. Mail taps open the Outlook and Gmail apps. |

Any section without settings shows sample data, marked with a "sample" badge.
If a live source fails, its last good data stays on screen with a warning.

## Layout

```
crates/dash-core     data model, ICS and Plex/Tautulli readers, charge math, sample data (with tests)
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

To see real data, copy `dashboard.env.example` to `dashboard.env` and fill in
what you have. To edit the UI without rebuilding, set `DASH_WEB_DIR=web`
and refresh the browser.

For charging reminders, set up a Google client as described in
`dashboard.env.example`, then sign in once:

```powershell
cargo run -p dash-server -- google-login    # saves google-token.json
```

The desktop window (needs WebView2, which comes with Windows 10 and 11):

```powershell
cargo install tauri-cli --version "^2"
cd desktop
cargo tauri dev                    # opens the dashboard from 127.0.0.1:8080
$env:DASHBOARD_URL="https://<fedora-name>.<tailnet>.ts.net"; cargo tauri dev   # use the Fedora host
cargo tauri build                  # .msi installer
```

Or save `{"host": "https://<fedora-name>.<tailnet>.ts.net"}` as `settings.json`
in `%APPDATA%\dev.personal.dashboard\`.

## Deploy on the Fedora host

```bash
cargo build --release -p dash-server
# then follow the steps at the top of deploy/dashboard.service
```

For instant Plex updates, add a Webhook notification agent in Tautulli:
URL `http://127.0.0.1:8080/api/hooks/tautulli`, method POST, triggers
Playback Start, Stop, Pause and Resume.

On your phone, install Tailscale, open `https://<fedora-name>.<tailnet>.ts.net`,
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
- `POST /api/hooks/tautulli`: Tautulli webhook, refreshes Plex at once
- `GET /healthz`
