# Copy to dashboard.env and fill in what you have. Anything left blank shows sample data.

# Where the server listens. Keep it on localhost; Tailscale exposes it.
DASH_BIND=127.0.0.1:8080
# Your time zone (IANA name). Defaults to the machine's zone.
DASH_TZ=America/Chicago
# Only these Tailscale logins may use the dashboard (comma separated).
DASH_ALLOWED_USERS=



# Calendars: private ICS links.
# Google: Calendar settings > your calendar > "Secret address in iCal format".
# Outlook: Settings > Calendar > Shared calendars > Publish a calendar > ICS link.
CAL_GOOGLE_ICS=https://calendar.google.com/calendar/ical/jcarpio%40gmail.com/private-1c4ee10e3436ef2922630ecabba5deac/basic.ics
CAL_WORK_ICS=https://outlook.office365.com/owa/calendar/983dd4fc791f4f51bf7650847b5ecb5c@dotfoods.com/ee4fc503d1bc4915b03baf0bc7d9529d24035102762642619/calendar.ics

# Plex on this machine. Token: https://support.plex.tv/articles/204059436
PLEX_URL=http://192.168.1.100:32400
PLEX_TOKEN=o4HAkVcdpoHWcqQmtEy7

# Tautulli on this machine. API key: Tautulli > Settings > Web Interface > API.
TAUTULLI_URL=http://192.168.1.100:8181
TAUTULLI_API_KEY=

#Weather: OpenWeatherMap API key: https://home.openweathermap.org/api_keys
WEATHER_ZIP=64083