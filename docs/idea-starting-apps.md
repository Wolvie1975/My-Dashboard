# Idea: starting the dashboard from another app, and the other way round

Status: parked, to revisit. Nothing here is built yet. Today the dashboard
starts no other programs, and nothing starts the dashboard for you (the
desktop app connects to its address but doesn't launch it).

## Another Rust app starting the dashboard

1. **As a separate program.** Any Rust program can launch the `dashboard`
   executable:

   ```rust
   std::process::Command::new(r"D:\Projects\My-Dashboard\target\release\dashboard.exe")
       .current_dir(r"D:\Projects\My-Dashboard")   // so it finds dashboard.env
       .spawn()?;
   ```

   Watch for:
   - **Working folder:** the dashboard reads `dashboard.env` from the folder
     it runs in.
   - **Port:** only one copy can use 8080. Check `http://127.0.0.1:8080/healthz`
     first; if it answers `ok`, it's already running.
   - **Stopping it:** decide whether the dashboard should stop when the app
     that started it closes.

2. **Built into the other app.** `dash-core` is already a library. The server
   could also be made startable as a function (for example
   `dash_server::run(config)`), so another Rust app runs the dashboard inside
   itself instead of as a second program.

3. **Tauri sidecar.** The desktop app (`desktop/`) bundles the dashboard
   executable, starts it when its window opens and stops it when the window
   closes. This makes the desktop app self-contained on Windows.

## The dashboard starting another app

The server can launch programs the same way, with `Command`. For example, a
button on the page could start or restart something.

Safety rule: anything that can press that button (your phone included) can
then run programs on the host. Tailscale and `DASH_ALLOWED_USERS` limit that
to you, but only allow a **fixed list** of programs configured on the host,
never a program or arguments named in the request.

## On Fedora

Let systemd start things instead. It already starts the dashboard at login or
boot and restarts it if it crashes (`deploy/dashboard.service`). One service
can depend on or start another (`Wants=`, `After=`), with no code in the
dashboard.

## Questions for when we revisit

- Which app should start which? The desktop app starting the dashboard, or a
  different app?
- On Windows only, or on Fedora too?
- Should closing the starting app stop the dashboard?
