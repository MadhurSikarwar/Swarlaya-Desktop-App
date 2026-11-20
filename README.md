# Swaralaya for desktop

The [Swaralaya](https://github.com/MadhurSikarwar/Swarlaya-Music) practice studio for Indian classical musicians as an app for Windows, macOS and Linux. It includes the **Lehra Player**, **Swar Tuner**, **Notation Editor**, **Carnatic shruti box and talam keeper**, **Riyaz Games** and **Your Progress**.

**Download the installer and run it, and that's all.** Every page, recording, font and library is inside the installer. The app needs no browser, no Python and no internet connection; Google sign-in, which keeps your progress across devices, is the only part that goes online.

## Install

Download the file for your computer from [Releases](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases/latest):

| Your computer | File |
|---|---|
| **Windows 10 / 11** | `Swaralaya-Setup-<version>.exe` |
| Mac with Apple silicon (M1 and later) | `Swaralaya-<version>-arm64.dmg` |
| Mac with Intel | `Swaralaya-<version>-x64.dmg` |
| Linux | `Swaralaya-<version>-x86_64.AppImage` |

* **Windows:** run the setup file. The app isn't code-signed yet, so SmartScreen may say *"Windows protected your PC"*. Choose **More info → Run anyway**. You can pick the install folder, and you get Start-menu and desktop shortcuts.
* **Mac:** open the `.dmg` and drag Swaralaya to Applications. The first time, right-click it and choose **Open**, because it isn't notarised yet.
* **Linux:** `chmod +x Swaralaya-*.AppImage`, then run it.

Installed apps update themselves from Releases: a new version downloads in the background and installs when you close the app.

## What's in it

| | |
|---|---|
| Lehra Player | sarangi, esraj, harmonium and sitar lehras in every taal of the catalogue; live tempo and Sa; tanpura, metronome, laya trainer, taal circle; MP3/WAV export; riyaz recording with an intonation report |
| Swar Tuner | your swar and how many cents off, against your Sa (microphone) |
| Notation Editor | Bhatkhande and Paluskar notation for tabla and vocal compositions; playback; PDF export; share links |
| Carnatic | tanpura and reed shruti box at any kattai; talam keeper for all 35 suladi talas |
| Riyaz Games | Swar Pehchaan (ear training) and Sam Pakdo (laya) |
| Your Progress | riyaz time, streaks, daily goal, game scores; optional Google sign-in to sync them |

The website's AI tools (Stem Separator, Practise Along, Audio Lab) need servers and stay on the website. The desktop app leaves them out entirely.

## How it works

```
┌──────────────────────── Electron window (Chromium) ─────────────────────────┐
│  http://localhost/…   the website's practice pages (web/)                    │
│  + /__desktop/…        a thin layer: saved-file notices, About, updates      │
└───────────────┬─────────────────────────────────────────────────────────────┘
                │ protocol.handle('http')  (no TCP server, no port)
┌───────────────▼──────────────── main process ───────────────────────────────┐
│ site.js    pages and files from disk (static.js); no API                    │
│ menu, downloads (Save dialog), window state, auto-update                    │
└─────────────────────────────────────────────────────────────────────────────┘
```

* **The website isn't copied by hand.** `npm run sync-web` builds the website repo with its own static build into `web/`, then `scripts/desktop-edition.mjs` turns that into the desktop edition. It removes every link, card and menu entry for the AI tools, and points the three libraries the site loads from a CDN at copies in `vendor/`: lamejs for MP3 export, html2pdf for PDF export and driver.js for the tours. Those copies are checked against the same integrity hashes. Every edit must match exactly, so a website change can't leave something half-removed. `web/SOURCE.json` records the website commit.
* **The origin is always `http://localhost`**, answered inside the app rather than by a server on a port. That keeps the pages' saved data (riyaz log, favourites, scores, settings) stable from launch to launch, no other program can reach it, and Firebase accepts it for Google sign-in.
* **Speed:** pages, scripts and styles are held in memory after their first read. Recordings stream from disk with byte ranges, and the service worker is off because every file is already local. The home page is up about 0.6 s after launch.
* **Security:** the pages run sandboxed with context isolation and no Node. The preload exposes three calls. The microphone is granted only to the app's own pages, and links to other sites open in your browser.

## Development

Needs Node 20+ (built with 24).

```bash
npm install
npm start                 # run the app (DevTools in the View menu)
npm test                  # unit tests (node:test, no Electron needed)
npm run lint
npm run smoke             # launches the real app with the internet blocked and checks every page
```

Updating the website inside the app (expects the website checkout at `../webapp`, or pass its path):

```bash
npm run sync-web                     # or: npm run sync-web -- path/to/Swarlaya-Music
npm run smoke
git add web && git commit -m "sync website @ <commit>"
```

Changing a bundled library: edit its version and hash in `scripts/vendor-libs.mjs`, run `node scripts/vendor-libs.mjs`, then `npm run sync-web`.

### Releasing

1. Set `"version"` in `package.json` (say `1.1.1`) and commit.
2. `git tag v1.1.1 && git push origin v1.1.1`

GitHub Actions (`.github/workflows/release.yml`) builds the Windows, macOS and Linux installers. It smoke-tests the packaged Windows app, installs the setup `.exe` silently and tests the installed app, then publishes the release. That takes about 3 minutes, and installed apps update from it.

Local builds: `npm run dist:win` (or `:mac`, `:linux`). `npm run pack` builds just the app folder using the Electron in `node_modules`. On networks that block `release-assets.githubusercontent.com`, electron-builder can't fetch its NSIS tools, so use the Release workflow there.

### Layout

```
src/main/      main process (window, routing, menu, downloads, updates)
src/preload/   the bridge the pages may use
src/desktop/   what the app adds to the pages (/__desktop/)
web/           the website's practice tools, generated by npm run sync-web — don't edit
vendor/        lamejs, html2pdf, driver.js (pinned, hash-checked)
scripts/       sync-web, desktop-edition, vendor-libs
tests/         unit tests; tests/smoke/ drives the real app with Playwright
build/         icon and macOS entitlements for packaging
```

## Why a separate repository

The website repo stays the single source of the pages. This repo holds only what makes them an app, plus a generated copy of the site pinned to a website commit, so the two are released on their own schedules.
