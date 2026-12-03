# Fedora checklist: connect Plex and Tautulli to the dashboard

While the dashboard runs on the Windows PC, it has to reach Plex and Tautulli
on the Fedora box over the network. Run these on the Fedora box, in order.
Each step says what a good answer looks like.

> Keep the Plex token and the Tautulli API key private. They go in
> `D:\Projects\My-Dashboard\dashboard.env` on the PC and nowhere else: not in
> chat, not in git.

## 1. The Fedora box's address

```bash
hostname -I            # first entry is the home network address, e.g. 192.168.1.50
tailscale ip -4        # the Tailscale address, 100.x.x.x (if Tailscale is installed)
```

Write down the home network address. Use the Tailscale one only if the PC
also runs Tailscale.

## 2. Are Plex and Tautulli running?

```bash
systemctl status plexmediaserver --no-pager     # want: active (running)
systemctl status tautulli --no-pager            # want: active (running)
```

If Tautulli isn't a service with that name, it may run in a container:
`docker ps` or `podman ps` lists it.

## 3. What are they listening on?

```bash
sudo ss -tlnp | grep -E ':32400|:8181'
```

Good: `0.0.0.0:32400` and `0.0.0.0:8181` (or `*:` or `[::]:`). These accept
connections from the network.

Not good: `127.0.0.1:8181` means Tautulli only answers on the Fedora box
itself. Fix it in Tautulli: **Settings → Web Interface → HTTP Host**, set it
to `0.0.0.0`, save, and restart Tautulli. (If Tautulli runs in Docker or
Podman, `ss` will show `docker-proxy` or `rootlessport` instead—check that
its port mapping isn't bound to `127.0.0.1:8181:8181` as well.)

## 4. Do they answer locally?

```bash
curl -s http://127.0.0.1:32400/identity | head -3     # want: XML with a machineIdentifier
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8181/   # want: 200 or 303
```

## 5. Get the Plex token

Either from the Plex web app (open any movie → **⋯** → **Get Info** →
**View XML**, then copy what follows `X-Plex-Token=` in the address), or
from Plex's settings file:

```bash
sudo grep -o 'PlexOnlineToken="[^"]*"' \
  "/var/lib/plexmediaserver/Library/Application Support/Plex Media Server/Preferences.xml"
```
o4HAkVcdpoHWcqQmtEy7
The token is the part inside the quotes.

## 6. Get the Tautulli API key

In Tautulli: **Settings → Web Interface → API**. Tick **Enable API**, copy
the **API key**, and save.

Check it works (put your key in place of `KEY`; prefix the command with a
space if you don't want the key saved in shell history):

```bash
curl -s "http://127.0.0.1:8181/api/v2?apikey=KEY&cmd=get_activity" | head -c 200; echo
```

Want: JSON containing `"result": "success"`.

## 7. Let the PC in through the firewall

Check whether the ports are already open:

```bash
sudo firewall-cmd --get-active-zones
sudo firewall-cmd --list-all
```

If `32400/tcp` and `8181/tcp` aren't listed (and no `plex` service is),
open them **to the Windows PC only**. Replace `PC-ADDRESS` with the PC's
address (on Windows: `ipconfig` for the LAN IPv4 address, or `tailscale ip -4`
if you chose the Tailscale address in step 1):

```bash
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="32400" protocol="tcp" accept'
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="8181" protocol="tcp" accept'
sudo firewall-cmd --reload
```

If `--get-active-zones` showed your active interface (or `tailscale0`) in a
zone other than the default, pass `--zone=<zone>` to both `--add-rich-rule`
commands (and to `--remove-rich-rule` in step 10).

This is only for development. Once the dashboard runs on the Fedora box it
talks to Plex and Tautulli on `127.0.0.1`, and these rules can go (step 10).

## 8. Test from the Windows PC

In PowerShell on the PC (replace `FEDORA` with the address from step 1):

```powershell
Test-NetConnection FEDORA -Port 32400     # want: TcpTestSucceeded : True
Test-NetConnection FEDORA -Port 8181      # want: TcpTestSucceeded : True
```

Or open `http://FEDORA:32400/web` and `http://FEDORA:8181` in a browser.

## 9. Fill in the dashboard settings on the PC

In `D:\Projects\My-Dashboard\dashboard.env`:

```
PLEX_URL=http://FEDORA:32400
PLEX_TOKEN=<token from step 5>
TAUTULLI_URL=http://FEDORA:8181
TAUTULLI_API_KEY=<key from step 6>
```

Restart the dashboard from `D:\Projects\My-Dashboard` (Ctrl+C, then
`cargo run -p dash-server`) so it picks up `dashboard.env` from the working
directory. The startup line should say `plex=live · tautulli=live`, and the
Plex cards lose their "sample" badge. A line starting `plex:` or `tautulli:`
means a connection failed, and says why.

The Tautulli webhook (instant updates) won't reach the PC. That's fine: the
dashboard checks Tautulli every 15 seconds anyway. The webhook gets set up
when the dashboard moves to the Fedora box.

## 10. Later, when the dashboard moves to Fedora

Remove the development firewall rules (same `PC-ADDRESS` and `--zone` if used
in step 7):

```bash
sudo firewall-cmd --permanent --remove-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="32400" protocol="tcp" accept'
sudo firewall-cmd --permanent --remove-rich-rule='rule family="ipv4" source address="PC-ADDRESS" port port="8181" protocol="tcp" accept'
sudo firewall-cmd --reload
```

and set `PLEX_URL` and `TAUTULLI_URL` back to `http://127.0.0.1:...` in the
Fedora copy of `dashboard.env`.

## If something fails

| Symptom | Likely cause |
| --- | --- |
| Step 8 fails, step 4 works | Firewall (step 7), or Tautulli bound to 127.0.0.1 (step 3) |
| Step 4 fails | The service isn't running (step 2) |
| Dashboard log says 401 for Plex | Wrong or old Plex token |
| Dashboard log mentions the API key for Tautulli | API not enabled, or wrong key (step 6) |
