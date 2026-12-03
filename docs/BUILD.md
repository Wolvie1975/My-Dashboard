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
│   ├── dash-core/          data model, ICS + Plex/Tautulli readers, sample data, unit tests
│   └── dash-server/        axum host, binary `dashboard`: JSON API, WebSocket, serves web/
├── web/                    the dashboard UI: plain HTML/CSS/JS, no build step,
│                           compiled into the `dashboard` binary with include_str!
├── desktop/                Tauri v2 window, its own Cargo project and Cargo.lock
│   ├── src/main.rs         loads the host URL, docks webmail panels
│   ├── capabilities/       deliberately empty permissions
│   ├── dist/               placeholder page (the real UI comes from the host)
│   ├── icons/
│   └── tauri.conf.json     bundle targets: msi, nsis, deb, rpm
├── dotnet/                 .NET 10 Blazor Web App (Interactive Auto), separate solution
│   ├── MyDashboard.slnx
│   ├── src/
│   │   ├── MyDashboard.Core/        models + services, registered by AddDashboardCore()
│   │   ├── MyDashboard.Web/         Blazor host (server + Interactive Server components)
│   │   └── MyDashboard.Web.Client/  WebAssembly components
│   └── tests/MyDashboard.Tests/     xUnit tests for Core
├── deploy/
│   └── dashboard.service   systemd user unit for the Rust host
├── docs/
│   └── BUILD.md            this file
├── dashboard.env.example   settings template (copy to dashboard.env, never commit it)
└── README.md
```

Build outputs, all git-ignored: `target/` (workspace), `desktop/target/`,
`desktop/gen/`, and `dotnet/**/bin`, `dotnet/**/obj`.

### Where new code goes

| You're adding | Put it in |
| --- | --- |
| A data source or model (Rust) | `crates/dash-core/src/sources/` + `model.rs`, with tests in the same file |
| An API route or poller | `crates/dash-server/src/web.rs` / `pollers.rs` |
| A setting | `crates/dash-server/src/config.rs` and a commented line in `dashboard.env.example` |
| UI for the Rust host | `web/` (if you add a file, also add it to the `include_str!` list in `web.rs`) |
| Desktop-only behaviour | `desktop/src/main.rs` |
| A .NET service | `dotnet/src/MyDashboard.Core/<Feature>/`, registered in `DependencyInjection.cs` |
| A Blazor page | `MyDashboard.Web` (server) or `MyDashboard.Web.Client` (must run in the browser) |

## 2. Toolchains

| Part | Windows (dev) | Fedora (host) |
| --- | --- | --- |
| Rust workspace | rustup, stable MSVC toolchain; VS Build Tools with "Desktop development with C++" | rustup stable; `sudo dnf install gcc` |
| Tauri desktop | the above + WebView2 (built into Windows 10/11); `cargo install tauri-cli --version "^2"` | `sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel` and `sudo dnf group install c-development`; same `cargo install tauri-cli` |
| .NET / Blazor | .NET 10 SDK (`winget install Microsoft.DotNet.SDK.10`) | `sudo dnf install dotnet-sdk-10.0` to build, or `aspnetcore-runtime-10.0` to only run a published build |

The Rust server uses rustls, so it needs no OpenSSL. Only the Tauri build on
Linux does.

## 3. Build and test

All commands run from the repo root unless noted.

### Rust host (`dash-core` + `dash-server`)

```sh
cargo build -p dash-server                 # debug
cargo build --release -p dash-server       # -> target/release/dashboard(.exe)
cargo test --workspace                     # dash-core parser tests
cargo fmt --all --check                    # not clean yet: run `cargo fmt --all` once
cargo clippy --workspace -- -D warnings    # not clean yet: a few lints to fix first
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
cargo tauri dev                            # window pointed at http://127.0.0.1:8080
cargo tauri build                          # Windows: .msi + NSIS .exe
cargo tauri build --bundles rpm            # Fedora: .rpm (or deb on Ubuntu)
```

Installers land in `desktop/target/release/bundle/`. The window loads its
host from, in order: `DASHBOARD_URL`, then `settings.json` in the app config
folder (`%APPDATA%\dev.personal.dashboard\` on Windows,
`~/.config/dev.personal.dashboard/` on Linux) as
`{"host": "https://<fedora-name>.<tailnet>.ts.net"}`, then
`http://127.0.0.1:8080`.

### Blazor app (`dotnet/`)

```sh
cd dotnet
dotnet build
dotnet test
dotnet watch --project src/MyDashboard.Web          # http://localhost:5216, hot reload
dotnet publish src/MyDashboard.Web -c Release -o ../publish/web
```

`publish/` is a build output and is git-ignored.

## 4. Deploy to the Fedora host

Both apps listen on 127.0.0.1 only. Tailscale is the only way in from other
devices, and Funnel stays off.

| App | Local port | Tailnet URL |
| --- | --- | --- |
| Rust dashboard | 127.0.0.1:8080 | `https://<fedora-name>.<tailnet>.ts.net` |
| Blazor app | 127.0.0.1:5216 | `https://<fedora-name>.<tailnet>.ts.net:8443` |

### Rust dashboard (systemd user service)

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

For instant Plex updates, add a Webhook agent in Tautulli: URL
`http://127.0.0.1:8080/api/hooks/tautulli`, method POST, triggers Playback
Start, Stop, Pause and Resume.

Set `DASH_ALLOWED_USERS` in `dashboard.env` to your Tailscale login so nobody
else on the tailnet gets in.

### Blazor app (systemd user service)

The repo doesn't have a unit for this yet. Add it as `deploy/mydashboard-web.service`:

```ini
[Unit]
Description=MyDashboard Blazor app
After=network-online.target

[Service]
WorkingDirectory=%h/mydashboard-web
ExecStart=/usr/bin/dotnet %h/mydashboard-web/MyDashboard.Web.dll
Environment=ASPNETCORE_ENVIRONMENT=Production
Environment=ASPNETCORE_URLS=http://127.0.0.1:5216
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
```

```bash
cd dotnet && dotnet publish src/MyDashboard.Web -c Release -o ~/mydashboard-web
cp ../deploy/mydashboard-web.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now mydashboard-web
sudo tailscale serve --bg --https=8443 5216
```

Tailscale serve handles HTTPS. `UseHttpsRedirection` only logs a warning
because the app has no HTTPS port of its own, which is expected. If the Blazor
app needs secrets later, put them in a 0600 env file and point the unit at it
with `EnvironmentFile=`, the same as the Rust service.

### Desktop app on each machine

- **Windows:** run the `.msi` from `cargo tauri build`, then set the host in
  `settings.json` as above.
- **Fedora/Ubuntu:** `sudo dnf install ./desktop/target/release/bundle/rpm/*.rpm`
  (or the `.deb` on Ubuntu). On the Fedora host itself, the default
  `http://127.0.0.1:8080` already works.

### Phone

Install Tailscale, open the tailnet URL, and use "Add to Home Screen".

## 5. Open question

The branch now holds two web front ends: the Rust host's `web/` UI (live
calendar and Plex today) and the Blazor scaffold in `dotnet/` (template pages
so far). This spec builds and deploys both side by side. Once you decide which
one carries the dashboard forward, the other's section can be dropped.
