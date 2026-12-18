# tinyasr-dictate

Press one key, speak, and the words land in the window you were already typing in.
If nothing there can take text, they go to the clipboard instead.

It runs entirely on your machine on [tinyasr](https://github.com/dkaraush/tinyasr):
no account, no server, no audio leaving the computer. The window is built with
[wxDragon](https://github.com/AllenDang/wxDragon), so every control is a native Win32
control that NVDA and Narrator already know how to read.

## Install

Run `tinyasr-dictate-setup.exe` from the releases page. It installs for your user
only, so it needs no administrator, and it can add a shortcut to your Startup folder
so the hotkey is ready as soon as you sign in. Uninstall it from the Start menu like
any other program. The plain `tinyasr-dictate-windows-x64.zip` is there too if you
would rather not install anything.

## What it does

- A global hotkey (default `Ctrl+Alt+Space`) starts listening; pressing it again stops
  and transcribes. It works while another program has focus.
- The transcript is typed into whatever has focus, using the same events a keyboard
  sends, so it works in Notepad, browsers, Word and most edit fields. If Windows
  refuses to type into that window (an elevated program, for instance), the text is
  copied to the clipboard instead and a low tone says so.
- If this window itself has focus there is no field to type into, so the text goes to
  the clipboard.
- Short tones mark start, stop and failure, so you do not need the window in front of
  you or a screen reader announcement to know what happened.
- The status line is a real control, so its text can be re-read at any time.
- Models are installed from inside the app: pick a language, install its model once,
  and it is kept in `%LOCALAPPDATA%\tinyasr-dictate\models`.
- The hotkey is listening from the moment the app starts; there is nothing to switch on.
- Closing the window does not stop the app: it goes to a tray icon and keeps waiting
  for the hotkey. Double-click the tray icon, or use its menu, to bring the window back
  or to quit. Quit also lives in the window, next to Hide.

## Languages

Every model in the tinyasr repository is listed in the app, including Arabic (`ar`),
English (`en-ru-uk`), Persian, French and German, Turkish, Chinese, and the rest. A
model holds one or more languages; the app tells tinyasr which language to decode, so
a multilingual model only pays for the language you chose.

## The OpenAI-compatible server

Turn it on in the window and other programs can use the same models:

```
POST http://127.0.0.1:8765/v1/audio/transcriptions
  file=@speech.wav      (multipart/form-data, or post the WAV bytes as the body)
  language=ar           (optional, defaults to the language chosen in the window)
  response_format=json  (or "text" for a plain text reply)

-> {"text": "..."}
```

`GET /v1/models` and `GET /health` are there too. The server listens on 127.0.0.1
only, so nothing outside this machine can reach it, and it needs no API key. Audio
must be WAV.

## Other platforms

The recogniser lives in a crate of its own, `crates/core`, which has no window system
and no Windows in it: the engine asks for a microphone, the keyboard, the clipboard and
a tone through traits, and each front-end answers. The desktop front-end in this
repository answers with Win32 on Windows, and with wxWidgets plus the platform's own
APIs elsewhere.

Where each platform stands right now:

| | Windows | Linux (X11) | Linux (Wayland) | macOS |
| --- | --- | --- | --- | --- |
| Transcription, live text, file transcription, language following | yes | yes | yes | yes |
| The local OpenAI-compatible server | yes | yes | yes | yes |
| Clipboard | yes | yes | yes | yes |
| Typing into the focused window | yes | yes | no, and the app says so | written, needs Accessibility, not yet run on a Mac |
| Global hotkey | yes | yes | not yet | written, needs Accessibility, not yet run on a Mac |

Wayland deliberately does not let one application type into another or register global
hotkeys, so on Wayland the app transcribes and puts the text on the clipboard and tells
you that the hotkey and typing are unavailable. It does not pretend, and it does not
fail silently.

## Building it

Rust 1.85 or newer, and on Windows the MSVC build tools. wxDragon compiles a vendored
wxWidgets with CMake the first time, which takes a while; on Linux it needs GTK3's
headers, and the microphone needs ALSA's:

```
cargo build --release
```

The engine alone needs none of that:

```
cargo build -p tinyasr-dictate-core
cargo test  -p tinyasr-dictate-core
```

GitHub Actions does two different jobs, on purpose:

- `build.yml` only ships. On a `v*` tag it compiles, packages, signs and attaches the
  Windows, Linux and Android files. No tests run there, so a release is as short as the
  compilers allow.
- `tests.yml` is the gate. It runs the engine tests, type-checks every module on Windows
  and Linux against the real wxDragon, runs the Android unit tests and lint, and boots an
  emulator to install the app and read the accessibility tree it publishes. It runs on
  every pull request, on demand, and nightly, never on a tag, because a tag can only ship
  code that already passed it.
- Two of its jobs run the app rather than reading it. On Windows it launches the built
  window and reads the tree UI Automation publishes, which is the tree NVDA walks, and then
  transcribes a WAV through the app's own server: a runner has no microphone, so that is the
  audio path proven without one. On Linux it reads the window's AT-SPI tree, which is what
  Orca reads. Both run the same checker, so a control that loses its name fails on whichever
  platform did it.

The Android APK in a release is arm64-v8a only. The emulator's x86_64 build exists only
inside the test job and is never attached to a release.

### The macOS build

The repository is public, so GitHub does not charge for the macOS runner and the macOS job
runs on every tag and in every test run. It is unsigned: without an Apple Developer
certificate Gatekeeper refuses it until the user allows it once in System Settings, Privacy
and Security, and the job writes that into `macos-notes.txt` beside the download.

If it ever needs to stop, set the repository variable `BUILD_MACOS` to `false`
(Settings, Secrets and variables, Actions, Variables); the job is skipped, not cancelled,
and Windows, Linux and Android carry on.

## Licence

GPL-3.0-or-later, because tinyasr is. The models come from the tinyasr repository and
carry the same licence.
