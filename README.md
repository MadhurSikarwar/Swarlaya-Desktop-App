# Swaralaya for desktop

The [Swaralaya](https://github.com/MadhurSikarwar/Swarlaya-Music) practice studio for Indian classical musicians as an app for Windows, macOS and Linux. It has every page of the website: the Lehra Player, Swar Tuner, Notation Editor, Carnatic suite, Riyaz Games, Your Progress, the **Stem Separator**, **Practise Along** and the **Audio Lab**. It works offline, opens in under a second, and keeps everything on your computer.

## What you get over the website

| | Website | Desktop app |
|---|---|---|
| Lehra Player, tuner, notation, Carnatic, games, progress | ✅ | ✅ the same pages, served from disk (no network, no buffering) |
| Works offline | after a first visit, through the service worker | always, from the first launch |
| Stem Separator + Practise Along | only with the Docker server | ✅ on your own computer (one-click set-up of the AI engine) |
| Audio Lab | on Vercel, files go through cloud storage | ✅ on your own computer, nothing is uploaded |
| Separations kept | 1 hour | a week, and they survive restarts |
| Google sign-in and sync | ✅ | ✅ (same account, same data) |
| Saving exports and recordings | browser downloads | Save dialog, then "Show in folder" |

## Install

Download the installer for your system from [Releases](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases):

* **Windows**: `Swaralaya-Setup-<version>.exe`. Windows SmartScreen may warn that the publisher is unknown, because the app is not code-signed yet. Choose *More info → Run anyway*.
* **macOS**: `Swaralaya-<version>-<arch>.dmg` (arm64 for Apple silicon, x64 for Intel). The app isn't notarised yet, so right-click it and choose *Open* the first time.
* **Linux**: `Swaralaya-<version>-x86_64.AppImage` (make it executable and run it).

Installed apps update themselves from Releases.

### The AI features (Stem Separator, Audio Lab)

These two run Python programs on your computer, which is why nothing you load into them leaves it. Everything else in the app needs nothing extra.

The first time you open either page, it shows a **Set up** button. That creates the app's own Python environment in its data folder and installs what the feature needs: about 350 MB for the Audio Lab and about 1 GB for the Stem Separator, which uses CPU PyTorch. Nothing outside the app's folder is changed. You need **Python 3.10 to 3.13** installed once. The button links to python.org if you don't have it; on Windows, tick *Add python.exe to PATH* while installing.

If a Python on your computer already has the packages, for example because you work on the website, the app uses that directly. You can also point it at one with the `SWARALAYA_PYTHON` environment variable. **Engine → AI engine…** in the menu shows what is set up.

## How it works

```
┌──────────────────────── Electron window (Chromium) ─────────────────────────┐
│  http://localhost/…   the website's own pages, unchanged (web/)             │
│  + /__desktop/…        a thin layer: engine set-up, saved-file toasts, about │
└───────────────┬─────────────────────────────────────────────────────────────┘
                │ protocol.handle('http')  (no TCP server, no port)
┌───────────────▼──────────────── main process ───────────────────────────────┐
│ site.js       routes requests: pages and files (static.js), APIs            │
│ separator.js  /api/separate, job_status, stems …  (the C++ server's API)    │
│               → python engine/separator_job.py → Demucs htdemucs_6s         │
│ audiolab.js   /api/master/… → uvicorn audio_lab.server (started on demand)  │
│ engine.js     finds a Python with the packages, or sets one up (venv + pip) │
└─────────────────────────────────────────────────────────────────────────────┘
```

* **The website isn't copied by hand.** `npm run sync-web` builds the website repo with its own static build (`tools/build-static.mjs`, the same one Vercel runs) into `web/`, and copies its Audio Lab code into `engine/audio_lab/`. `web/SOURCE.json` records the website commit. Nothing in `web/` is edited; everything the app adds lives in `src/` and is put on top at runtime. So a website update is just a sync.
* **The origin is always `http://localhost`**, answered inside the app rather than by a server on a port. That keeps the pages' saved data (riyaz log, favourites, scores, settings) stable from launch to launch. No other program can reach it, and Firebase accepts it for Google sign-in.
* **Speed:** pages, scripts and styles are held in memory after their first read. Recordings stream from disk with byte ranges, and the service worker is switched off because every file is already local. The Python services start only when their page is opened. On a typical laptop the home page is up about 0.7 s after launch.
* **Security:** the pages run sandboxed with context isolation and no Node. The preload script exposes six calls (`src/preload/preload.js`). The microphone is granted only to the app's own pages. Links to other sites open in your browser. API requests from any other origin are refused.

## Development

Needs Node 20+ (24 is what it's built with) and, for the AI features, Python 3.10 to 3.13.

```bash
npm install
npm start                 # run the app (dev mode: DevTools in the View menu)
npm test                  # unit tests (node:test, no Electron needed)
npm run lint
npm run smoke             # launches the real app and checks every page and API
node tests/smoke/separator-e2e.mjs 6stems           # a real separation (needs Demucs)
node tests/smoke/audiolab-e2e.mjs path/to/tabla.wav # set-up + a real Audio Lab job
```

Updating the website inside the app (expects the website checkout at `../webapp`, or pass its path):

```bash
npm run sync-web                     # or: npm run sync-web -- path/to/Swarlaya-Music
npm run smoke
git add web engine && git commit -m "sync website @ <commit>"
```

### Building installers

```bash
npm run dist:win      # release/Swaralaya-Setup-<version>.exe
npm run dist:mac      # on a Mac: .dmg and .zip
npm run dist:linux    # .AppImage
npm run pack          # just the app folder (release/win-unpacked/), from the Electron in node_modules
npm run smoke -- release/win-unpacked/Swaralaya.exe   # smoke-test the packaged app
```

electron-builder downloads its NSIS and rcedit tools from GitHub release assets. On networks that block `release-assets.githubusercontent.com`, build the installers through the Release workflow instead. `npm run pack` still works there, without the exe icon: add `-c.win.signAndEditExecutable=false`.

Pushing a tag such as `v1.0.1` (matching `version` in package.json) makes GitHub Actions build all three, install and test the Windows one, and publish the release (`.github/workflows/release.yml`). Installed apps update themselves from it.

### Layout

```
src/main/       main process (window, routing, separator, audio lab, python engine, menu)
src/preload/    the bridge the pages may use
src/desktop/    what the app adds to the pages (/__desktop/)
web/            the website, generated by npm run sync-web — don't edit
engine/         python: audio_lab/ (synced), separator_job.py, probe.py, requirements
tests/          unit tests; tests/smoke/ drives the real app with Playwright
build/          icon and macOS entitlements for packaging
```

## Why a separate repository

The website repo stays the single source of the pages and the Python services. This repo holds only what makes it an app (about 2,000 lines) plus a generated copy of the site pinned to a website commit. The two can be released on their own schedules, the app ships a known-good snapshot of the site, and a future mobile app can follow the same pattern from the same website.
