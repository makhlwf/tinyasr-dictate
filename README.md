# tinyasr-dictate

Press one key, speak, and the words land in the window you were already typing in.
If nothing there can take text, they go to the clipboard instead.

It runs entirely on your machine on [tinyasr](https://github.com/dkaraush/tinyasr):
no account, no server, no audio leaving the computer. The window is built with
[wxDragon](https://github.com/AllenDang/wxDragon), so every control is a native Win32
control that NVDA and Narrator already know how to read.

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

## Building it

Windows, Rust 1.85 or newer, and the MSVC build tools (wxDragon compiles a vendored
wxWidgets with CMake the first time):

```
cargo build --release
```

GitHub Actions does the same on every push and attaches the built exe to a release
when a `v*` tag is pushed.

## Licence

GPL-3.0-or-later, because tinyasr is. The models come from the tinyasr repository and
carry the same licence.
