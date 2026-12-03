# Fedora checklist: connect Plex to the dashboard

While the dashboard runs on the Windows PC, it has to reach Plex on the
Fedora box over the network. Run these on the Fedora box, in order. Each step
says what a good answer looks like.

> Keep the Plex token private. It goes in
> `D:\Projects\My-Dashboard\dashboard.env` on the PC and nowhere else: not in
> this file, not in chat, not in git.

Tautulli isn't needed: the dashboard reads now playing and recently played
from Plex itself. Keep Tautulli for your own server reports.

## 1. The Fedora box's address

```bash
hostname -I            # first entry is the home network address, e.g. 192.168.1.50
tailscale ip -4        # the Tailscale address, 100.x.x.x (if Tailscale is installed)
```

Write down the home network address. Use the Tailscale one only if the PC
also runs Tailscale.

## 2. Is Plex running?

```bash
systemctl status plexmediaserver --no-pager     # want: active (running)
```

## 3. What is it listening on?

```bash
sudo ss -tlnp | grep ':32400'
```

Good: `0.0.0.0:32400` (or `*:` or `[::]:`). That accepts connections from
the network.

## 4. Does it answer locally?

```bash
curl -s http://127.0.0.1:32400/identity | head -3     # want: XML with a machineIdentifier
```

## 5. Get the Plex token

Either from the Plex web app (open any movie → **⋯** → **Get Info** →
**View XML**, then copy what follows `X-Plex-Token=` in the address), or
from Plex's settings file:

```bash
sudo grep -o 'PlexOnlineToken="[^"]*"' \
  "/var/lib/plexmediaserver/Library/Application Support/Plex Media Server/Preferences.xml"
```

The token is the part inside the quotes. Put it straight into
`dashboard.env` on the PC (step 8); don't paste it into this file.

Check that it can read what's playing and the watch history (put your token
in place of `TOKEN`; the leading space keeps the command out of shell
history):

```bash
 curl -s -o /dev/null -w '%{http_code}\n' -H 'X-Plex-Token: TOKEN' http://127.0.0.1:32400/status/sessions               # want: 200
 curl -s -o /dev/null -w '%{http_code}\n' -H 'X-Plex-Token: TOKEN' http://127.0.0.1:32400/status/sessions/history/all   # want: 200
```

401 means the token is wrong. It has to be the server owner's token.

## 6. Let the PC in through the firewall

Check whether the port is already open:

```bash
sudo firewall-cmd --get-active-zones
sudo firewall-cmd --list-all
```

If `32400/tcp` isn't listed (and no `plex` service is), open it **to the
Windows PC only**. Replace `PC-ADDRESS` with the PC's address (on Windows:
`ipconfig` for the LAN IPv4 address, or `tailscale ip -4` if you chose the
Tailscale address in step 1):

```bash
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="32400" protocol="tcp" accept'
sudo firewall-cmd --reload
```

If `--get-active-zones` showed your active interface (or `tailscale0`) in a
zone other than the default, pass `--zone=<zone>` to `--add-rich-rule` (and
to `--remove-rich-rule` in step 9).

This is only for development. Once the dashboard runs on the Fedora box it
talks to Plex on `127.0.0.1`, and the rule can go (step 9).

## 7. Test from the Windows PC

In PowerShell on the PC (replace `FEDORA` with the address from step 1):

```powershell
Test-NetConnection FEDORA -Port 32400     # want: TcpTestSucceeded : True
```

Or open `http://FEDORA:32400/web` in a browser.

## 8. Fill in the dashboard settings on the PC

In `D:\Projects\My-Dashboard\dashboard.env`:

```
PLEX_URL=http://FEDORA:32400
PLEX_TOKEN=<token from step 5>
```

Restart the dashboard from `D:\Projects\My-Dashboard` (Ctrl+C, then
`cargo run -p dash-server`) so it picks up `dashboard.env` from the working
directory. The startup line should say `plex=live`, and the Plex cards lose
their "sample" badge. A line starting `plex:` or `plex activity:` means a
connection failed, and says why.

## 9. Later, when the dashboard moves to Fedora

Remove the development firewall rule (same `PC-ADDRESS` and `--zone` if used
in step 6):

```bash
sudo firewall-cmd --permanent --remove-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="32400" protocol="tcp" accept'
sudo firewall-cmd --reload
```

and set `PLEX_URL` back to `http://127.0.0.1:32400` in the Fedora copy of
`dashboard.env`.

## If something fails

| Symptom | Likely cause |
| --- | --- |
| Step 7 fails, step 4 works | Firewall (step 6) |
| Step 4 fails | Plex isn't running (step 2) |
| Dashboard log says 401 for Plex | Wrong or old Plex token, or not the owner's token |
| Now playing works but recently played is empty | Nothing finished yet: Plex adds a play to its history once it's marked watched (about 90% through) |
