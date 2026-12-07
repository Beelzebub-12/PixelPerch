<div align="center">

<img src="package/content/Assets/logo.png" width="88" alt="PixelPerch's logo">

# PixelPerch

**A Dynamic Island and a glass dock for Windows 11. One small file, written in Rust.**

[![Latest release](https://img.shields.io/github/v/release/Rover1218/PixelPerch)](https://github.com/Rover1218/PixelPerch/releases/latest)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)

### [⬇ Download PixelPerch-Setup.exe](https://github.com/Rover1218/PixelPerch/releases/latest/download/PixelPerch-Setup.exe)

![The island with music playing, and the dock](docs/pictures/desktop.png)

</div>

PixelPerch sits at the top of your screen as a small pill with the time. Point
at it and it opens: music, search, clipboard history, notifications, quick
settings and more. If you like, it also replaces the taskbar with a glass dock.

- **Light.** The download is about 2 MB. It usually takes 15 to 40 MB of memory
  and next to no processor time.
- **Private.** No account and no tracking. What it keeps stays in one folder on
  your PC.
- **Out of the way.** It hides for games and fullscreen videos, and shrinks to
  a thin line over maximised windows.

![The closed island](docs/pictures/closed.png)

## Contents

[Install](#install) · [The island](#the-island) · [The dock](#the-dock) ·
[File preview](#file-preview) · [Updates](#updates) · [Uninstall](#uninstall) ·
[What goes online](#what-goes-online) · [Your data](#your-data) ·
[Questions](#questions) · [Build it yourself](#build-it-yourself) · [Licence](#licence)

## Install

You need Windows 11.

1. Download
   [PixelPerch-Setup.exe](https://github.com/Rover1218/PixelPerch/releases/latest/download/PixelPerch-Setup.exe)
   and open it.
2. Windows may say "Windows protected your PC", because the file isn't signed
   with a paid certificate. Click **More info**, then **Run anyway**.
3. Choose a folder if you want another one, and click **Install**.
4. Windows asks for permission once. Say **Yes** if you want notifications in
   the island. With **No**, everything else still works, and you can allow it
   later in the Notifications tab.

That's all. PixelPerch starts right away, and again each time you sign in. You
can switch that off in Settings.

<img src="docs/pictures/setup.png" width="520" alt="The setup window">

<details>
<summary><b>What is that one permission for?</b></summary>

Windows lets an app read notifications only if the app belongs to a *package*,
and takes a package only if it trusts the certificate that signed it.
PixelPerch carries a tiny package with its own certificate. Adding the
certificate to this PC's "Trusted People" needs an administrator's Yes. The key
behind the certificate signed this one package and was then destroyed, so
nothing else can be signed with it. Uninstalling takes both away again.

</details>

On PCs with **Smart App Control** switched on, Windows may block the setup
altogether, as it does with most small unsigned apps.

## The island

Point at the pill to open it. Right-click PixelPerch's icon near the clock for
Settings. Every tab can be switched on or off there.

| | |
|---|---|
| **Music**: whatever plays on your PC, with a seek bar, volume and, if you like, synced lyrics.<br>![Music](docs/pictures/music.png) | **Search** (Alt+Space): apps, settings and files. With nothing typed, the last 10 things you opened.<br>![Search](docs/pictures/search.png) |
| **AI**: ChatGPT, Claude, Gemini and others, one click away in your browser.<br>![AI](docs/pictures/ai.png) | **Calendar**: the month, and how far away a day is.<br>![Calendar](docs/pictures/calendar.png) |
| **Widgets**: weather, your drives and a timer.<br>![Widgets](docs/pictures/widgets.png) | **Wallpapers**: sections such as Calm, Nature and Space, cut to your screen. "Daily" brings a new one every day.<br>![Wallpapers](docs/pictures/wallpapers.png) |
| **Tools**: screenshots, and files into other formats.<br>![Tools](docs/pictures/tools.png) | **Task Manager**: what your PC is doing, and an ✕ to end an app.<br>![Task Manager](docs/pictures/taskmgr.png) |
| **Clipboard**: what you copied, to paste, pin, search or drag out.<br>![Clipboard](docs/pictures/clipboard.png) | **Notifications**: the same ones as in Windows' notification centre.<br>![Notifications](docs/pictures/notifications.png) |
| **Quick Controls**: volume, brightness, Wi-Fi, Bluetooth, night light and more.<br>![Quick Controls](docs/pictures/controls.png) | **Popups**: volume, brightness, microphone, Caps Lock, Bluetooth devices and new notifications show in the island for a moment. |

*The pictures are drawn by the app itself with made-up content.*

### Keys

| Key | What it does |
|---|---|
| Alt+Space | Search. Enter opens, Ctrl+Enter shows the file's folder, Esc closes |
| Ctrl+Print Screen | Screenshot: drag over an area or click a window; Enter takes the whole screen, Esc nothing |
| Space on a file in Explorer | Preview |
| Win+1 to Win+9 | The dock's apps, while the dock is on |

Search and screenshots can have other keys, or none, in Settings. Alt+Space
normally opens a window's menu; that comes back when you pick another key.

### Convert files

Open the Tools tab and drop files on it, or choose them. The new file goes next
to the original, which is never changed or overwritten.

| From | Into |
| --- | --- |
| Pictures | PNG, JPG, TIFF, BMP, or one PDF of several |
| Sound | MP3, M4A, WAV, FLAC |
| Video | MP4, a smaller MP4, or just the sound |
| PDF | Word, text, a picture of each page |
| Word, RTF, ODT, text | PDF, Word, text, RTF, pictures |
| Excel, ODS, CSV | PDF, Excel, CSV (a file for each sheet) |
| PowerPoint, ODP | PDF, PowerPoint, pictures |

Documents need Microsoft Office or LibreOffice (free) on the PC. Pictures,
sound, video and PDF pages need nothing. Everything happens on your PC. Files
with a password, and videos Windows can't play, can't be converted.

### Quick Controls

A click on a tile switches it. The **›** opens a page inside the island: Wi-Fi
networks, Bluetooth devices, accessibility, projecting and casting. Scroll over
the tiles for the second page. A grey tile means this PC doesn't have that
feature. Energy saver opens Windows Settings, because Windows doesn't let apps
switch it.

## The dock

![The dock](docs/pictures/dock.png)

Off at first. Switch it on in **Settings, Taskbar**, and it takes the place of
Windows' taskbar:

- your pinned apps, running apps, and live previews of their windows
- tray icons, battery, microphone, and a clock if you want one
- unread notifications counted on the apps
- at the bottom, top, left or right, on one screen or all
- hanging from the edge like the island, or floating
- hidden while a window is maximised, always, or never

Drag apps to reorder them. Drop a file on an app to open it there. To get
Windows' own taskbar back, right-click PixelPerch's tray icon. If PixelPerch
ever stops unexpectedly, Windows' taskbar comes back by itself.

## File preview

Select a file in Explorer or on the desktop and press **Space**. The arrow keys
go on to the next file; Space or Esc closes it.

## Updates

PixelPerch looks for a new version here on GitHub every ten minutes. When there
is one, an **Update** button shows in the island. One click puts it in place,
and your settings stay. Nothing is installed without that click, and only
updates signed with this project's own key are accepted.

To look right now: **Settings, Data & about**. To switch it off: **Settings,
General**.

## Uninstall

**Windows Settings, Apps, Installed apps, PixelPerch, Uninstall.** You can keep
your settings and history, or delete them too.

## What goes online

Only this. There is no account and no tracking, and nothing about you or your
files is sent.

| Service | When | What it gets |
|---|---|---|
| GitHub | every ten minutes, with "Look for updates" on | a request for the newest version |
| Open-Meteo | in the Widgets tab, once you typed a place | that place |
| Wallhaven, Picsum, Bing | in the Wallpapers tab, and once a day with "Daily" on | the section you look at |
| LRCLIB | while music plays, with "Synced lyrics" on (off at first) | the song's title and artist |
| Google | only when you pick "Search the web for …" | the words you typed |

As with any website, these services see your internet address.

## Your data

Everything is in the `data` folder next to `pixelperch.exe`. Unless you chose
another folder, that is `%LOCALAPPDATA%\Programs\PixelPerch\data`.

| What | Where |
|---|---|
| Settings | `config.toml` |
| Clipboard history (at most 200 items; pictures at most 200 MB) | `clipboard\` |
| Screenshots, until you delete them | `screenshots\` |
| Wallpapers you picked, and a copy of your own one | `wallpapers\` |
| The last things opened from Search | `search.json` |

Copies from password managers are encrypted, so only your Windows account can
read them. You can also leave them out, in Settings.

## Questions

**I see every notification twice.** Windows still shows its own banner. Turn
off "Show notification banners" in Windows Settings, System, Notifications.

**A song doesn't show up.** The app that plays it must appear in Windows' own
media controls. Browsers, Spotify and most players do.

**Something is wrong.**
[Open an issue](https://github.com/Rover1218/PixelPerch/issues) and say what
you did, what happened, and your Windows version.

## Build it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
git clone https://github.com/Rover1218/PixelPerch
cd PixelPerch
cargo test
cargo build --release
```

`target\release\pixelperch.exe` is the app. Renamed to `PixelPerch-Setup.exe`
it is the setup. How the code is put together and how releases are made is in
[CLAUDE.md](CLAUDE.md), for people as well as for coding agents.

## Licence

[MIT](LICENSE). The logos in `res/brands` belong to their owners and are only
used to point to their services; see
[res/brands/LICENSE.txt](res/brands/LICENSE.txt). PixelPerch has nothing to do
with Microsoft, Apple or any of the services it links to.
