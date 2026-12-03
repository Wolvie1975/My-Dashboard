# Build spec

How to build, test, run and deploy everything on the `feature/personal-dashboard`
branch. Development happens on the Windows desktop; the Fedora box is the
always-on host, reached from other devices only through Tailscale.

No secrets go in this repo. Tokens and API keys live in `dashboard.env` on each
machine (git-ignored, `chmod 600` on Fedora). See `dashboard.env.example` for
the keys.

## 1. Folder layout

```
my-dashboard/
├── Cargo.toml              Rust workspace: dash-core + dash-server (desktop/ is excluded)
├── Cargo.lock
├── crates/
│   ├── dash-core/          data model, ICS + Plex readers, charge math, sample data, unit tests
│   └── dash-server/        axum host, binary `dashboard`: JSON API, WebSocket, serves web/,
│                           Google Calendar reminders (`dashboard google-login`)
├── web/                    the dashboard UI: plain HTML/CSS/JS, no build step,
│                           compiled into the `dashboard` binary with include_str!
├── desktop/                Tauri v2 window, its own Cargo project and Cargo.lock
│   ├── src/main.rs         loads the host URL, docks webmail panels
│   ├── capabilities/       deliberately empty permissions
│   ├── dist/               placeholder page (the real UI comes from the host)
│   ├── icons/
│   └── tauri.conf.json     bundle targets: msi, nsis, deb, rpm
├── deploy/
│   └── dashboard.service   systemd user unit for the Rust host
├── docs/
│   └── BUILD.md            this file
├── dashboard.env.example   settings template (copy to dashboard.env, never commit it)
└── README.md
```

Build outputs, all git-ignored: `target/` (workspace), `desktop/target/` and
`desktop/gen/`. Also git-ignored, written next to `dashboard.env` at run time:
`google-token.json` (Google sign-in) and `charge-session.json` (the charge in
progress).

### Where new code goes

| You're adding | Put it in |
| --- | --- |
| A data source or model (Rust) | `crates/dash-core/src/sources/` + `model.rs`, with tests in the same file |
| An API route or poller | `crates/dash-server/src/web.rs` / `pollers.rs` |
| A setting | `crates/dash-server/src/config.rs` and a commented line in `dashboard.env.example` |
| UI for the Rust host | `web/` (if you add a file, also add it to the `include_str!` list in `web.rs`) |
| Desktop-only behaviour | `desktop/src/main.rs` |

## 2. Toolchains

| Part | Windows (dev) | Fedora (host) | Ubuntu (app only) |
| --- | --- | --- | --- |
| Rust workspace | rustup, stable MSVC toolchain; VS Build Tools with "Desktop development with C++" | rustup stable; `sudo dnf install gcc` | not needed |
| Tauri desktop | the above + WebView2 (built into Windows 10/11); `cargo install tauri-cli --version "^2"` | `sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel libxdo-devel` and `sudo dnf group install c-development`; same `cargo install tauri-cli` | `sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`; rustup; same `cargo install tauri-cli` |

The Rust server uses rustls, so it needs no OpenSSL. Only the Tauri build on
Linux does.

## 3. Build and test

All commands run from the repo root unless noted.

### Rust host (`dash-core` + `dash-server`)

```sh
cargo build -p dash-server                 # debug
cargo build --release -p dash-server       # -> target/release/dashboard(.exe)
cargo test --workspace                     # dash-core parser tests
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Run it locally:

```sh
cargo run -p dash-server                   # http://127.0.0.1:8080
```

With no `dashboard.env` every widget shows sample data. Copy
`dashboard.env.example` to `dashboard.env` and fill in what you have; real
environment variables win over the file.

### Web UI (`web/`)

No build step and no npm. It's embedded in the binary at compile time, so a
UI change needs a rebuild of `dash-server`, except while developing:

```powershell
$env:DASH_WEB_DIR="web"; cargo run -p dash-server    # serves web/ from disk; just refresh the browser
```

### Desktop window (`desktop/`)

Built separately from the workspace:

```sh
cd desktop
cargo run                                  # window pointed at http://127.0.0.1:8080
cargo tauri build                          # Windows: .msi + NSIS .exe
cargo tauri build --bundles rpm            # Fedora: .rpm
cargo tauri build --bundles deb            # Ubuntu: .deb
```

Each installer is built on its own system; see `docs/desktop-builds.md` for
the full steps, and for building the Fedora address in with `DASHBOARD_HOST`.

Installers land in `desktop/target/release/bundle/`. The window loads its
host from, in order: `DASHBOARD_URL`, then `settings.json` in the app config
folder (`%APPDATA%\dev.personal.dashboard\` on Windows,
`~/.config/dev.personal.dashboard/` on Linux) as
`{"host": "https://<fedora-name>.<tailnet>.ts.net"}`, then the
`DASHBOARD_HOST` it was built with, then `http://127.0.0.1:8080`.

### Versions

Server and app are both 1.0.0. The server's version is in the root
`Cargo.toml` (`[workspace.package]`), the app's in `desktop/Cargo.toml`
(the installers take it from there). The page shows them, the app's title bar
shows its own, and `dashboard --version` prints the server's.

## 4. Deploy to the Fedora host

The dashboard listens on 127.0.0.1:8080 only. Tailscale is the only way in
from other devices (`https://<fedora-name>.<tailnet>.ts.net`), and Funnel
stays off.

Step-by-step guide, including installing Tailscale and moving your settings
from the PC: `docs/fedora-setup.md`. The short version:

### Dashboard (systemd user service)

```bash
git pull && cargo build --release -p dash-server
mkdir -p ~/.config/systemd/user ~/dashboard
install -m 755 target/release/dashboard ~/dashboard/
install -m 600 dashboard.env ~/dashboard/           # first time only; edit it in place after
cp deploy/dashboard.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now dashboard
loginctl enable-linger "$USER"                      # keep running when logged out
sudo tailscale serve --bg 8080
```

Updating later: rebuild, `install -m 755 target/release/dashboard ~/dashboard/`,
then `systemctl --user restart dashboard`.

Check it: `curl http://127.0.0.1:8080/healthz` prints `ok`;
`journalctl --user -u dashboard -f` shows which sources are live or sample.

Set `DASH_ALLOWED_USERS` in `dashboard.env` to your Tailscale login so nobody
else on the tailnet gets in.

Charging reminders: the Fedora box has no browser for the Google sign-in, so
sign in on Windows (`cargo run -p dash-server -- google-login`) and copy the
token across: `install -m 600 google-token.json ~/dashboard/`, then restart
the service. The `GOOGLE_*` settings in `dashboard.env` must match.

### Desktop app on each machine

Build with `DASHBOARD_HOST` set to the tailnet address and the installers
need no settings file. Steps for each system are in `docs/desktop-builds.md`:

- **Windows:** the `.msi` or `-setup.exe`, built on the PC.
- **Fedora:** `sudo dnf install ./desktop/target/release/bundle/rpm/*.rpm`, built on the Fedora host.
- **Ubuntu:** `sudo apt install ./desktop/target/release/bundle/deb/*.deb`, built on Ubuntu (or Ubuntu in WSL).

### Phone

Install Tailscale, open the tailnet URL, and use "Add to Home Screen".
