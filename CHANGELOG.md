# Changelog

What changed in each release, newest first. The version here is the version the app reports,
which comes from the tag the release was built from.

## 0.3.3 - 18 December 2026

### The language line stops listing four languages at once

With "Follow the language being spoken" switched off, the line still read "Listening language:
English, Espanol, Italiano, Portugues", which is four languages offered where one is in use. Off
now names the one language the model is named after. On says what following does, and between
which languages it switches.

### One background button, not two

"Dictate in the background" and "Stop background dictation" were both on the screen at the same
time, so the same section offered a start and a stop for one thing. Exactly one of them shows now,
whichever is true.

### One sentence about what happened, in the words a phone uses

After a recording the screen could say "Nothing was heard. Press the hotkey and speak." with "The
microphone stopped: error -3" directly under it: two explanations for one failure, one of them
about a hotkey a phone does not have, and the reader left to work out which was true. A phone now
says "Nothing was heard. Tap Start listening and speak.", and when the phone's own side has found
a cause, that cause is the one line on the screen. The cause is a sentence and not an error number:
"The microphone stopped. Start dictation again." The number is still in the log, where someone can
look it up, and no longer read aloud on the screen where nobody can do anything with it.

### Installing over 0.3.2

Signed with the same release key as 0.3.1 and 0.3.2, so it installs over either without
uninstalling anything.

## 0.3.2 - 17 December 2026

### Choose the language, choose the model

There was no way to say which language to listen in, and no way to pick one of the models you
had installed. There is now a Language section: the listening language by name, a button that
opens the whole list with every language named in its own language, and each row saying
whether it is in use, installed but not in use, or not installed yet. Every installed model
also offers "Use this language", so picking a model and picking its language are the same
gesture. A switch follows the language being spoken and switches model when it changes, at the
end of a sentence.

### The download button says what it is doing

It used to stay a live Download button under a row that already said it was downloading.
While a download runs the button now says the percentage and cannot be pressed again, it
becomes "Try again" if the download fails, and it disappears when the model is installed.

### Why the app asks for the accessibility permission

A new section says, in plain words, that Android only lets an app put text into another app's
field through an accessibility service, that this app uses it to type what you dictated and
nothing else, that it does not read the screen and sends nothing anywhere, and that without it
the words go to the clipboard. It says whether the permission is on, and what to do in the
system list. A short "Getting started" list marks the two steps as they are done and goes away
when both are.

### Installing over 0.3.1

0.3.1 was the first release signed with the project's release key, and this one is signed with
the same key, so it installs over 0.3.1 without uninstalling anything. Anyone still on 0.3.0,
which carried a debug key, has to remove it once first.

## 0.3.1 - 17 December 2026

### The download button no longer freezes the app

Tapping a model's Download used to stop the app answering until the download finished, which
on a slow connection meant until you closed it. The download was running on the thread that
draws the window. It now runs on its own, so the window keeps repainting and the row counts
up as the bytes arrive.

The app also watches its own main thread now: if it ever stops answering for more than half a
second it writes "main thread blocked for N ms" to the log, and the emulator run fails on that
line, so this cannot come back unnoticed.

### The phone app is signed with the project's release key

0.3.0 was signed with a debug key that every build invents, which is why it could not be
updated over. This release carries the project's own release key, and the build now reads the
finished APK back and refuses to attach it unless the certificate is the right one.

**You have to uninstall 0.3.0 before installing this, once.** Android will not install an app
whose signing key changed, so removing the old app is the only way across. That deletes the
models it downloaded; they download again from the list.

## 0.3.0 - 17 December 2026

### The interface speaks your language

- The whole interface is translated into 73 languages, and a language menu in the settings
  picks one. English is the source, and Norwegian and Uzbek in Cyrillic use the files for
  `nb` and `uz`.
- Every language is named in its own language in that menu, and a right-to-left name is
  wrapped in isolation characters so a screen reader pronounces it as a name instead of
  running it into the words around it.
- Language downloads say their size in words rather than a number and a code, and language
  codes never reach speech.
- The translations were written with machine assistance. No native speaker has reviewed
  them, so a wrong word is a real possibility. Corrections are welcome.

### The phone

- This is the first release that carries the Android app: one APK for `arm64-v8a`, which is
  what every phone this runs on uses.
- Fixed the download screen leaving its status line behind, where a row said a language was
  installed while the line underneath still said it was downloading. The status now settles
  when the install is known to have finished, not when the row changes.
- R8 and resource shrinking are on for the release build, with the engine's JNI methods kept
  by name, so the app no longer carries the parts of its libraries that nothing reaches.

### Smaller downloads

The release build now optimises for size with the engine held at full speed, and the symbol
table is stripped. Measured on the build runner, against the same build without those
changes:

| file | before | after |
| --- | --- | --- |
| `tinyasr-dictate.exe` | 15,045,632 bytes | 11,641,344 bytes |
| `tinyasr-dictate-windows-x64.zip` | 6,338,755 bytes | 4,864,507 bytes |
| Linux binary | 23,313,160 bytes | 14,057,632 bytes |
| Linux `tar.gz` | 8,177,403 bytes | 5,582,604 bytes |
| Android APK | 15,262,956 bytes | 4,967,644 bytes |

That is 22.6% off the Windows executable, 23.3% off its zip, and 67.5% off the APK.
