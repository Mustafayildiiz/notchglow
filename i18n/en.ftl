# NotchGlow UI strings — English (NF-10)
# Keys must match tr.ftl exactly (checked by an ng-core test).

app-name = NotchGlow
module-failed = The { $module } module was stopped because of an error. Other features keep running.
already-running = NotchGlow is already running.

# Media (M-01..M-05; Figma 04, 08)
media-empty-title = Nothing is playing
media-empty-body = Start music or a video in a player and it shows up here.
media-session-active = Active
media-playing = playing
media-paused = paused
media-unknown-title = Unknown title
media-unknown-player = Player
media-volume = { $value }%
media-volume-none = –
# Lyrics (M-06)
lyrics-source = Lyrics: LRCLIB
lyrics-loading = Looking for lyrics…
lyrics-not-found = No lyrics found for this media
lyrics-not-found-source = Source: open lyrics service (LRCLIB)
lyrics-instrumental = This song is instrumental
lyrics-error-title = The lyrics service didn't respond
lyrics-error-body = Music keeps playing. Trying again automatically in { $secs } s.
lyrics-error-body-manual = Music keeps playing.
lyrics-retry = Try again
lyrics-sync = Sync
lyrics-window-idle-title = Nothing is playing
lyrics-window-idle-body = Lyrics appear here when music starts
# Tray icon menu (T-24)
tray-status = Version { $version } · running
tray-hide = Hide notch
tray-show = Show notch
tray-exit = Exit
tray-appearance = Appearance
update-check = Check for updates
update-checking = Checking…
update-current = Up to date
update-available = New version
update-downloading = Downloading…
update-restart = Restart to update
update-failed = Check failed
update-retry = Retry
update-ready = NotchGlow { $release } is ready
update-notice-button = Restart
theme-liquid-glass = Liquid Glass
theme-material-you = Material You
theme-frosted-glass = Frosted Glass
theme-flat = Flat
theme-high-contrast = High Contrast
tone-dark = Dark
tone-light = Light
shape-notch = Notch
shape-island = Floating island
# Pomodoro (P-01..P-04)
pomodoro-new = New session
pomodoro-focus-length = Focus length
pomodoro-break-length = Short break
pomodoro-count = Sessions
pomodoro-minutes = { $value } min
pomodoro-minutes-empty = — min
pomodoro-start = Start
pomodoro-pause = Pause
pomodoro-resume = Resume
pomodoro-reset = Reset
pomodoro-focus-header = Focus session { $n }/{ $total }
pomodoro-break-header = Break · { $n }/{ $total } done
pomodoro-paused-suffix = · paused
pomodoro-next-break = Next: break { $value } min
pomodoro-next-focus = Next: focus { $value } min
pomodoro-last = Last session
pomodoro-pill-focus = Focus
pomodoro-pill-break = Break
pomodoro-pill-paused = Paused
pomodoro-ask-title = Continue the previous session?
pomodoro-ask-body = “{ $session }” had { $time } left when the app closed.
pomodoro-expired-title = The previous session ran out
pomodoro-expired-body = “{ $session }” ended while the app was closed.
pomodoro-ask-focus = Focus { $n }/{ $total }
pomodoro-ask-break = Break { $n }/{ $total }
pomodoro-discard = Discard
pomodoro-to-break = Start break
pomodoro-to-focus = Start focus
pomodoro-ok = OK
pomodoro-focus-done = Focus done
pomodoro-break-started = Break started · { $value } min
pomodoro-break-done = Break over
pomodoro-focus-started = Focus started · { $value } min
pomodoro-all-done = Sessions done
pomodoro-all-done-body = { $count } focus · { $sum } min total

# Focus mode (F-01..F-06)
focus-name = Focus mode
focus-button-on = Focus on
focus-menu-on = On
focus-toast-on = Focus mode on
focus-toast-off = Focus mode off
