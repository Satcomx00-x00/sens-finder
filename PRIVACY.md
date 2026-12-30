# Privacy

Sens Finder has no account and no telemetry. Your measurements, settings and game files never leave your PC.

**The one network connection** is the update check. At startup the app asks GitHub (`api.github.com`) for the latest
release of this project and, if there is a newer one, downloads it from `github.com`. GitHub sees your IP address and
the generic client name `sens-finder`; nothing else about you or your PC is sent. Settings → Updates lets you choose
between automatic installation (the default), being told only, or no check at all.

The project page opens in your browser when you click the button in Settings.

**What it reads on your PC**: game settings files and Steam library manifests, the Logi Options+ database (mouse name),
two Windows mouse settings, and, only while a test or an F7 measurement runs, raw mouse movement. The F7 counter also
receives keyboard events to detect F7; it keeps nothing about other keys.

**What it stores**: your settings, measurements and history in `%APPDATA%\sens-finder`. Backups of game files you chose
to modify are kept there too. `crash.log` is written there if the app stops unexpectedly. Delete the folder to remove
everything.
