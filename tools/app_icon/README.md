# The app icon

All programs show one picture: the avatar of the project's own video channel. It
is not in the repository. Put it at `app-icon/source.jpg` (ignored by git,
square, 1024 pixels) and make every size from it, on a Mac:

```bash
uv run --with pillow --with numpy --with scipy python tools/app_icon/make.py
```

| In `app-icon/out/` | Used by |
| --- | --- |
| `android/res/` | the APK (adaptive icon, also the start screen) |
| `android/store-512.png` | shops and download pages |
| `windows/icon.ico` | the game program, the launcher, which is also the setup program |
| `macos/icon.icns` | the game program, the launcher |
| `launcher/*.png` | the launcher's own window |
| `web/*.png` | the website, the web client, the download pages |

**A release build stops without these files.** A developer build goes on with the
old emblem.

**What is changed in the picture.** Nothing is drawn. Up to 40 pixels, on Android
and on a Mac the thin white frame is left out, because the mask would cut it into
pieces; the paint goes on outwards. Windows sizes from 48 pixels show the picture
as it is. Sizes up to 64 pixels are sharpened. Up to 24 pixels, on Windows and on
web pages, only the letters are left: the same shapes with their white border, on
one colour of the picture instead of the watercolour.

```bash
uv run --with pillow --with numpy --with scipy --with pytest pytest tools/app_icon
```
