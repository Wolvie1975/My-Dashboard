# Fedora setup: run the dashboard there, reachable over Tailscale

This moves the dashboard from the Windows PC to the Fedora host. When it's
done, the dashboard runs as a service on Fedora, starts by itself, and is
reachable from your phone, the PC and any machine on your tailnet at
`https://616home.tailbf31bc.ts.net/dashboard/`, and from nowhere else.

`616home` is the one address for everything this machine serves. Each project
gets its own path on it: the dashboard at `/dashboard/`, and later the news
feed at `/newsfeed/`.

Run the commands on the Fedora host unless a step says otherwise. Each step
says what a good answer looks like.

> `dashboard.env` and `google-token.json` hold your private calendar links,
> the Plex token and the Google sign-in. Keep them in `~/dashboard`, `chmod
> 600`, and never paste them into chat, a document or git.

## 1. Check Tailscale and rename the machine

Tailscale is already running here, on the same tailnet as the PC
(`windowsdev`) and the phone (`pixel-11`). Confirm it starts at boot:

```bash
systemctl is-enabled tailscaled    # want: enabled (if not: sudo systemctl enable tailscaled)
tailscale status                   # want: this machine, windowsdev and pixel-11
```

The machine is still called `mynewsfeed-new`. Give it the neutral name that
all the projects share:

1. Write down what it serves now, so you can put the news feed back in step 8:
   `tailscale serve status`. Today that's `/` → `http://127.0.0.1:8085` (news
   feed) and `:8443` → `http://127.0.0.1:8086` (news feed admin).
2. At login.tailscale.com → **Machines**, open `mynewsfeed-new` → **⋯** →
   **Edit machine name**. Turn off "Auto-generate from OS hostname" and enter
   `616Home`. Tailscale shows it in lowercase: `616home`.
3. Check: `tailscale status` shows `616home`.

From now on the address is `https://616home.tailbf31bc.ts.net`. The old
`mynewsfeed-new` address stops working, so update the news feed bookmarks and
the phone shortcut. If you ever rename the machine again, the address changes
with it: update this guide and rebuild the desktop app.

## 2. Turn on HTTPS for your tailnet (one time)

Already done: both were on when checked from the PC on 2026-12-03. For
reference, they're in the Tailscale admin console (login.tailscale.com) → **DNS**:

- **MagicDNS**: on
- **HTTPS Certificates**: Enable

This gives the dashboard a real `https://….ts.net` address with a valid
certificate. Your phone needs HTTPS for "Add to Home Screen" to work properly
and for the screensaver to keep the screen awake.

## 3. Tools to build the dashboard

Done on 2026-12-03: `git` and `gcc` were already installed, and Rust was
installed with rustup (cargo 1.100.1). On a new machine:

```bash
sudo dnf install git gcc
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # choose the default install
source "$HOME/.cargo/env"
cargo --version       # want: cargo 1.8x or newer
```

## 4. Build it

The repo is already at `~/DotNet_Projects/My-Dashboard`. (On a new machine:
`git clone <your GitHub repo URL> ~/DotNet_Projects/My-Dashboard`.)

```bash
cd ~/DotNet_Projects/My-Dashboard
git checkout development
git pull
cargo build --release -p dash-server        # about 7 minutes the first time
./target/release/dashboard --version        # want: dashboard 1.0.0
```

## 5. Put the program and your settings in place

The service runs from `~/dashboard`, apart from the code:

```bash
mkdir -p ~/dashboard
install -m 755 ~/DotNet_Projects/My-Dashboard/target/release/dashboard ~/dashboard/
mv ~/DotNet_Projects/My-Dashboard/dashboard.env ~/dashboard/
chmod 600 ~/dashboard/dashboard.env
ls -l ~/dashboard     # want: dashboard, and dashboard.env as -rw-------
```

Moving `dashboard.env` (not copying it) keeps one copy of your private
settings on this machine. The service reads only `~/dashboard/dashboard.env`.

**Only if a charge is running on the PC right now**, bring its state over.
On the PC, in PowerShell:

```powershell
cd D:\Projects\My-Dashboard
tailscale file cp charge-session.json 616home:
```

Then on Fedora:

```bash
sudo tailscale file get ~/dashboard/
sudo chown "$USER": ~/dashboard/charge-session.json
```

## 6. Adjust the settings for Fedora

Edit `~/dashboard/dashboard.env` (for example `nano ~/dashboard/dashboard.env`):

| Setting | Set it to |
| --- | --- |
| `DASH_BIND` | `127.0.0.1:8090` (8080 is taken by Open WebUI; leave it on `127.0.0.1`, see below) |
| `DASH_TZ` | your zone, e.g. `America/Chicago` |
| `PLEX_URL` | `http://127.0.0.1:32400` (Plex is on this machine) |
| `DASH_ALLOWED_USERS` | leave blank for now; step 9 fills it in |
| `DASH_WEB_DIR` | remove it if it's there (that's for UI work on the PC) |

Keep `DASH_BIND` on `127.0.0.1`. The login check in step 9 only applies to
requests that come through Tailscale. With `0.0.0.0`, anyone on your home
network could reach the dashboard directly and skip that check.

### Charging reminders (optional)

With Google set up, starting a charge adds a "Turn off car charger" event to
your Google Calendar at the stop time, and the Calendar app on your phone
turns it into a notification. Without it, the charging card works the same,
just with no reminder.

It needs three lines in `~/dashboard/dashboard.env` and a one-time sign-in:

```
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GOOGLE_CALENDAR_ID=primary        # optional; primary is your main calendar
```

**If the PC's `dashboard.env` already has these**, copy those lines across by
hand. Otherwise create them once:

1. console.cloud.google.com: create a project, enable **Google Calendar API**.
2. **Google Auth Platform → Audience**: External, add yourself as a test user,
   then **Publish app** so the sign-in doesn't expire after 7 days. Google
   shows an "unverified app" warning once; that's expected for your own app.
3. **Clients → Create client → Desktop app**. Copy its ID and secret into the
   lines above.

Then sign in, at the Fedora desktop (the sign-in returns to this machine, so
the browser has to run here, not on the phone or PC):

```bash
cd ~/dashboard
./dashboard google-login      # open the link it prints, sign in, allow access
ls -l google-token.json       # want: -rw------- (it sets that itself)
```

The only permission it asks for is creating and changing calendar events.

Only one server should make reminders. If the PC's `dashboard.env` also has
the Google lines, start charges only on Fedora, or you'll get two reminders.

## 7. Run it as a service

```bash
mkdir -p ~/.config/systemd/user
cp ~/DotNet_Projects/My-Dashboard/deploy/dashboard.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now dashboard
loginctl enable-linger "$USER"        # keep it running when you're logged out, and start it at boot
```

Check it:

```bash
systemctl --user status dashboard --no-pager      # want: active (running)
curl http://127.0.0.1:8090/healthz                # want: ok
journalctl --user -u dashboard -n 20 --no-pager
```

The log should start with `dashboard v1.0.0`, then a line like
`calendars: work=live, google=live · plex=live · weather=live`. Anything
that says `sample` isn't set in `dashboard.env`; a line starting with a
source name (`calendar`, `plex`, `weather`) means it failed, and says why.

## 8. Put it on your tailnet

Clear the old settings (they belong to the old name, and there are leftovers
from an earlier tailnet name), then add each project back:

```bash
sudo tailscale serve reset
sudo tailscale serve --bg http://127.0.0.1:8085                              # news feed at / (for now)
sudo tailscale serve --bg --https=8443 http://127.0.0.1:8086                 # news feed admin
sudo tailscale serve --bg --set-path /dashboard http://127.0.0.1:8090        # the dashboard
tailscale serve status
```

`tailscale serve status` should show:

```
https://616home.tailbf31bc.ts.net (tailnet only)
|-- /          proxy http://127.0.0.1:8085
|-- /dashboard proxy http://127.0.0.1:8090

https://616home.tailbf31bc.ts.net:8443 (tailnet only)
|-- /          proxy http://127.0.0.1:8086
```

`--bg` keeps these settings across reboots. The first visit can take a few seconds
while Tailscale fetches the certificate.

Check it from the Fedora host:

```bash
curl https://616home.tailbf31bc.ts.net/dashboard/healthz    # want: ok
```

The news feed's public site and admin page link to each other through
`PUBLIC_BASE_URL` and `ADMIN_BASE_URL` in `~/DotNet_Projects/My-Newsfeed/.env`.
They're already set to `https://616home.tailbf31bc.ts.net` (and `:8443` for
admin). The containers only read them when they're created, so recreate them
now that the new name exists:

```bash
cd ~/DotNet_Projects/My-Newsfeed
docker compose up -d
```

Then in a browser, open both `https://616home.tailbf31bc.ts.net/dashboard/`
and `…/dashboard` (no final slash). Both should end up at `/dashboard/` with
the full, styled page and "Connected over Tailscale" in the sidebar. Also
check that the news feed still opens at `https://616home.tailbf31bc.ts.net/`.

Leave **Funnel** off: Funnel would put the dashboard on the public internet.
`tailscale serve` only reaches devices on your tailnet.

**Later, when the news feed can run under a path** (in ASP.NET Core, usually
`app.UsePathBase("/newsfeed")` and links that don't start with `/`), move it
off `/`:

```bash
sudo tailscale serve --bg --set-path /newsfeed http://127.0.0.1:8085
sudo tailscale serve --set-path / off
```

Then `/` is free for a small page linking to every project.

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
This covers the dashboard only; the news feed has its own settings.

## 10. Open it on your devices

**Phone (Pixel):**

1. Install the **Tailscale** app from the Play Store and sign in with the same account.
2. In Chrome, open `https://616home.tailbf31bc.ts.net/dashboard/`.
3. Chrome menu (⋮) → **Add to Home screen** → **Install**.
4. Check the mail links open the Gmail, Outlook and Proton apps, and that the
   charging card and the screensaver work.

**Windows PC:**

- Install Tailscale for Windows and sign in. Open the same address in a browser.
- For the desktop app, rebuild it with the Fedora address built in, as
  described in `docs/desktop-builds.md`:
  `$env:DASHBOARD_HOST="https://616home.tailbf31bc.ts.net/dashboard/"; cargo tauri build`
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
cd ~/DotNet_Projects/My-Dashboard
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
| The log says the address is already in use | Something else has port 8090: `ss -ltnp \| grep 8090`, then pick another port in `DASH_BIND` and in the `/dashboard` serve line |
| The service stops when you log out | `loginctl enable-linger "$USER"` (step 7) wasn't run |
| `tailscale serve` says HTTPS isn't enabled | Step 2, then run `serve` again |
| The dashboard page is unstyled or blank, or shows the news feed | The address is missing `/dashboard/`, or a page is cached from before the move: open `…/dashboard/` and refresh |
| The news feed stopped working | Its serve lines from step 8 are missing: compare `tailscale serve status` with step 8 |
| Works on Fedora, but not from the phone | Phone not connected in the Tailscale app, or signed in to a different account. If both are fine: `sudo firewall-cmd --zone=trusted --add-interface=tailscale0 --permanent && sudo firewall-cmd --reload` |
| "This dashboard is private." on your own phone | `DASH_ALLOWED_USERS` doesn't match the login from `tailscale whois` exactly |
| Plex shows "sample" or an error | `PLEX_URL` still points at the PC-era address, or `PLEX_TOKEN` is blank |
| Charging card says the reminder failed | `google-token.json` is missing from `~/dashboard` (run `./dashboard google-login` there), or the `GOOGLE_*` lines have a typo |
| Times are an hour or more off | `DASH_TZ` isn't set to your zone |
