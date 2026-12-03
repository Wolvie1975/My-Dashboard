# Fedora setup: run the dashboard there, reachable over Tailscale

This moves the dashboard from the Windows PC to the Fedora host. When it's
done, the dashboard runs as a service on Fedora, starts by itself, and is
reachable from your phone, the PC and any machine on your tailnet at
`https://mynewsfeed-new.tailbf31bc.ts.net`, and from nowhere else.

Run the commands on the Fedora host unless a step says otherwise. Each step
says what a good answer looks like.

> `dashboard.env` and `google-token.json` hold your private calendar links,
> the Plex token and the Google sign-in. Move them only over Tailscale (step
> 5), keep them `chmod 600`, and never paste them into chat, a document or git.

## 1. Check Tailscale on the Fedora host

Tailscale is already running here, as `mynewsfeed-new`, on the same tailnet
as the PC (`windowsdev`) and the phone (`pixel-11`). Confirm it starts at
boot:

```bash
systemctl is-enabled tailscaled    # want: enabled (if not: sudo systemctl enable tailscaled)
tailscale status                   # want: mynewsfeed-new, windowsdev and pixel-11
```

The dashboard's address is `https://mynewsfeed-new.tailbf31bc.ts.net`. If you
rename the machine on the Machines page at login.tailscale.com, the address
changes with it: update this guide and rebuild the desktop app.

## 2. Turn on HTTPS for your tailnet (one time)

Already done: both were on when checked from the PC on 2026-12-03. For
reference, they're in the Tailscale admin console (login.tailscale.com) → **DNS**:

- **MagicDNS**: on
- **HTTPS Certificates**: Enable

This gives the dashboard a real `https://….ts.net` address with a valid
certificate. Your phone needs HTTPS for "Add to Home Screen" to work properly
and for the screensaver to keep the screen awake.

## 3. Tools to build the dashboard

```bash
sudo dnf install git gcc
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # choose the default install
source "$HOME/.cargo/env"
cargo --version       # want: cargo 1.8x or newer
```

## 4. Get the code and build it

The repo is on GitHub. If it's private, sign in first: `sudo dnf install gh`
then `gh auth login`, or use an SSH key you've added to GitHub.

```bash
cd ~
git clone <your GitHub repo URL> My-Dashboard
cd My-Dashboard
git checkout feature/personal-dashboard     # or development, once merged
cargo build --release -p dash-server        # a few minutes the first time
./target/release/dashboard --version        # want: dashboard 1.0.0
```

## 5. Bring your settings over from the PC

Make the folder the service runs from:

```bash
mkdir -p ~/dashboard
install -m 755 ~/My-Dashboard/target/release/dashboard ~/dashboard/
```

Copy the private files from the PC over Tailscale. **On the PC**, in
PowerShell (install Tailscale for Windows first if it isn't there):

```powershell
cd D:\Projects\My-Dashboard
tailscale file cp dashboard.env mynewsfeed-new:
tailscale file cp google-token.json mynewsfeed-new:          # only if you've set up Google reminders
tailscale file cp charge-session.json mynewsfeed-new:        # only if a charge is running right now
```

**On Fedora**, collect them:

```bash
cd ~/dashboard
sudo tailscale file get ~/dashboard/
sudo chown "$USER": ~/dashboard/*
chmod 600 ~/dashboard/dashboard.env ~/dashboard/google-token.json 2>/dev/null
ls -l ~/dashboard     # want: dashboard, dashboard.env (-rw-------), and any other files you sent
```

(If you'd rather use SSH: `scp dashboard.env you@mynewsfeed-new:dashboard/` from
the PC works too, when the Fedora host runs `sshd`.)

## 6. Adjust the settings for Fedora

Edit `~/dashboard/dashboard.env` (for example `nano ~/dashboard/dashboard.env`):

| Setting | Set it to |
| --- | --- |
| `DASH_BIND` | `127.0.0.1:8080` (leave it on localhost; Tailscale is the way in) |
| `DASH_TZ` | your zone, e.g. `America/Chicago` |
| `PLEX_URL` | `http://127.0.0.1:32400` (Plex is on this machine now) |
| `DASH_ALLOWED_USERS` | leave blank for now; step 9 fills it in |
| `DASH_WEB_DIR` | remove it if it's there (that's for UI work on the PC) |

Everything else (calendar links, Plex token, weather ZIP, Google settings)
stays as it was on the PC.

## 7. Run it as a service

```bash
mkdir -p ~/.config/systemd/user
cp ~/My-Dashboard/deploy/dashboard.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now dashboard
loginctl enable-linger "$USER"        # keep it running when you're logged out, and start it at boot
```

Check it:

```bash
systemctl --user status dashboard --no-pager      # want: active (running)
curl http://127.0.0.1:8080/healthz                # want: ok
journalctl --user -u dashboard -n 20 --no-pager
```

The log should start with `dashboard v1.0.0`, then a line like
`calendars: work=live, google=live · plex=live · weather=live`. Anything
that says `sample` isn't set in `dashboard.env`; a line starting with a
source name (`calendar`, `plex`, `weather`) means it failed, and says why.

## 8. Put it on your tailnet

```bash
sudo tailscale serve --bg 8080
tailscale serve status     # want: https://mynewsfeed-new.tailbf31bc.ts.net proxying to http://127.0.0.1:8080
```

`--bg` keeps it set across reboots. The first visit can take a few seconds
while Tailscale fetches the certificate.

Leave **Funnel** off: Funnel would put the dashboard on the public internet.
`tailscale serve` only reaches devices on your tailnet.

## 9. Let only you in

Anyone you've shared your tailnet with could otherwise open the dashboard.
Find your Tailscale login:

```bash
tailscale whois $(tailscale ip -4)     # the "LoginName" line, e.g. you@gmail.com
```

Put it in `~/dashboard/dashboard.env`:

```
DASH_ALLOWED_USERS=you@gmail.com
```

then `systemctl --user restart dashboard`. Requests from other tailnet users
get "This dashboard is private." and a `refused tailnet user` line in the log.

## 10. Open it on your devices

**Phone (Pixel):**

1. Install the **Tailscale** app from the Play Store and sign in with the same account.
2. In Chrome, open `https://mynewsfeed-new.tailbf31bc.ts.net`.
3. Chrome menu (⋮) → **Add to Home screen** → **Install**.
4. Check the mail links open the Gmail, Outlook and Proton apps, and that the
   charging card and the screensaver work.

**Windows PC:**

- Install Tailscale for Windows and sign in. Open the same address in a browser.
- For the desktop app, rebuild it with the Fedora address built in, as
  described in `docs/desktop-builds.md`:
  `$env:DASHBOARD_HOST="https://mynewsfeed-new.tailbf31bc.ts.net"; cargo tauri build`
  then install the new `.msi`.
- Stop the development server on the PC (Ctrl+C) so there's only one
  dashboard. The Fedora one is now the real one: start charges there.

**Fedora and Ubuntu desktops:** build and install the app as in
`docs/desktop-builds.md`.

## 11. Clean up the development setup

- Remove the firewall rule that let the PC reach Plex (step 9 of
  `docs/fedora-plex-checklist.md`).
- On the PC, `dashboard.env`, `google-token.json` and `charge-session.json`
  can stay for development, but if both servers have Google set up, only
  start charges on Fedora, or you'll get two reminders.

## Updating later

```bash
cd ~/My-Dashboard
git pull
cargo build --release -p dash-server
install -m 755 target/release/dashboard ~/dashboard/
systemctl --user restart dashboard
~/dashboard/dashboard --version
```

The page in every browser and app picks up the new version by itself (refresh
if it's been open a long time). The sidebar shows the server's version.

## If something fails

| Symptom | Likely cause and fix |
| --- | --- |
| `curl …/healthz` fails | The service isn't running: `journalctl --user -u dashboard -n 50` says why (often a typo in `dashboard.env`) |
| The service stops when you log out | `loginctl enable-linger "$USER"` (step 7) wasn't run |
| `tailscale serve` says HTTPS isn't enabled | Step 2, then run `serve` again |
| Works on Fedora, but not from the phone | Phone not connected in the Tailscale app, or signed in to a different account. If both are fine: `sudo firewall-cmd --zone=trusted --add-interface=tailscale0 --permanent && sudo firewall-cmd --reload` |
| "This dashboard is private." on your own phone | `DASH_ALLOWED_USERS` doesn't match the login from `tailscale whois` exactly |
| Plex shows "sample" or an error | `PLEX_URL` still points at the PC-era address, or `PLEX_TOKEN` is blank |
| Charging card says the reminder failed | `google-token.json` wasn't copied, or the `GOOGLE_*` settings differ from the PC's |
| Times are an hour or more off | `DASH_TZ` isn't set to your zone |
