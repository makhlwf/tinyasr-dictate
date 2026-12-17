#!/usr/bin/env bash
# The microphone, on its own.
#
# This job answers one question and nothing else: when the phone records speech, do the samples
# reach the engine and does the recogniser make words of them? It does no scrolling and no screen
# walking, because a broken walk must never be mistaken for a broken microphone: it puts a model
# in place, sets the language in the settings file, starts a session the way the start button does,
# plays a known clip into the emulator's microphone, and reads what the engine wrote down.
set -uo pipefail

PACKAGE=app.tinyasr.dictate
MODEL=en-es-it-pt
DATA="/data/data/$PACKAGE/files/tinyasr-dictate"
FAILED=()

fail() { echo "FAILED: $*"; FAILED+=("$*"); }

dump() {
  adb shell uiautomator dump "/sdcard/$1.xml" >/dev/null 2>&1
  adb pull "/sdcard/$1.xml" "$1.xml" >/dev/null 2>&1
}

tap_words() {
  local wanted="$1" file="$2" coords
  if coords=$(python3 tools/tap_text.py "$file" "$wanted" 2>/dev/null); then
    echo "tapping $wanted at $coords"
    adb shell input tap $coords
    return 0
  fi
  echo "nothing on screen says '$wanted'"
  return 1
}

echo "=== install"
adb install -r apk/tinyasr-dictate-android-x86_64-release.apk
adb shell pm grant "$PACKAGE" android.permission.RECORD_AUDIO || true
adb shell pm grant "$PACKAGE" android.permission.POST_NOTIFICATIONS || true

echo "=== a model in place and the language set, without touching the screen"
# The app creates its data directory on first run, and root is what lets the model be put there
# without a download over the emulator's slow network and without walking a list of a hundred rows.
adb root >/dev/null 2>&1 || true
sleep 3
adb shell am start -n "$PACKAGE/.MainActivity" >/dev/null
sleep 8
adb shell am force-stop "$PACKAGE"
curl -sSL -o "/tmp/$MODEL.tzf.gz" \
  "https://raw.githubusercontent.com/dkaraush/tinyasr/main/models/$MODEL.tzf.gz"
gunzip -c "/tmp/$MODEL.tzf.gz" > "/tmp/$MODEL.tzf"
ls -l "/tmp/$MODEL.tzf"
adb push "/tmp/$MODEL.tzf" "/data/local/tmp/$MODEL.tzf" >/dev/null
adb shell "mkdir -p $DATA/models"
adb shell "cp /data/local/tmp/$MODEL.tzf $DATA/models/$MODEL.tzf"
# A settings file with one field is valid: the engine fills the rest from its defaults, which is
# what the missing-fields test in the core crate proves.
adb shell "printf '{\"language\":\"$MODEL\"}' > $DATA/settings.json"
adb shell "chown -R \$(stat -c %u:%g /data/data/$PACKAGE) $DATA"
echo "--- what the app will find:"
adb shell "ls -l $DATA $DATA/models; cat $DATA/settings.json"

echo "=== what this emulator has for audio"
# The guest recorded 7.2 seconds of samples that were all zero, which means the emulator's input
# device exists but nothing is connected to it. These lines say which of the two it is: the AVD's
# own audio switches, whether the clip is really playing, and which source pulseaudio calls the
# default.
cat "$HOME"/.android/avd/*.avd/config.ini 2>/dev/null | grep -i audio || echo "no avd config found"
pactl info 2>/dev/null | grep -i default || true
pactl list short sinks 2>/dev/null || true
pactl list sources short 2>/dev/null || true
pactl list sink-inputs short 2>/dev/null || true
ps -p "$(cat /tmp/mic-writer.pid 2>/dev/null)" -o pid,etime,cmd 2>/dev/null || echo "the clip writer is not running"

echo "=== start a session the way the start button does, and speak into the microphone"
adb shell am start -n "$PACKAGE/.MainActivity" >/dev/null
sleep 8
adb logcat -c
dump window-audio
tap_words "Start listening" window-audio.xml || fail "the start button is not on screen"
# The clip is three seconds of speech repeated; nine seconds of recording is enough of it whatever
# moment the recorder picks up.
sleep 9
dump window-audio-listening
tap_words "Stop listening" window-audio-listening.xml || fail "the stop button is not on screen"
sleep 8
adb logcat -d -s tinyasr:* > engine-audio.txt || true
echo "--- the engine log:"; cat engine-audio.txt
dump window-audio-after
adb exec-out screencap -p > screen-audio.png

session=$(grep -o "session: .*" engine-audio.txt | tail -1)
echo "--- the session line: ${session:-none}"
if [ -z "$session" ]; then
  fail "no session line: the engine never finished a session"
else
  samples=$(printf '%s' "$session" | sed -n 's/.* \([0-9]*\) samples.*/\1/p')
  peak=$(printf '%s' "$session" | sed -n 's/.*peak \([0-9.]*\).*/\1/p')
  words=$(printf '%s' "$session" | sed -n 's/.* \([0-9]*\) words/\1/p')
  echo "--- samples ${samples:-?}, peak ${peak:-?}, words ${words:-?}"
  [ "${samples:-0}" -gt 0 ] || fail "the engine was given no samples at all"
  awk "BEGIN { exit !(${peak:-0} > 0.01) }" || fail "every sample the engine was given was silent"
  [ "${words:-0}" -ge 1 ] || fail "the engine recognised no words from a recording of speech"
fi

echo "--- what the screen says was dictated:"
grep -o "Last dictation: [^<\"]*" window-audio-after.xml | head -3 || true
grep -q "Last dictation:" window-audio-after.xml || fail "the screen does not show what was dictated"
if grep -q "gave no audio" window-audio-after.xml; then
  fail "the screen says the microphone gave no audio"
fi

if [ ${#FAILED[@]} -gt 0 ]; then
  echo
  echo "=== what failed"
  printf '  %s\n' "${FAILED[@]}"
  exit 1
fi

echo
echo "=== the microphone works: samples arrived, they were not silence, and words came out"
