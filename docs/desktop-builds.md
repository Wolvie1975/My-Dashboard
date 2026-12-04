# Building the desktop app for Windows, Fedora and Ubuntu

The desktop app can live on any machine. It's a window onto the dashboard
that runs on the Fedora host, so every install shows the same page and data,
over Tailscale.

Each system builds its own installer: Tauri can't build Linux installers on
Windows, and an Ubuntu package built on Fedora may not run on Ubuntu (Fedora
has newer system libraries). So:

| Installer | Build it on | Output in `desktop/target/release/bundle/` |
| --- | --- | --- |
| Windows `.msi` and `.exe` | the Windows PC | `msi/` and `nsis/` |
| Fedora `.rpm` | the Fedora host | `rpm/` |
| Ubuntu `.deb` | an Ubuntu machine, or Ubuntu in WSL on the PC | `deb/` |

## The Fedora address, built in

Set `DASHBOARD_HOST` when building, and the installed app opens the
dashboard on the Fedora host with no settings file:

```
DASHBOARD_HOST=https://616home.tailbf31bc.ts.net/dashboard/
```

Without it the app opens `http://127.0.0.1:8080`, which only works on the PC
while developing (the Fedora host runs the dashboard on 8090). Either way, a
`settings.json` in the app's config folder still wins, then the
`DASHBOARD_URL` environment variable over that (see `docs/BUILD.md`).

## Versions

The version shows in the app's title bar ("Dashboard v1.0.0") and on the
page: "v1.0.0" in a browser, "Server v1.0.0 · App v1.0.0" in the app.
`dashboard --version` prints the server's.

To release a new version, change it in two places and rebuild:

- `Cargo.toml` at the repo root (`[workspace.package] version`): the server
- `desktop/Cargo.toml` (`version`): the app; the installers take it from here

## Windows (on the PC)

One-time: Rust, Visual Studio Build Tools ("Desktop development with C++"),
and the Tauri tool:

```powershell
cargo install tauri-cli --version "^2" --locked
```

Build:

```powershell
cd D:\Projects\My-Dashboard\desktop
$env:DASHBOARD_HOST="https://616home.tailbf31bc.ts.net/dashboard/"; cargo tauri build
```

Install with the `.msi` from `bundle\msi\` (or the `-setup.exe` from
`bundle\nsis\`). Copy either to another Windows machine to install it there.

## Fedora (on the Fedora host)

One-time:

```bash
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel
sudo dnf group install c-development
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # if Rust isn't installed
cargo install tauri-cli --version "^2" --locked
```

Build and install:

```bash
cd ~/My-Dashboard/desktop        # wherever the repo is cloned
git pull
DASHBOARD_HOST=https://616home.tailbf31bc.ts.net/dashboard/ cargo tauri build --bundles rpm
sudo dnf install ./target/release/bundle/rpm/*.rpm
```

It shows up in the app menu as **Dashboard**. The same `.rpm` installs on
other Fedora machines of the same or a newer release.

## Ubuntu (on an Ubuntu machine)

Build on the oldest Ubuntu release you'll install on; the `.deb` runs on that
release and newer ones.

One-time:

```bash
sudo apt update
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # if Rust isn't installed
cargo install tauri-cli --version "^2" --locked
```

Build and install:

```bash
git clone <your GitHub repo URL> && cd My-Dashboard/desktop    # first time; later: git pull
DASHBOARD_HOST=https://616home.tailbf31bc.ts.net/dashboard/ cargo tauri build --bundles deb
sudo apt install ./target/release/bundle/deb/*.deb
```

No Ubuntu machine handy? Build in WSL on the PC: `wsl --install -d Ubuntu-24.04`
(one-time, then restart), open **Ubuntu** from the Start menu, and follow the
same steps. Clone the repo inside Ubuntu's own home folder rather than
building under `/mnt/d/...`, which is much slower. Copy the `.deb` to the
Ubuntu machine to install it.

## Every machine needs

- **Tailscale**, signed in to your tailnet, so it can reach the Fedora host.
- **Linux only:** WebKitGTK, which the `.rpm` and `.deb` pull in on install.
- **Windows only:** WebView2, which comes with Windows 10 and 11.

## Check an install

Open the app. The title bar says **Dashboard v1.0.0**, the sidebar says
**Server v… · App v…**, and the connection dot is green. If it stays on
"Connecting to the dashboard host…", the app can't reach the address: check
Tailscale is connected and open the same address in a browser on that machine.
