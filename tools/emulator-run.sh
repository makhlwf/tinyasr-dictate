#!/usr/bin/env bash
# What the emulator job does, as one script instead of a block of YAML.
#
# The steps used to live in the workflow, where every line ran as its own `sh -c`: no variable
# survived a line break and a multi-line `if` was impossible. That produced two real defects
# (an `fi` arriving in a different shell, and a swipe count guessed for a layout that changed
# under it), so the steps are here where they can be loops and functions with names.
#
# The failures are collected rather than thrown, because the dumps and the log are the evidence
# and they are worth having even when the first check fails.
set -uo pipefail

PACKAGE=app.tinyasr.dictate
FAILED=()

fail() { echo "FAILED: $*"; FAILED+=("$*"); }

# dump <name>: the accessibility tree, which is what TalkBack reads.
dump() {
  adb shell uiautomator dump "/sdcard/$1.xml" >/dev/null 2>&1
  adb pull "/sdcard/$1.xml" "$1.xml" >/dev/null 2>&1
}

shot() { adb exec-out screencap -p > "$1"; }

swipe_down() { adb shell input swipe 160 500 160 150 250; }
swipe_up() { adb shell input swipe 160 200 160 550 250; }

# tap_words <words> <dump>...: tap the control the words belong to, in whichever dump has them.
tap_words() {
  local wanted="$1"
  shift
  local f coords
  for f in "$@"; do
    if coords=$(python3 tools/tap_text.py "$f" "$wanted" 2>/dev/null); then
      echo "tapping $wanted at $coords"
      adb shell input tap $coords
      return 0
    fi
  done
  echo "nothing on screen says '$wanted' (looked in $*)"
  return 1
}

# scroll_until <words> <prefix>: scroll down, dumping each step, until the words are on screen.
#
# The step is a quarter of a screen, not half. A dump only holds what is visible, so a heading one
# line tall falls between two dumps when the page jumps half a screen at a time: "Behaviour" went
# missing at font scale 2.0 exactly that way while the rows under it were found.
scroll_until() {
  local wanted="$1" prefix="$2" i
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24; do
    adb shell input swipe 160 480 160 330 200
    dump "$prefix$i"
    # The app wraps language names in isolate characters, so "English," is written "⁨English⁩,":
    # the bytes for U+2068 and U+2069 are stripped before the search, the same way tap_text does.
    if sed 's/\xe2\x81\xa8//g; s/\xe2\x81\xa9//g' "$prefix$i.xml" 2>/dev/null | grep -q "$wanted"; then
      return 0
    fi
  done
  return 1
}

# walk_page <prefix>: dump every step of the page, top to bottom, until the version line, which is
# the last thing on it. Every control has to be in one of these dumps.
walk_page() {
  local prefix="$1" i
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24; do
    adb shell input swipe 160 480 160 330 200
    dump "$prefix$i"
    if grep -q "Version " "$prefix$i.xml" 2>/dev/null; then
      return 0
    fi
  done
  return 1
}

# service_running: whether the microphone's foreground service is up. The microphone lives in that
# service, so this is how the run tells whether the microphone is open.
service_running() {
  adb shell dumpsys activity services "$PACKAGE" 2>/dev/null | grep -q "DictationService"
}

# scroll_to_top <marker>: back to the top of the page, and prove it by finding the marker there.
#
# A slow swipe moves about a third of a screen, and the model list is a hundred rows long: eight of
# them left the page thousands of pixels from its top, which is how "Back to the main screen" was
# reported missing on a screen that had it. Fast swipes fling the list to its end, and one dump
# then says whether the top is really there.
scroll_to_top() {
  local marker="$1" i
  for i in 1 2 3 4 5 6 7 8; do adb shell input swipe 160 200 160 600 60; done
  sleep 1
  dump top-tmp
  grep -q "$marker" top-tmp.xml 2>/dev/null
}

echo "=== install and start"
adb install -r apk/tinyasr-dictate-android-x86_64-release.apk
adb shell pm grant "$PACKAGE" android.permission.RECORD_AUDIO || true
# Without this the system puts its own notification dialog over the app and the dump captures
# that dialog instead of the app's controls.
adb shell pm grant "$PACKAGE" android.permission.POST_NOTIFICATIONS || true
adb shell am start -n "$PACKAGE/.MainActivity"
sleep 10

echo "=== the main screen, at the font scale phones ship with"
shot screen-top-1x.png
dump window
walk_page scroll || fail "the main screen never reached its last line"
shot screen-bottom-1x.png
python3 tools/check_android_ui.py window.xml scroll*.xml --part=top \
  || fail "the main screen, all of it"

echo "=== the language and model screen"
scroll_to_top "Status:" || fail "the main screen would not scroll back to its top"
dump top
tap_words "Choose the language and model" top.xml || fail "there is no way into the language and model screen"
sleep 2
dump models-page
shot screen-models-1x.png

echo "=== pick English, so the clip the job plays has a model"
tap_words "Choose the language" models-page.xml || fail "the language list has no way in"
sleep 2
dump languages
python3 tools/check_android_ui.py languages.xml --part=languages || fail "the language list"
# The list holds every language and English is below the first screenful: the page is scrolled
# until an English row is on it, and the tap uses the dump that has it.
scroll_until "English," lang || fail "no English row in the language list"
tap_words "English," lang*.xml || fail "English is not in the language list"
sleep 2
# Closing the language list removes a screenful from above the model rows, so the page is put
# back at its top before anything is looked for there.
scroll_to_top "Back to the main screen" || fail "the model list would not scroll back to its top"
dump models-page
# The model rows are below the language section, so the page is scrolled to them. Every step
# keeps its dump: a control only has to be somewhere on the screen, not on one particular one.
scroll_until "Download English" dl || fail "the English model's download button never came on screen"
python3 tools/check_android_ui.py models-page.xml dl*.xml --part=models \
  || fail "the language and model screen"

echo "=== download the English model"
tap_words "Download English" dl*.xml || fail "the English model has no download button"
adb logcat -c
# The model is tens of megabytes; the row and the status line say how far it has got.
sleep 75
dump after-download
shot screen-after-download.png
adb logcat -d -s tinyasr:* > engine-download.txt || true
echo "--- the engine log after the download:"; cat engine-download.txt
grep -q "fetching" engine-download.txt || fail "the download never started: no 'fetching' line in the engine log"
if grep -q "main thread blocked" engine-download.txt; then
  fail "the download blocked the main thread"
fi
python3 tools/check_android_ui.py models-page.xml dl*.xml after-download.xml --part=models --settled \
  || fail "the download did not settle: the row or the status line still says it is downloading"
if grep -q "download failed" after-download.xml; then
  fail "the app reported a failed download in the row itself"
fi

echo "=== one dictation with background dictation off"
scroll_to_top "Back to the main screen" || fail "the model list would not scroll back to its top"
dump models-top
tap_words "Back to the main screen" models-top.xml || fail "no way back to the main screen"
sleep 2
dump main
adb logcat -c
tap_words "Start listening" main.xml || fail "the main screen has no start button"
# The clip is about three seconds long and repeats; this listens for longer than that so the
# session has speech in it whatever moment the recorder picks up.
sleep 9
service_running || fail "the microphone is not open while listening"
dump recording
tap_words "Stop listening" recording.xml || fail "the stop button is not on screen while listening"
sleep 8
adb logcat -d -s tinyasr:* > engine-audio.txt || true
echo "--- the engine log after the recording:"; cat engine-audio.txt
shot screen-after-recording.png
dump after-recording
python3 tools/check_android_ui.py after-recording.xml --part=recording \
  || fail "the main screen after a recording"

# What the session line says is the whole point: the samples the phone recorded reached the
# engine, they were not silence, and words came out of them.
session=$(grep -o "session: .*" engine-audio.txt | tail -1)
echo "--- the session line: ${session:-none}"
if [ -z "$session" ]; then
  fail "no session line in the log: the engine never finished a session"
else
  samples=$(printf '%s' "$session" | sed -n 's/.* \([0-9]*\) samples.*/\1/p')
  peak=$(printf '%s' "$session" | sed -n 's/.*peak \([0-9.]*\).*/\1/p')
  words=$(printf '%s' "$session" | sed -n 's/.* \([0-9]*\) words/\1/p')
  echo "--- samples ${samples:-?}, peak ${peak:-?}, words ${words:-?}"
  [ "${samples:-0}" -gt 0 ] || fail "the engine was given no samples at all"
  awk "BEGIN { exit !(${peak:-0} > 0.01) }" || fail "every sample the engine was given was silent"
  [ "${words:-0}" -ge 1 ] || fail "the engine recognised no words from a recording of speech"
fi

# The microphone has to close when a one-shot dictation ends: an open microphone with nothing
# recording is a light in the status bar and a battery cost for no reason.
sleep 2
if service_running; then
  fail "the microphone stayed open after a one-shot dictation: the service is still running"
fi
echo "--- the microphone closed after the one-shot dictation"
echo "--- the notification it left behind:"
adb shell dumpsys notification --noredact 2>/dev/null | grep -A3 "app.tinyasr.dictate" | head -20 || true

echo "=== background dictation on: the microphone must stay open after the session stops"
# The background section is below the first screenful, and the last dictation's status line pushed
# it further down: a dump of the top of the page does not hold the button, so the page is scrolled
# to it the same way the rest of the page is walked.
scroll_to_top "Status:" || fail "the main screen would not scroll back to its top"
scroll_until "Dictate in the background" bgdl || fail "the background button never came on screen"
tap_words "Dictate in the background" bgdl*.xml || fail "the main screen has no background button"
sleep 3
service_running || fail "background dictation did not open the microphone"
# With the background running, the button that started it is replaced by the one that stops it, so
# the page is read again from its top before the start button is looked for there.
scroll_to_top "Status:" || fail "the main screen would not scroll back to its top"
dump main-background
echo "--- the notification while background dictation runs:"
adb shell dumpsys notification --noredact 2>/dev/null | grep -A6 "app.tinyasr.dictate" | head -24 || true
adb logcat -c
tap_words "Start listening" main-background.xml || fail "the main screen has no start button"
sleep 9
dump recording-background
tap_words "Stop listening" recording-background.xml || fail "the stop button is not on screen while listening"
sleep 8
adb logcat -d -s tinyasr:* > engine-audio-background.txt || true
background_session=$(grep -o "session: .*" engine-audio-background.txt | tail -1)
echo "--- the session line with background dictation: ${background_session:-none}"
if [ -z "$background_session" ]; then
  fail "background dictation never finished a session"
else
  background_words=$(printf '%s' "$background_session" | sed -n 's/.* \([0-9]*\) words/\1/p')
  [ "${background_words:-0}" -ge 1 ] || fail "background dictation recognised no words"
fi
service_running || fail "background dictation closed the microphone when the session stopped"
scroll_until "Stop background dictation" bgstop || fail "the stop background button never came on screen"
tap_words "Stop background dictation" bgstop*.xml \
  || fail "there is no way to stop background dictation"
sleep 3
if service_running; then
  fail "the microphone stayed open after background dictation was stopped"
fi
echo "--- the microphone closed when background dictation was stopped"

echo "=== the log screen has to show what the engine wrote"
scroll_until "Show the log" log || fail "the log button never came on screen"
tap_words "Show the log" log*.xml || fail "the log button could not be tapped"
sleep 2
dump log-after
# The log opens below the button that opened it, so the lines it shows are below the fold.
scroll_until "Read the log again" logafter || fail "the opened log has no way to read it again"
python3 tools/check_android_ui.py log-after.xml logafter*.xml --part=log || fail "the log screen"
# The log itself is a scrollable block of text under that button, and a dump only holds the lines
# that are on the screen: the session line is the newest line in the log, so it is at the end of
# the block and the page is scrolled on to reach it.
scroll_until "session:" logtext || true
if grep -q "The log is empty" log-after.xml logafter*.xml logtext*.xml 2>/dev/null; then
  fail "the log screen showed nothing after the engine had logged a session"
fi
grep -q "session:" log-after.xml logafter*.xml logtext*.xml 2>/dev/null \
  || fail "the log screen does not show the session the engine logged"

echo "=== the same screens at font scale 2.0"
adb shell settings put system font_scale 2.0
adb shell am force-stop "$PACKAGE"
adb shell am start -n "$PACKAGE/.MainActivity"
sleep 8
shot screen-top-2x.png
dump window-2x
walk_page scroll2x || fail "the main screen at font scale 2.0 never reached its last line"
shot screen-bottom-2x.png
python3 tools/check_android_ui.py window-2x.xml scroll2x*.xml --part=top \
  || fail "the main screen at font scale 2.0"
scroll_to_top "Status:" || fail "the main screen would not scroll back to its top at font scale 2.0"
dump top-2x
tap_words "Choose the language and model" top-2x.xml || fail "no way into the language and model screen at font scale 2.0"
sleep 2
dump models-2x
shot screen-models-2x.png
scroll_until "Download" dl2x || fail "no model row came on screen at font scale 2.0"
python3 tools/check_android_ui.py models-2x.xml dl2x*.xml --part=models \
  || fail "the language and model screen at font scale 2.0"
adb shell settings put system font_scale 1.0

echo "=== every switch label stops before its switch, at both font scales"
# The geometry, not just the words: at font scale 1.0 "Type the text into the focused field" ran
# under the switch and was cut off, which the tree's words could not show and the screenshots did.
python3 tools/check_switch_rows.py window.xml scroll*.xml scroll2x*.xml window-2x.xml \
  models-page.xml models-2x.xml languages.xml \
  || fail "a switch sits on top of its label"

if [ ${#FAILED[@]} -gt 0 ]; then
  echo
  echo "=== what failed"
  printf '  %s\n' "${FAILED[@]}"
  exit 1
fi

echo
echo "=== every check passed"
