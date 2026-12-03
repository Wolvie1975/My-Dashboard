// Renders the dashboard from the server's snapshot, live over a WebSocket.
// Plain JavaScript on purpose: no build step, so it runs the same in the
// Tauri desktop app, a desktop browser and a phone.
(function () {
  'use strict';

  var snap = null;
  // Inside the Tauri desktop app, mail links navigate in place and the app
  // catches them to open the docked webmail panel.
  var inDesktopApp = false;
  try {
    if (new URLSearchParams(location.search).get('shell') === 'desktop') sessionStorage.setItem('dash:shell', 'desktop');
    inDesktopApp = sessionStorage.getItem('dash:shell') === 'desktop';
  } catch (e) { /* ignore */ }
  var $ = function (id) { return document.getElementById(id); };

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }
  function tz() { return (snap && snap.tz) || undefined; }
  function fmt(opts) {
    try { return new Intl.DateTimeFormat('en-US', Object.assign({ timeZone: tz() }, opts)); }
    catch (e) { return new Intl.DateTimeFormat('en-US', opts); }
  }
  function time12(d) { return fmt({ hour: 'numeric', minute: '2-digit' }).format(d); }
  function dayKey(d) { return fmt({ year: 'numeric', month: '2-digit', day: '2-digit' }).format(d); }
  function ago(iso) {
    if (!iso) return 'never';
    var s = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000);
    if (s < 60) return 'just now';
    if (s < 3600) return Math.round(s / 60) + ' min ago';
    if (s < 86400) return Math.round(s / 3600) + ' h ago';
    return Math.round(s / 86400) + ' d ago';
  }
  function mins(sec) {
    if (sec == null) return '';
    var h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = Math.floor(sec % 60);
    var mm = h ? String(m).padStart(2, '0') : String(m);
    return (h ? h + ':' : '') + mm + ':' + String(s).padStart(2, '0');
  }
  function isPhone() {
    return window.matchMedia('(max-width: 760px)').matches && window.matchMedia('(pointer: coarse)').matches;
  }
  function badge(meta) {
    if (!meta) return '';
    var out = meta.source === 'sample' ? '<span class="badge sample" title="This source is not set up yet">sample</span>' : '';
    if (meta.error) out += '<span class="warn" title="' + esc(meta.error) + '">Couldn’t refresh · data from ' + esc(ago(meta.updated_at)) + '</span>';
    return out;
  }

  // ---- Clock -------------------------------------------------------------
  function tick() {
    var now = new Date();
    var parts = fmt({ hour: 'numeric', minute: '2-digit' }).formatToParts(now);
    var hm = parts.filter(function (p) { return p.type !== 'dayPeriod' && p.type !== 'literal' || p.value === ':'; })
      .map(function (p) { return p.value; }).join('').trim();
    var ap = (parts.find(function (p) { return p.type === 'dayPeriod'; }) || {}).value || '';
    $('clock').textContent = hm;
    $('clock').setAttribute('aria-label', hm + ' ' + ap);
    $('ampm').textContent = ap;
    $('date').textContent = fmt({ weekday: 'long', month: 'long', day: 'numeric' }).format(now);
  }

  // ---- Sections ----------------------------------------------------------
  function renderMail(mail) {
    var phone = isPhone();
    $('mail-list').innerHTML = mail.accounts.map(function (a) {
      var href = phone && a.app_url ? a.app_url : a.web_url;
      return '<a class="mail-row" href="' + esc(href) + '"' + (inDesktopApp ? '' : ' target="_blank" rel="noopener"') + ' aria-label="Open ' + esc(a.name) + ' mail">' +
        '<span class="swatch" style="background:' + esc(a.color) + '"></span>' +
        '<span class="mail-name"><b>' + esc(a.name) + '</b><span class="muted small">' + esc(a.detail) + '</span></span>' +
        '<span class="btn" aria-hidden="true">Open</span>' +
        '<svg class="chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#A3AEBD" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>' +
        '</a>';
    }).join('');
  }

  function renderAgenda(agenda) {
    var colors = {};
    agenda.calendars.forEach(function (c) { colors[c.id] = c.color; });
    $('cal-legend').innerHTML = agenda.calendars.map(function (c) {
      return '<span><span class="dot" style="background:' + esc(c.color) + '"></span>' + esc(c.name) + (c.meta.error ? ' <span class="warn">!</span>' : '') + '</span>';
    }).join('');
    var anySample = agenda.calendars.some(function (c) { return c.meta.source === 'sample'; });
    var err = agenda.calendars.filter(function (c) { return c.meta.error; })[0];
    $('agenda-badge').innerHTML = badge({ source: anySample ? 'sample' : 'live', error: err && err.meta.error, updated_at: err && err.meta.updated_at });

    var now = Date.now(), today = dayKey(new Date());
    var tomorrow = dayKey(new Date(now + 86400000));
    var groups = [], byDay = {};
    agenda.events.forEach(function (e) {
      var start = new Date(e.start), end = new Date(e.end);
      if (end.getTime() < now - 12 * 3600000) return;
      var key = dayKey(start);
      if (!byDay[key]) { byDay[key] = []; groups.push({ key: key, date: start, items: byDay[key] }); }
      byDay[key].push(e);
    });
    groups = groups.slice(0, 3);
    var upcoming = 0;
    var html = groups.map(function (g) {
      var label = g.key === today ? 'Today' : g.key === tomorrow ? 'Tomorrow' : fmt({ weekday: 'long', month: 'short', day: 'numeric' }).format(g.date);
      var shownOnPhone = false;
      var rows = g.items.map(function (e) {
        var start = new Date(e.start), end = new Date(e.end);
        var past = end.getTime() < now, live = start.getTime() <= now && !past;
        var cls = past ? ' past' : live ? ' now' : '';
        if (!past) { upcoming += 1; if (upcoming > 3) cls += ' later'; else shownOnPhone = true; }
        var when = e.all_day ? 'All day' : time12(start);
        if (g.key !== today && !e.all_day) when = time12(start);
        var meta = (colors[e.calendar] ? e.calendar.charAt(0).toUpperCase() + e.calendar.slice(1) : '') + (e.location ? ' · ' + e.location : '');
        var soon = !past && !live && start.getTime() - now < 3 * 3600000 ? ' · in ' + Math.max(1, Math.round((start.getTime() - now) / 60000)) + ' min' : '';
        if (live) soon = ' · now';
        return '<div class="ev' + cls + '" style="--ev-color:' + esc(colors[e.calendar] || '#4C8DFF') + '">' +
          '<div class="ev-time">' + esc(when) + '</div>' +
          '<div class="ev-body" style="border-left-color:' + esc(colors[e.calendar] || '#4C8DFF') + '"><b>' + esc(e.title) + '</b>' +
          '<div class="muted small">' + esc(meta + soon) + '</div></div></div>';
      }).join('');
      // On phones only the next three events show, so hide headings left empty.
      var labelCls = g.key === today ? ' today-label' : shownOnPhone ? '' : ' later';
      return '<div class="day-label' + labelCls + '">' + esc(label) + '</div>' + rows;
    }).join('');
    $('agenda-list').innerHTML = html || '<div class="empty">Nothing on the calendar this week.</div>';
  }

  // ---- Weather -----------------------------------------------------------
  // Icons are drawn here, no image files: a cloud made of circles, plus a
  // sun, moon, rain, snow or lightning as the server's icon name says.
  var WX = { sun: '#F5B95C', moon: '#C9D1DC', cloud: '#A3AEBD', dark: '#7F8A99', rain: '#4C8DFF', snow: '#E6EAF0', bolt: '#F5B95C' };
  function wxCloud(color, dy) {
    return '<g fill="' + color + '" transform="translate(0 ' + (dy || 0) + ')">' +
      '<circle cx="9" cy="12" r="4"/><circle cx="14" cy="9.5" r="5"/><circle cx="18" cy="13" r="3.5"/>' +
      '<rect x="5" y="12" width="16.5" height="4.5" rx="2.25"/></g>';
  }
  function wxSun(cx, cy, r) {
    var rays = '';
    for (var i = 0; i < 8; i++) {
      var a = i * Math.PI / 4, c = Math.cos(a), s = Math.sin(a);
      rays += '<line x1="' + (cx + c * r * 1.55).toFixed(2) + '" y1="' + (cy + s * r * 1.55).toFixed(2) +
        '" x2="' + (cx + c * r * 2.1).toFixed(2) + '" y2="' + (cy + s * r * 2.1).toFixed(2) + '"/>';
    }
    return '<g stroke="' + WX.sun + '" stroke-width="1.8" stroke-linecap="round">' + rays + '</g>' +
      '<circle cx="' + cx + '" cy="' + cy + '" r="' + r + '" fill="' + WX.sun + '"/>';
  }
  function wxMoon(cx, cy, r) {
    // A disc with a bite taken out by a second, offset disc.
    var id = 'm' + Math.random().toString(36).slice(2, 8);
    return '<mask id="' + id + '"><rect width="24" height="24" fill="#fff"/><circle cx="' + (cx + r * 0.55) + '" cy="' + (cy - r * 0.45) + '" r="' + (r * 0.85) + '" fill="#000"/></mask>' +
      '<circle cx="' + cx + '" cy="' + cy + '" r="' + r + '" fill="' + WX.moon + '" mask="url(#' + id + ')"/>';
  }
  function wxDrops(color, shape) {
    var out = '';
    [8, 12.5, 17].forEach(function (x) {
      out += shape === 'dot' ? '<circle cx="' + x + '" cy="20.5" r="1.3" fill="' + color + '"/>'
        : shape === 'flake' ? '<g stroke="' + color + '" stroke-width="1.4" stroke-linecap="round"><line x1="' + (x - 1.5) + '" y1="20.5" x2="' + (x + 1.5) + '" y2="20.5"/><line x1="' + x + '" y1="19" x2="' + x + '" y2="22"/></g>'
        : '<line x1="' + x + '" y1="19" x2="' + (x - 1.5) + '" y2="22.5" stroke="' + color + '" stroke-width="1.8" stroke-linecap="round"/>';
    });
    return out;
  }
  function wxIcon(name, size, label) {
    var body;
    switch (name) {
      case 'clear-day': body = wxSun(12, 12, 4.5); break;
      case 'clear-night': body = wxMoon(12, 12, 7); break;
      case 'partly-day': body = wxSun(8, 8, 3.2) + wxCloud(WX.cloud, 3); break;
      case 'partly-night': body = wxMoon(8.5, 7.5, 4.5) + wxCloud(WX.cloud, 3); break;
      case 'fog':
        body = '<g stroke="' + WX.cloud + '" stroke-width="2" stroke-linecap="round"><line x1="4" y1="8" x2="20" y2="8"/><line x1="6" y1="12.5" x2="18" y2="12.5"/><line x1="4" y1="17" x2="20" y2="17"/></g>';
        break;
      case 'drizzle': body = wxCloud(WX.cloud, -1) + wxDrops(WX.rain, 'dot'); break;
      case 'rain': body = wxCloud(WX.dark, -1) + wxDrops(WX.rain); break;
      case 'sleet': body = wxCloud(WX.dark, -1) + wxDrops(WX.rain, 'dot') + wxDrops(WX.snow, 'flake').replace(/<g /, '<g opacity="0.8" '); break;
      case 'snow': body = wxCloud(WX.cloud, -1) + wxDrops(WX.snow, 'flake'); break;
      case 'storm': body = wxCloud(WX.dark, -1) + '<path d="M13 15.5 10 20h3l-1.5 3.5L16 18.5h-3l1.5-3z" fill="' + WX.bolt + '"/>'; break;
      default: body = wxCloud(WX.cloud, 2);
    }
    return '<svg class="wx-icon" width="' + size + '" height="' + size + '" viewBox="0 0 24 24" role="img" aria-label="' + esc(label || name) + '">' + body + '</svg>';
  }
  function deg(f) { return f == null ? '--' : Math.round(f) + '°'; }

  function renderWeather(w) {
    if (!w) return;
    $('weather-badge').innerHTML = badge(w.meta);
    $('weather-place').textContent = w.place && w.meta.source === 'live' ? w.place.name : '';

    $('weather-alerts').innerHTML = (w.alerts || []).map(function (a) {
      var severe = a.severity === 'Extreme' || a.severity === 'Severe';
      return '<div class="wx-alert' + (severe ? ' severe' : '') + '" role="alert">' +
        '<span><b>' + esc(a.event) + '</b>' + (a.ends ? ' · until ' + esc(time12(new Date(a.ends))) : '') + '</span>' +
        (a.headline ? '<span class="small">' + esc(a.headline) + '</span>' : '') + '</div>';
    }).join('');

    var c = w.current, today = (w.daily || [])[0];
    $('weather-now').innerHTML = !c ? '<div class="empty">No weather yet.</div>' :
      '<div class="wx-now-top">' + wxIcon(c.icon, 56, c.summary) + '<span class="wx-temp">' + esc(deg(c.temp_f)) + '</span></div>' +
      '<div class="wx-summary">' + esc(c.summary) + '</div>' +
      '<div class="muted small">Feels like ' + esc(deg(c.feels_like_f)) +
        (c.wind_mph != null ? ' · Wind ' + esc(Math.round(c.wind_mph)) + ' mph' : '') +
        (c.humidity_pct != null ? ' · Humidity ' + esc(c.humidity_pct) + '%' : '') + '</div>' +
      (today ? '<div class="muted small">High ' + esc(deg(today.high_f)) + ' · Low ' + esc(deg(today.low_f)) + '</div>' : '');

    $('weather-hours').innerHTML = (w.hourly || []).map(function (h, i) {
      var label = i === 0 ? 'Now' : fmt({ hour: 'numeric' }).format(new Date(h.at));
      return '<div class="wx-hour' + (i === 0 ? ' now' : '') + '">' +
        '<span class="wx-hour-time">' + esc(label) + '</span>' + wxIcon(h.icon, 28, h.summary) +
        '<span class="wx-hour-temp">' + esc(deg(h.temp_f)) + '</span>' +
        '<span class="wx-pop">' + (h.precip_pct >= 20 ? esc(h.precip_pct) + '%' : '') + '</span></div>';
    }).join('');

    $('weather-days').innerHTML = (w.daily || []).map(function (d, i) {
      // Dates come as YYYY-MM-DD; read them at noon UTC so no zone shifts the day.
      var name = i === 0 ? 'Today' : new Intl.DateTimeFormat('en-US', { weekday: 'short', timeZone: 'UTC' }).format(new Date(d.date + 'T12:00:00Z'));
      return '<div class="wx-day" title="' + esc(d.summary) + '">' +
        '<span class="wx-day-name">' + esc(name) + '</span>' + wxIcon(d.icon, 24, d.summary) +
        '<span class="wx-pop">' + (d.precip_pct >= 20 ? esc(d.precip_pct) + '%' : '') + '</span>' +
        '<span class="wx-day-range">' + esc(deg(d.high_f)) + ' <span class="lo">' + esc(deg(d.low_f)) + '</span></span></div>';
    }).join('');
  }

  // ---- Charging ----------------------------------------------------------
  // The server does the real math (dash-core/src/charge.rs). This copy of the
  // rates only drives the preview under the form before Start is pressed.
  var BAND_TENTHS = { normal: 30, cold: 35, deep: 45 };
  var BOLT = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 2 4 14h7l-1 8 9-12h-7z"/></svg>';
  var chargeAtEdited = false;

  // "21:05" in the dashboard's time zone, for the time inputs.
  function clockNow() {
    var h = '00', m = '00';
    fmt({ hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(new Date()).forEach(function (p) {
      if (p.type === 'hour') h = p.value;
      if (p.type === 'minute') m = p.value;
    });
    return h + ':' + m;
  }
  function duration(min) {
    var h = Math.floor(min / 60), m = min % 60;
    return h ? h + ' h' + (m ? ' ' + m + ' min' : '') : m + ' min';
  }
  function clock12(minOfDay) {
    minOfDay = ((minOfDay % 1440) + 1440) % 1440;
    var h = Math.floor(minOfDay / 60), m = minOfDay % 60;
    return (h % 12 || 12) + ':' + String(m).padStart(2, '0') + ' ' + (h < 12 ? 'AM' : 'PM');
  }
  function chargeTarget() { return (snap && snap.charge && snap.charge.target_pct) || 85; }

  // Pick the temperature band from the live outdoor temperature, until the
  // band is changed by hand (a garaged car charges at the normal rate).
  var chargeBandEdited = false;
  function autoBand() {
    var w = snap && snap.weather, hint = $('charge-band-hint');
    var t = w && w.meta && w.meta.source === 'live' && w.current ? w.current.temp_f : null;
    if (chargeBandEdited || t == null) { hint.hidden = true; return; }
    $('charge-band').value = t >= 32 ? 'normal' : t >= 15 ? 'cold' : 'deep';
    hint.className = 'small band-hint';
    hint.textContent = 'Picked from the current ' + Math.round(t) + '°F. Change it if the car is garaged.';
    hint.hidden = false;
  }

  function chargePreview() {
    var pct = parseInt($('charge-pct').value, 10), at = $('charge-at').value, target = chargeTarget(), out = '';
    if (!isNaN(pct) && pct >= 0 && pct <= 100 && /^\d\d:\d\d$/.test(at)) {
      if (pct >= target) {
        out = 'Already at ' + target + '% or more.';
      } else {
        var minutes = Math.ceil((target - pct) * BAND_TENTHS[$('charge-band').value] / 10);
        var end = +at.slice(0, 2) * 60 + +at.slice(3, 5) + minutes;
        out = 'Stop at ' + clock12(end) + (end >= 1440 ? ' (next day)' : '') + ' · ' + duration(minutes);
      }
    }
    $('charge-preview').textContent = out;
  }

  function renderCharge(charge) {
    charge = charge || { target_pct: 85, reminders: false, session: null };
    var s = charge.session, replugOpen = !$('charge-replug').hidden;
    $('charge-form').hidden = !!s;
    $('charge-session').hidden = !s;
    $('charge-refresh').hidden = !s;
    if (!s) {
      $('charge-replug').hidden = true;
      $('charge-actions').hidden = true;
      if (!chargeAtEdited) $('charge-at').value = clockNow();
      autoBand();
      chargePreview();
      return;
    }
    $('charge-actions').hidden = replugOpen;

    var now = Date.now(), plug = new Date(s.plugged_in_at).getTime(), stop = new Date(s.stop_at).getTime();
    var target = charge.target_pct, pct, status;
    if (now < plug) {
      pct = s.start_pct;
      status = '<div class="muted">Plug in at ' + esc(time12(new Date(plug))) + '</div>';
    } else if (now < stop) {
      // An estimate from the rate: the car doesn't report its charge any more.
      pct = Math.min(target, Math.floor(s.start_pct + (now - plug) / 60000 / s.minutes_per_pct));
      status = '<div class="charging">' + BOLT + 'Charging · ' + esc(duration(Math.ceil((stop - now) / 60000))) + ' left</div>';
    } else {
      pct = target;
      status = '<div class="stop-now">Turn off the charger now</div>';
    }
    var reminder = !charge.reminders ? '<span class="muted">No reminder: Google Calendar isn’t set up.</span>'
      : s.reminder_error ? '<span class="warn">Reminder not set: ' + esc(s.reminder_error) + '</span>'
      : s.event_id ? '<span class="muted">Reminder set in Google Calendar.</span>'
      : '';
    var circ = 326.7, dash = (circ * pct / 100).toFixed(1);
    var label = (now >= plug && now < stop ? '≈' : '') + pct + '%';
    $('charge-session').innerHTML =
      '<div class="charge-main">' +
        '<svg class="charge-ring" width="120" height="120" viewBox="0 0 120 120" role="img" aria-label="Battery about ' + esc(pct) + ' percent">' +
          '<circle cx="60" cy="60" r="52" fill="none" stroke="#1F2733" stroke-width="10"/>' +
          '<circle cx="60" cy="60" r="52" fill="none" stroke="#3DD68C" stroke-width="10" stroke-linecap="round" stroke-dasharray="' + dash + ' ' + circ + '" transform="rotate(-90 60 60)"/>' +
          '<text x="60" y="68" text-anchor="middle" fill="#E6EAF0" font-family="JetBrains Mono, monospace" font-size="24" font-weight="700">' + esc(label) + '</text>' +
        '</svg>' +
        '<div class="charge-facts">' +
          '<div class="big-num">Stop at ' + esc(time12(new Date(stop))) + '</div>' +
          status +
          '<div class="muted small">' + esc(s.start_pct + '% → ' + target + '% · ' + duration(s.minutes) + ' at ' + s.minutes_per_pct.toFixed(1) + ' min per 1%') + '</div>' +
        '</div>' +
      '</div>' +
      (reminder ? '<div class="small foot">' + reminder + '</div>' : '');
  }

  function renderPlex(plex) {
    var n = plex.streams.length;
    $('stream-count').innerHTML = n ? '<span class="badge live">' + n + (n === 1 ? ' stream' : ' streams') + '</span>' : '';
    $('nav-plex').textContent = n ? n + ' live' : '';
    $('playing-badge').innerHTML = badge(plex.activity_meta);
    $('streams').innerHTML = n ? plex.streams.map(function (s) {
      var time = s.elapsed_s != null && s.duration_s ? mins(s.elapsed_s) + ' / ' + mins(s.duration_s) : '';
      var bw = s.bandwidth_kbps ? (s.bandwidth_kbps / 1000).toFixed(1) + ' Mbps' : '';
      return '<div class="stream">' +
        '<div class="poster" aria-hidden="true">' + (s.state === 'paused' ? '❚❚' : '') + '</div>' +
        '<div class="stream-main">' +
          '<div><span class="stream-title">' + esc(s.title) + '</span> <span class="muted small">' + esc(s.subtitle) + '</span></div>' +
          '<div class="small" style="color:var(--text-2)">' + esc(s.user) + (s.player ? ' · ' + esc(s.player) : '') + (s.decision === 'Transcode' ? ' · transcode' : '') + '</div>' +
          '<div class="bar" role="img" aria-label="' + esc(s.progress_pct) + ' percent watched"><div style="width:' + esc(s.progress_pct) + '%"></div></div>' +
          '<div class="stream-meta"><span>' + esc(time) + '</span><span>' + esc(s.decision) + '</span><span>' + esc(bw) + '</span></div>' +
        '</div></div>';
    }).join('') : '<div class="empty">Nothing playing right now.</div>';

    var sv = plex.server;
    var libs = sv.libraries.slice(0, 4).map(function (l) {
      return '<div class="stat"><span class="muted small">' + esc(l.title) + '</span><b class="mono">' + esc(l.count == null ? '--' : l.count.toLocaleString('en-US')) + '</b></div>';
    }).join('');
    var transcodes = plex.streams.filter(function (s) { return s.decision === 'Transcode'; }).length;
    $('server-body').innerHTML =
      '<div class="online"><span class="dot ' + (sv.online ? 'ok' : 'bad') + '" style="width:10px;height:10px"></span>' + (sv.online ? 'Online' : 'Offline') + '</div>' +
      '<div class="stats">' +
        '<div class="stat"><span class="muted small">Version</span><b>' + esc(sv.version || 'unknown') + '</b></div>' +
        '<div class="stat"><span class="muted small">Transcodes</span><b>' + transcodes + ' active</b></div>' +
        libs +
      '</div>';
    $('server-badge').innerHTML = badge(plex.server_meta);

    $('history').innerHTML = '<div class="hist">' + (plex.history.length ? plex.history.map(function (h) {
      var d = new Date(h.watched_at);
      var when = dayKey(d) === dayKey(new Date()) ? 'Today ' + time12(d)
        : dayKey(d) === dayKey(new Date(Date.now() - 86400000)) ? 'Yesterday ' + time12(d)
        : fmt({ weekday: 'short' }).format(d) + ' ' + time12(d);
      return '<div class="hist-row"><span>' + esc(h.title) + '</span><span style="color:var(--text-2)">' + esc(h.user) +
        '</span><span style="color:var(--text-2)">' + esc(h.player) + '</span><span class="hist-when">' + esc(when) + '</span></div>';
    }).join('') : '<div class="empty">No plays yet.</div>') + '</div>';
  }

  function render() {
    if (!snap) return;
    $('host-name').textContent = snap.host;
    renderMail(snap.mail);
    renderAgenda(snap.agenda);
    renderWeather(snap.weather);
    renderCharge(snap.charge);
    renderPlex(snap.plex);
    $('synced').textContent = 'Overview · updated ' + ago(snap.generated_at);
    tick();
  }

  // ---- Connection --------------------------------------------------------
  function setConn(ok, text) {
    ['conn-dot', 'conn-dot-2'].forEach(function (id) { $(id).className = 'dot ' + (ok ? 'ok' : 'bad'); });
    $('conn-text').textContent = text;
  }

  var retry = 1000;
  function connect() {
    var proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    var ws = new WebSocket(proto + '//' + location.host + '/api/ws');
    ws.onopen = function () { retry = 1000; setConn(true, location.protocol === 'https:' ? 'Connected over Tailscale' : 'Connected'); };
    ws.onmessage = function (ev) {
      try { snap = JSON.parse(ev.data); } catch (e) { return; }
      render();
      try { localStorage.setItem('dash:last', ev.data); } catch (e) { /* storage unavailable */ }
    };
    ws.onclose = function () {
      setConn(false, 'Host unreachable · retrying');
      setTimeout(connect, retry);
      retry = Math.min(retry * 2, 15000);
    };
  }

  // Show the last data straight away (useful on a phone with a slow connection).
  try { var cached = localStorage.getItem('dash:last'); if (cached) { snap = JSON.parse(cached); render(); } } catch (e) { /* ignore */ }

  function chargeError(msg) {
    $('charge-error').textContent = msg || '';
    $('charge-error').hidden = !msg;
  }
  // Resolves true when the host accepted the change; the new state then
  // arrives over the WebSocket like any other update.
  function chargeSend(method, path, body) {
    chargeError('');
    return fetch(path, {
      method: method,
      headers: body ? { 'Content-Type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined
    }).then(function (res) {
      if (res.ok) return true;
      return res.text().then(function (t) { chargeError(t || 'That didn’t work (' + res.status + ').'); return false; });
    }).catch(function () { chargeError('Can’t reach the dashboard host.'); return false; });
  }
  function showReplug(open) {
    $('charge-replug').hidden = !open;
    $('charge-actions').hidden = open;
    if (open) { $('charge-replug-at').value = clockNow(); $('charge-replug-at').focus(); }
  }
  $('charge-form').addEventListener('submit', function (e) {
    e.preventDefault();
    var pct = parseInt($('charge-pct').value, 10);
    if (isNaN(pct) || pct < 0 || pct > 100) { chargeError('Enter the battery level, from 0 to 100.'); return; }
    if (!/^\d\d:\d\d$/.test($('charge-at').value)) { chargeError('Enter the plug-in time.'); return; }
    chargeSend('POST', '/api/charge', { start_pct: pct, band: $('charge-band').value, plugged_in_at: $('charge-at').value })
      .then(function (ok) { if (ok) { $('charge-pct').value = ''; chargeAtEdited = false; chargeBandEdited = false; } });
  });
  // Recalculate now: fetch the latest state (in case another screen changed
  // it) and redraw the estimate. The card also redraws itself every 10 seconds.
  $('charge-refresh').addEventListener('click', function () {
    var btn = $('charge-refresh');
    btn.disabled = true;
    fetch('/api/snapshot')
      .then(function (res) { return res.ok ? res.json() : null; })
      .then(function (fresh) { if (fresh) snap = fresh; })
      .catch(function () { /* offline: redraw from what we have */ })
      .then(function () { render(); btn.disabled = false; });
  });
  $('charge-pct').addEventListener('input', chargePreview);
  $('charge-band').addEventListener('change', function () { chargeBandEdited = true; $('charge-band-hint').hidden = true; chargePreview(); });
  $('charge-at').addEventListener('input', function () { chargeAtEdited = true; chargePreview(); });
  $('charge-replug-open').addEventListener('click', function () { showReplug(true); });
  $('charge-replug-close').addEventListener('click', function () { showReplug(false); });
  $('charge-replug').addEventListener('submit', function (e) {
    e.preventDefault();
    if (!/^\d\d:\d\d$/.test($('charge-replug-at').value)) { chargeError('Enter the time you plugged in.'); return; }
    chargeSend('POST', '/api/charge/plugged-in', { plugged_in_at: $('charge-replug-at').value })
      .then(function (ok) { if (ok) showReplug(false); });
  });
  $('charge-cancel').addEventListener('click', function () {
    var withReminder = snap && snap.charge && snap.charge.reminders;
    if (confirm('Cancel this charge' + (withReminder ? ' and delete its reminder' : '') + '?')) chargeSend('DELETE', '/api/charge');
  });
  document.querySelectorAll('.nav-links a, .tabbar a').forEach(function (a) {
    a.addEventListener('click', function () {
      a.parentNode.querySelectorAll('a').forEach(function (x) { x.classList.toggle('active', x === a); });
    });
  });
  window.matchMedia('(max-width: 760px)').addEventListener('change', render);

  tick();
  setInterval(tick, 1000);
  setInterval(render, 60000); // keep "x min ago" and past events current
  setInterval(function () { if (snap) renderCharge(snap.charge); }, 10000); // charging countdown
  connect();

  if ('serviceWorker' in navigator && (location.protocol === 'https:' || location.hostname === 'localhost' || location.hostname === '127.0.0.1')) {
    navigator.serviceWorker.register('/sw.js').catch(function () {});
  }
})();
