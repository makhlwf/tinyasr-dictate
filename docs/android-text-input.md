# Android text input for tinyasr-dictate

Two questions, one document: how an app can put text into another app, and how a user
reaches dictation in about a second from wherever they are, without opening the app.

Written 18 December 2026 against the current Android documentation. Every claim carries a
marker:

- **[doc]** verified on the page cited in section 8.
- **[judgement]** my reading of the platform, not stated in documentation.
- **[vendor]** a vendor support page or community source, not Google.

Tested device context: Xiaomi Poco X5 Pro, TalkBack, MIUI/HyperOS. Where something is
likely to behave differently there, it says so.

---

## 1. The constraint that shapes every other decision

Before routes, the rule that decides which triggers are even possible. This is the finding
that reframes the whole question, because on Android 14 and later the *trigger* decides
whether the microphone can open at all.

**[doc]** Apps targeting Android 12 (API 31) or higher cannot start a foreground service
while running in the background, except in a short list of cases:
your app transitions from a user-visible state; it can start an activity from the background;
a high-priority FCM message; **the user performs an action on a UI element related to your
app (a bubble, notification, widget or activity)**; an exact alarm the user requested;
**your app is the device's current input method**; geofence or activity-recognition
transitions; boot broadcasts; timezone/time/locale changes; NFC transaction; device owner;
Companion Device Manager with the right permission; **the user turned off battery
optimization for your app**; and **your app holds SYSTEM_ALERT_WINDOW** (and, from target
Android 15, must currently have a visible overlay window).
<https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start>

**[doc]** Separately, from Android 14 (API 34), an app cannot even create a foreground
service that needs a while-in-use permission (microphone, camera, location) while it is in
the background, even if it is exempt from the rule above. It throws a `SecurityException`.
The only exemptions listed are: a system component starts the service; **the service starts
by interacting with app widgets**; **the service starts by interacting with a
notification**; the service starts as a PendingIntent sent from a different, visible app; a
device policy controller in device owner mode; **an app which provides the
VoiceInteractionService**; an app holding the privileged `START_ACTIVITIES_FROM_BACKGROUND`.
Same page.

What that means for this app:

- A dictation session that opens the microphone must be started from something on that list.
  The two user-facing triggers on it are a **widget** and a **notification**.
- An overlay button, a Quick Settings tile, a hardware key, a headset button, a Wear message
  or an automation intent are **not** on the while-in-use list. On Android 14+ they cannot
  open the microphone directly. **[judgement]** They can still work if the tap launches a
  visible activity first and the activity starts the service: the app then has a visible
  activity, which is the ordinary case. That "activity hop" is the workaround, and it costs
  a flash of UI.
- This also explains the current architecture: today the user opens the app and presses
  start, which is a visible activity, so the microphone opens. The moment the trigger moves
  outside the app, the rule starts to matter.

**[doc]** Background activity starts have their own rules, and the exceptions include: a
visible window; the app is the current IME; a PendingIntent sent by the system; the app
holds SYSTEM_ALERT_WINDOW; `START_ACTIVITIES_FROM_BACKGROUND`; being bound by a service
granted permission to start background activities; a launcher or widget interaction.
<https://developer.android.com/guide/components/activities/background-starts>

Practical consequence: if the app holds SYSTEM_ALERT_WINDOW, an overlay tap can legally
launch the activity that then opens the microphone. Without that permission, an
accessibility overlay tap has no listed route to start an activity. **[judgement]**

---

## 2. Insertion: how the text gets into the other app

### 2.1 AccessibilityService + ACTION_SET_TEXT (current implementation)

**[doc]** "Action that sets the text of the node. Performing the action without argument,
using null or empty CharSequence will clear the text. This action will also put the cursor at
the end of text."
<https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo.AccessibilityAction>

- Setup once: enable the service in Settings > Accessibility. Sideloaded apps may first need
  Settings > Apps > the app > More > **Allow restricted settings**. **[doc]**
  <https://support.google.com/android/answer/12623953>
- Cost each time: nothing, once the service is on and the app process is alive.
- TalkBack: both services run at once; TalkBack keeps reading. **[judgement]**
- HyperOS: the service is bound by the system and tends to survive process death, but the
  app's own foreground service and process do not (see 5).
- Play: the Accessibility API is restricted. Non-accessibility-tool apps need a prominent
  in-app disclosure and consent, plus the Play Console declaration; apps that are tools set
  `isAccessibilityTool=true` and answer a different declaration with a demo video. **[doc]**
  <https://support.google.com/googleplay/android-developer/answer/10964491>
- Breaks on: fields that refuse the action (`performAction` returns false), views an app
  marked accessibility-data-sensitive (Android 14+, unless this app is a declared tool),
  and custom-drawn editors with no editable node. **[judgement]**
- Password fields: usually reachable, but from Android 14 an app can mark them sensitive,
  and then a non-tool service is locked out. **[doc]** (see 4)
- Verdict: keep, fix, it is the cheapest route and it is 80% right.

### 2.2 AccessibilityService + ACTION_PASTE

**[doc]** "Action to paste the current clipboard content." Same page as above.

- Pastes at the cursor instead of replacing the field, which is what dictation wants.
- Needs the clipboard write first (writing is unrestricted), and a focused editable node.
- Some fields and apps refuse paste; some password fields block it. **[judgement]**
- Same setup and same Play cost as 2.1.
- Verdict: the better default action for a dictation app, with SET_TEXT as the fallback.

### 2.3 Clipboard

**[doc]** From Android 10: "Unless your app is the default input method editor (IME) or is
the app that currently has focus, your app cannot access clipboard data."
<https://developer.android.com/about/versions/10/privacy/changes>

- Writing works from the background; reading does not, so the app can never verify what it
  put there.
- No permission, no service, no Play cost, works in every app.
- The user does the paste, which for a blind user means finding the field and the Paste item
  in TalkBack's actions menu.
- **[doc]** Android 13+ shows a clipboard preview when text is copied
  <https://developer.android.com/develop/ui/views/touch-and-input/copy-paste>, which is
  visible-only noise for a blind user but confirms to a sighted one.
- Verdict: last resort, and it needs a spoken line, not a toast.

### 2.4 A custom IME (dictation keyboard)

**[doc]** "Only one IME can be enabled at a time." Text goes in through `commitText()` on the
input connection. <https://developer.android.com/develop/ui/views/touch-and-input/creating-input-method>

- Setup once: pick it in Settings > System > Languages & input > On-screen keyboard, or the
  keyboard picker. On MIUI the path is under Additional settings.
- Cost each time: none, and it is already the thing that appears when a field gets focus.
- TalkBack: the keyboard's own view is a normal view tree that TalkBack reads. **[judgement]**
- HyperOS: an IME is a system-bound service and one of the most protected app types on
  MIUI. It is far safer than an overlay. **[judgement]**
- Play: no accessibility declaration. Normal app permissions. **[doc]** (no accessibility
  entry needed)
- Password fields: works, because that is the normal keyboard path.
- Breaks on: apps with their own in-app keyboard that never hand focus to the system IME
  (games, terminals), and it replaces the user's keyboard entirely.
- **[doc]** It is also an explicit exemption for background service starts ("your app is the
  device's current input method"), so a mic session started from the keyboard is legal.
- Verdict: the only non-root route that reaches every real text field, including banking
  apps and password fields. The cost is that it is a switch, not an addition.

### 2.5 ACTION_PROCESS_TEXT

**[doc]** Android 6.0 added a selection action: an activity with an intent filter for
`android.intent.action.PROCESS_TEXT`, `text/plain`; the selected text arrives in
`EXTRA_PROCESS_TEXT`, `EXTRA_PROCESS_TEXT_READONLY` says whether it can be replaced, and the
activity returns replacement text.
<https://medium.com/androiddevelopers/custom-text-selection-actions-with-action-process-text-191f792d2999>
(Android Developers publication; the API is unchanged since.)

- Setup once: none.
- Cost each time: select text, open the selection toolbar, pick the action.
- TalkBack: the selection toolbar is reachable, but selecting text with TalkBack is slow
  work. **[judgement]**
- Play: nothing. No permission, no service, no declaration.
- Breaks on: anything that does not show the standard selection toolbar, and it cannot start
  a dictation into an empty field because there is nothing selected.
- Verdict: cheap and worth having for "dictate over this", not a primary route.

### 2.6 Share intents (ACTION_SEND)

Text goes only to apps that declare themselves share targets, and it lands in their compose
flow, not in the field the user was in. **[doc]** for the action itself:
<https://developer.android.com/reference/android/content/Intent>

- Verdict: an entry point into specific apps, never a general typing route.

### 2.7 A floating overlay as a typing mechanism

**[doc]** `TYPE_APPLICATION_OVERLAY` needs SYSTEM_ALERT_WINDOW and is explicitly **not** a
trusted window, so Android 12+ blocks touches that pass through it. Trusted windows include
`TYPE_ACCESSIBILITY_OVERLAY`, the IME and assistant windows.
<https://developer.android.com/reference/android/view/WindowManager.LayoutParams>

An overlay cannot insert text. It is a place to put a button. The typing still needs 2.1,
2.2 or 2.4. Anything that claims to "type from an overlay" is using one of those underneath.
**[judgement]**

### 2.8 Notification direct reply

**[doc]** The direct reply action lets the user type into the notification and delivers the
text to the app that posted it.
<https://developer.android.com/develop/ui/views/notifications/build-notification>

- It cannot reach another app's field. Useful as a trigger (2.x) and as a way to type into
  the dictation app's own history, not as insertion.

### 2.9 Autofill

**[doc]** An AutofillService "injects data into the views of other apps", but the system
shows the suggestion UI and the user picks a dataset; the service must be enabled in
settings. <https://developer.android.com/guide/topics/text/autofill-services>

- Fills fields with known values, not arbitrary speech, and needs autofill hints. Not a
  dictation route.

### 2.10 ADB and root input injection

- `adb shell input` injects key events as the shell user. It cannot type non-ASCII at all,
  so Arabic through it is impossible. **[vendor]** long-standing and still true:
  <https://stackoverflow.com/questions/14224549/adb-shell-input-unicode-character>
- Root can do the same, and root can also write to `/dev/uinput` to present a virtual
  keyboard, which any app accepts, including password fields and apps that block
  accessibility. **[judgement]**
- Verdict: not shippable. A blind user is not going to plug in a laptop or unlock a
  bootloader.

### 2.11 Shizuku

**[vendor]** Shizuku runs a process with the adb shell UID, started once over wireless
debugging, and has to be started again after every reboot.
<https://shizuku.rikka.app/guide/setup/>

- With it an app can run shell commands, which means it can enable its own accessibility
  service (`settings put secure enabled_accessibility_services`) and skip the settings
  journey.
- Verdict: an optional power-user shortcut for setup, never the primary path.

### 2.12 Bluetooth HID

A device paired as a keyboard types into anything, including password fields. A phone cannot
be its own Bluetooth keyboard, so this is not available to an on-device app. **[judgement]**

---

## 3. Access: how the user reaches dictation

Read section 1 first. Half of these fail on Android 14+ for the same reason, and it is not
obvious from the trigger itself.

### 3.1 Quick Settings tile

**[doc]** A `TileService` with `BIND_QUICK_SETTINGS_TILE`; the tile does not appear until the
user adds it to the panel; the label is limited to 18 characters; `startActivityAndCollapse`
needs a PendingIntent from Android 28; the tile can be shown on the lock screen, so check
`isSecure()` and use `unlockAndRun()` for anything unsafe.
<https://developer.android.com/develop/ui/views/quicksettings-tiles>

- Setup once: pull the shade, edit tiles, drag it in. TalkBack can do this, slowly.
- Cost each time: two swipes and a double-tap.
- TalkBack: tiles are ordinary accessible buttons. **[judgement]**
- HyperOS: MIUI's shade has its own tile layout but accepts app tiles. **[judgement]**
- Play: nothing.
- Mic problem: a tile is not an exemption, so the tap has to open an activity (which then
  starts the mic) or nothing opens the microphone on 14+.
- Verdict: good for a persistent "always in the shade" entry, not a one-second trigger.

### 3.2 Accessibility button, and the floating accessibility button

**[doc]** An accessibility service can request `FLAG_REQUEST_ACCESSIBILITY_BUTTON` and get a
callback from `AccessibilityButtonController` when the user taps the accessibility button.
<https://developer.android.com/guide/topics/ui/accessibility/service>

**[doc]** Android 12+ also offers a floating accessibility button, and the accessibility
shortcut can be assigned per app to the button, the floating button, holding both volume
keys, a two-finger swipe up from the bottom (three-finger with TalkBack), a triple tap, or a
Quick Settings shortcut. <https://support.google.com/accessibility/android/answer/7650693>

- Setup once: assign the shortcut to this app in Settings > Accessibility.
- Cost each time: one tap on a nav-bar button that is always there.
- TalkBack: the button is a normal accessible control; the volume-key shortcut works with
  TalkBack on. **[doc]**
- Mic problem: the callback runs inside the accessibility service, not a visible activity,
  so it lands in the same 14+ problem as the overlay. **[judgement]**
- Verdict: the best one-tap target in the system, if the mic problem is solved with an
  activity hop.

### 3.3 Accessibility shortcut (volume keys and swipe)

Same page. The shortcut toggles the selected accessibility app on or off; it does not send a
"start dictating" command. Using "the service just turned on" as a trigger is possible but
ugly: the next press turns it off, and the user has to reason about state. **[judgement]**
Verdict: use it to enable the service, not to dictate.

### 3.4 An accessibility overlay button (TYPE_ACCESSIBILITY_OVERLAY)

**[doc]** That window type exists so a connected AccessibilityService can overlay content
"for interception of user interactions", and it is a trusted window type, so Android 12's
untrusted-touch blocking does not apply. It needs no SYSTEM_ALERT_WINDOW.
<https://developer.android.com/reference/android/view/WindowManager.LayoutParams>

- Setup once: nothing beyond enabling the service.
- Cost each time: one tap on a button that floats over every app.
- TalkBack: the overlay must be a real view with a content description and must not steal
  accessibility focus; TalkBack can reach it by exploring the screen. **[judgement]**
- HyperOS: overlays from accessibility services are less likely to be blocked than
  SYSTEM_ALERT_WINDOW overlays, but MIUI's own floating ball and its background limits still
  interfere. **[judgement]**
- Mic problem: no listed exemption, and no listed route to start an activity from this
  window type. This is the weak point of the best-looking option.
- Verdict: the right button, with the activity hop or the notification as the actual opener.

### 3.5 SYSTEM_ALERT_WINDOW overlay

- Setup once: "Display over other apps" permission, a scary settings page with a warning.
- Cost each time: one tap.
- **[doc]** Untrusted: touches passing through it are blocked on Android 12+; taps on the
  overlay itself are fine. It is a background-start exemption, and from target Android 15 it
  must be visibly showing to count. It is also a background *activity* start exemption, which
  is exactly what the 14+ microphone rule needs.
- Play: allowed, but the permission is a red flag in review for non-overlay apps.
- Verdict: the pragmatic way to make the button legal on 14+, at the cost of a scarier
  permission and a worse reputation.

### 3.6 Notification action (persistent)

**[doc]** A notification action can start a foreground service, and "the service starts by
interacting with a notification" is an explicit while-in-use exemption. **[doc]**
<https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start>

- Setup once: none, if the app posts a persistent notification (it already does for its
  microphone service).
- Cost each time: pull the shade, find the notification, double-tap the action.
- TalkBack: notification actions are read and actionable. **[judgement]**
- HyperOS: notifications survive; the notification is the thing that keeps the service
  alive in MIUI's eyes. **[judgement]**
- Play: nothing.
- Verdict: the only fully documented way to open the microphone from outside the app on
  Android 14+. Two swipes, so not "under a second", but it always works.

### 3.7 Home screen widget, and lock screen widget

- Setup once: add the widget.
- Cost each time: one double-tap on the home screen, no app launch.
- TalkBack: widgets are navigable with swipe and double-tap. **[judgement]**
- **[doc]** A widget interaction is an exemption both for background service starts and for
  while-in-use microphone services. Same page as 1.
- Lock screen: **[doc]** lock screen widgets arrive for phones in the release after Android
  16 (QPR1), are OEM-dependent, need authentication before launching an activity (or
  `showWhenLocked`), and can be opted out by the app.
  <https://android-developers.googleblog.com/2025/03/widgets-on-lock-screen-faq.html>
  On a Poco running MIUI/HyperOS this is unlikely to exist at all. **[judgement]**
- Verdict: the best home-screen trigger, and one of the two documented ways to open the mic.

### 3.8 App shortcut and long-press menu

**[doc]** Static and dynamic shortcuts appear in the launcher's long-press menu and can point
at an activity or a service. <https://developer.android.com/develop/ui/views/launch/shortcuts>

- Setup once: none.
- Cost each time: long-press the icon, pick "Dictate". TalkBack exposes the shortcuts in the
  long-press menu. **[judgement]**
- Mic problem: it starts an activity, so it is fine.
- Verdict: free, and worth adding for discoverability, but it is slower than the widget.

### 3.9 Selection toolbar and share sheet as entry points

- PROCESS_TEXT (2.5) puts the app in the selection toolbar, which is the one entry point that
  arrives exactly where text already is.
- Share sheet entry (the app as an ACTION_SEND target) is the reverse direction: text comes
  into the app. Useful for "read this aloud" or "rewrite this", not for dictation.

### 3.10 The IME as the entry point

The keyboard is already on screen whenever the user is about to type. A mic key on the
keyboard is the shortest possible path: zero extra taps beyond the one that opened the
keyboard. It is also the only route that needs no overlay, no service, no permission and no
Play declaration. Cost: the user gives up their current keyboard.

### 3.11 Hardware and headset buttons

**[doc]** Media buttons arrive as KeyEvents, handled by a visible activity first, then by an
active MediaSession. <https://developer.android.com/media/legacy/media-buttons>

- A single press on a headset or earbud can start dictation if the app holds an active media
  session, but it then competes with music playback, which is what those buttons are for.
  **[judgement]**
- Volume keys are not available to a normal app; only an accessibility service filtering key
  events can see them (`FLAG_REQUEST_FILTER_KEY_EVENTS`, which requires
  `android:canRequestFilterKeyEvents` in the service config). **[doc]**
  <https://developer.android.com/reference/android/accessibilityservice/AccessibilityServiceInfo>
- Mic problem: a button press is not an exemption. It needs the activity hop.
- Verdict: headset button is a nice power feature, not a default.

### 3.12 Side key, OEM gestures, Quick Tap

- Pixel "Quick tap" (back tap) can launch an app, but it is Pixel-only. **[judgement]**
- MIUI has its own button shortcuts and a floating "quick ball", which is another overlay
  that cannot insert text by itself. **[vendor]**
- Button-remapper apps need accessibility and add a second app the user must trust.
- Verdict: OEM-specific, unverifiable across devices, not a product decision.

### 3.13 Tasker and automation intents

**[vendor]** Tasker's Send Intent action can fire an arbitrary intent at another app.
<https://tasker.joaoapps.com/userguide/en/intents.html>

- Expose one documented intent (`app.tinyasr.dictate.action.DICTATE`) that starts the
  activity. Then Tasker, MacroDroid or a Wear tile can trigger it.
- Play: fine.
- Mic problem: same as any external intent, the activity hop is required.
- Verdict: cheap to add, and it is the hook that makes every other automation possible.

### 3.14 Wear OS

**[doc]** The Data Layer API syncs small data items between a watch and the phone.
<https://developer.android.com/training/wearables/data-layer>

- A watch tile or complication could send "start dictating" to the phone. The phone side is
  still a background start, so the same microphone rule applies.
- Verdict: a real feature for later, not a solution to the access problem.

### 3.15 Default assistant role (VoiceInteractionService)

- **[doc]** "The service starts by an app which provides the VoiceInteractionService" is an
  explicit while-in-use exemption. That is why Google's own voice tools can listen from
  anywhere. Same FGS page as section 1.
- Setup once: the user picks the app as the device's digital assistant app in settings.
- Cost each time: the assistant gesture (swipe from a bottom corner, or long-press home on
  three-button navigation).
- TalkBack: the gesture works, but on Xiaomi the assistant gesture is bound to Xiaomi's own
  assistant on some builds. **[judgement]**
- Cost of taking it: the user loses Google Assistant, which is a large thing to ask.
- Verdict: the most powerful trigger in the system and the most invasive. Worth offering as
  an option, never as the default.

### 3.16 Lock screen realities

Tiles and notifications can appear on the lock screen, but acting on them usually requires
unlocking; widgets need authentication or `showWhenLocked`. Dictation from the lock screen is
therefore mostly a "one tap after unlock" story, not a true lock-screen feature. **[doc]** for
the tile and widget parts.

---

## 4. What Android 14 to 17 changed

- **Android 14**: accessibility data sensitivity. An app can mark a view so only services
  declaring `isAccessibilityTool=true` can read or act on it. **[doc]**
  <https://developer.android.com/blog/posts/enhancing-android-security-stop-malware-from-snooping-on-your-app-data>
- **Android 14+**: sideloaded apps need "Allow restricted settings" before an accessibility
  service can be enabled. **[doc]**
  <https://support.google.com/android/answer/12623953>
- **Android 14+**: the while-in-use foreground service rule in section 1. **[doc]**
- **Android 15**: no accessibility service changes in the all-apps behaviour page.
  **[doc]** <https://developer.android.com/about/versions/15/behavior-changes-all>
- **Android 16**: `announceForAccessibility` and `TYPE_ANNOUNCEMENT` are deprecated; use live
  regions, pane titles and `setError`. **[doc]**
  <https://developer.android.com/about/versions/16/behavior-changes-all>
  The data-sensitivity protection also starts blocking `dispatchGesture` touches from
  non-tool services on sensitive views. **[vendor]**
  <https://mas.owasp.org/MASTG/knowledge/android/MASVS-PLATFORM/MASTG-KNOW-0143/>
- **Android 17**: with Advanced Protection on, AccessibilityService access is restricted to
  apps verified as Accessibility Tools. **[doc]**
  <https://blog.google/security/android-advanced-protection-updates/> and
  <https://developer.android.com/privacy-and-security/advanced-protection-mode>
- **Android 17**: bubbles become a proper windowing mode. **[doc]**
  <https://developer.android.com/develop/ui/views/notifications/bubbles>

The 17 change is the strongest argument for having a second leg that is not accessibility:
a keyboard keeps working for a user who turns Advanced Protection on.

---

## 5. Failure modes that matter on a real phone with TalkBack

- **SET_TEXT replaces.** The field's contents are replaced, cursor at the end. Any
  half-typed message is lost. This is a data-loss bug, not a rough edge.
- **Fields that refuse the action.** `performAction` returns false; there is no exception, so
  an app that does not check the return value thinks it typed.
- **Apps that block accessibility services.** Banking and payment apps commonly check for
  enabled services and refuse or degrade. An IME is not suspicious to them.
- **HyperOS.** **[vendor]** MIUI/HyperOS background limits are non-standard: Autostart
  permission, app locking in recents, battery set to no restrictions, and a "MIUI
  optimization" developer switch that breaks background work.
  <https://dontkillmyapp.com/xiaomi> Brand tools also switch accessibility services off, and
  some banking apps do too. <https://skedit.zendesk.com/hc/en-us/articles/360002987032>
- **Samsung.** **[vendor]** apps not started in three days are put to sleep, battery
  restrictions are on by default, and they can come back after an OS update.
  <https://dontkillmyapp.com/samsung>
- **Target app with its own IME.** If the app draws its own keyboard or never gives focus to
  the system IME, the keyboard route cannot reach it, and SET_TEXT usually finds no editable
  node either. Only key injection (root) works there. **[judgement]**
- **Password fields.** The IME route works. The accessibility route may be refused from
  Android 14, and paste is often blocked.
- **The microphone rule.** Any trigger that is not a widget, a notification, the IME or the
  assistant role needs an activity hop on Android 14+.

---

## 6. Two bugs in the current Android code

1. **`InsertService.insert()` replaces the field.** It calls `ACTION_SET_TEXT` with the
   transcript alone, so anything already in the field is gone. Fix: read `node.text`, append,
   set the combined string; or `ACTION_SET_SELECTION` to the end and `ACTION_PASTE`.
2. **`accessibility_service.xml` asks to filter key events without the capability.**
   `flagRequestFilterKeyEvents` is set but `android:canRequestFilterKeyEvents` is not, and
   **[doc]** "Services that want to set this flag have to declare this capability ... otherwise
   this flag will be ignored." Either add the attribute or drop the flag; today it only makes
   the permission dialog scarier for nothing.

Also worth deciding: the service does not set `isAccessibilityTool`, so Play treats the app
as a non-tool app (prominent disclosure required) and Android 14+ can lock it out of views
marked sensitive. If the app is positioned as an accessibility tool, set it and answer the
tool declaration; if it is a general dictation app, leave it off and add the disclosure.
**[doc]** <https://support.google.com/googleplay/android-developer/answer/9888170>

---

## 7. What I would ship, in order

1. **Fix the accessibility service** (hours). Append instead of replace; fallback chain
   SET_TEXT -> SET_SELECTION+PASTE -> clipboard with a spoken line; check the return value.
2. **Persistent notification with Start/Stop** (hours). The only documented way to open the
   microphone from outside the app on Android 14+. Two swipes, always works.
3. **Home screen widget with one big Dictate button** (a day). The second documented way, and
   the fastest one that needs no overlay permission.
4. **ACTION_PROCESS_TEXT** (a day or two). Zero permissions, works in apps that block
   services, gives "dictate over the selected text".
5. **The dictation IME** (the real project). The only route that reaches every field,
   survives Advanced Protection, and needs no accessibility declaration. Ship it as a full
   keyboard with a prominent voice key, not a mic-only panel.
6. **Floating button, if the first five are not enough** (TYPE_ACCESSIBILITY_OVERLAY for the
   button, plus the activity hop or a SYSTEM_ALERT_WINDOW grant to make the mic legal).
7. **App shortcut and a documented automation intent** (hours). Free discoverability, and the
   hook for Tasker and Wear later.

The combination that beats any single route: **IME for fields, widget for the home screen,
notification for everywhere else, PROCESS_TEXT for fixing selected text, and the
accessibility service as the inserter behind all of them.** Four of those five share one
insertion engine, and three of them are exempt from the microphone rule.

### Revision after section 10 (18 December 2026)

The order above was written before the deeper pass. With the IME dropped by decision, and
with section 10 in hand, the order changes to:

1. Fix the accessibility service (append, fallback chain, check the return).
2. **Warm microphone service.** Start a session from the app or the widget, keep it alive,
   and let every other trigger only signal it. This is what makes a tile, an overlay button,
   a back tap or a Tasker intent legal on Android 14+.
3. Persistent notification with Start, Stop and Restart.
4. Home screen widget with one big Dictate button, cold-start capable.
5. **RecognitionService as the system voice input.** Dictation inside any app that has its
   own microphone button, with no keyboard and no accessibility permission.
6. ACTION_PROCESS_TEXT, with more than one activity.
7. **Autofill dataset that dictates and fills.** Narrow (forms, logins, search) but it works
   where accessibility is blocked.
8. Floating button, back-tap and Button Mapper as the one-gesture layer on top of the warm
   service.
9. App shortcut and a documented automation intent.

The shape is different from the first pass in one important way: the warm service removes
the microphone exemption as the limiting factor, so the trigger choice becomes a usability
question rather than a permissions question.

### Combinations that sound clever and fail

- **Overlay button alone.** Cannot insert text, and on 14+ cannot open the microphone.
- **Quick Settings tile alone.** Two swipes and a permission problem; the widget is strictly
  better.
- **Accessibility shortcut as a dictation trigger.** It toggles the service, so it becomes a
  state puzzle for a blind user.
- **Headset button.** Steals music control and still needs the activity hop.
- **Always-listening wake word.** Battery, privacy, Play scrutiny, and the microphone cannot
  be opened from the background anyway.
- **Shake or flip to dictate.** False positives, sensor drain, same background problem.
- **Bubbles as a button.** They are conversation-shaped, user-enabled, and collapse.
- **Picture-in-picture as a button.** Wrong shape for a control, and it disappears.
- **Taking over the assistant role as the default.** It works and it is the most powerful
  trigger, but it costs the user their assistant; offer it, do not impose it.
- **A second app to remap buttons.** One more thing to trust, and it needs accessibility.

---

## 8. Sources opened

Android platform:
- <https://developer.android.com/guide/topics/ui/accessibility/service>
- <https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo.AccessibilityAction>
- <https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo>
- <https://developer.android.com/reference/android/accessibilityservice/AccessibilityServiceInfo>
- <https://developer.android.com/develop/ui/views/touch-and-input/creating-input-method>
- <https://developer.android.com/develop/ui/views/touch-and-input/copy-paste>
- <https://developer.android.com/about/versions/10/privacy/changes>
- <https://developer.android.com/about/versions/12/behavior-changes-all>
- <https://developer.android.com/about/versions/14/behavior-changes-all>
- <https://developer.android.com/about/versions/14/behavior-changes-14>
- <https://developer.android.com/about/versions/15/behavior-changes-all>
- <https://developer.android.com/about/versions/16/behavior-changes-all>
- <https://developer.android.com/about/versions/16/behavior-changes-16>
- <https://developer.android.com/blog/posts/enhancing-android-security-stop-malware-from-snooping-on-your-app-data>
- <https://developer.android.com/privacy-and-security/advanced-protection-mode>
- <https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start>
- <https://developer.android.com/guide/components/activities/background-starts>
- <https://developer.android.com/develop/ui/views/quicksettings-tiles>
- <https://developer.android.com/develop/ui/views/notifications/build-notification>
- <https://developer.android.com/develop/ui/views/notifications/bubbles>
- <https://developer.android.com/develop/ui/views/launch/shortcuts>
- <https://developer.android.com/develop/ui/views/appwidgets/overview>
- <https://developer.android.com/reference/android/view/WindowManager.LayoutParams>
- <https://developer.android.com/guide/topics/text/autofill-services>
- <https://developer.android.com/media/legacy/media-buttons>
- <https://developer.android.com/training/wearables/data-layer>
- <https://developer.android.com/reference/android/service/voice/VoiceInteractionService>
- <https://developer.android.com/reference/android/content/Intent>
- <https://developer.android.com/tools/adb>

Play and Google help:
- <https://support.google.com/googleplay/android-developer/answer/10964491>
- <https://support.google.com/googleplay/android-developer/answer/9888170>
- <https://support.google.com/googleplay/android-developer/answer/10144311>
- <https://support.google.com/android/answer/12623953>
- <https://support.google.com/accessibility/android/answer/7650693>
- <https://android-developers.googleblog.com/2025/03/widgets-on-lock-screen-faq.html>
- <https://blog.google/security/android-advanced-protection-updates/>

Third party:
- <https://mas.owasp.org/MASTG/knowledge/android/MASVS-PLATFORM/MASTG-KNOW-0143/>
- <https://dontkillmyapp.com/xiaomi>
- <https://dontkillmyapp.com/samsung>
- <https://shizuku.rikka.app/guide/setup/>
- <https://medium.com/androiddevelopers/custom-text-selection-actions-with-action-process-text-191f792d2999>
- <https://stackoverflow.com/questions/14224549/adb-shell-input-unicode-character>
- <https://skedit.zendesk.com/hc/en-us/articles/360002987032>
- <https://tasker.joaoapps.com/userguide/en/intents.html>
- <https://9to5google.com/2025/03/06/android-phone-lockscreen-widgets/>

The app itself:
- <https://github.com/makhlwf/tinyasr-dictate>
- `android/app/src/main/AndroidManifest.xml`
- `android/app/src/main/java/app/tinyasr/dictate/InsertService.kt`
- `android/app/src/main/java/app/tinyasr/dictate/TypingAccess.kt`
- `android/app/src/main/java/app/tinyasr/dictate/Engine.kt`
- `android/app/src/main/res/xml/accessibility_service.xml`

---

## 9. Not verified, and known gaps

- No official page documents the `input` shell command; the ASCII-only limitation comes from
  a long-standing community answer, not from Google.
- MIUI/HyperOS switching accessibility services off after reboots is from vendor support
  pages and community reports, not from Xiaomi documentation.
- Which apps block accessibility services today is my judgement from how the API is abused;
  none were tested.
- Compose and WebView behaviour under ACTION_SET_TEXT is my judgement, not documented.
- The "activity hop" for the microphone on Android 14+ follows from the documented exemption
  list and from how other apps behave, but I have not run it on a device.
- Whether a tap on a SYSTEM_ALERT_WINDOW overlay counts as "interacting with a notification"
  or a "widget" for the while-in-use rule: it does not, on the letter of the document, which
  is why the activity hop is the recommendation rather than the overlay alone.

---

# 10. Deeper cuts (added 18 December 2026)

The documented surface is in sections 2 to 7. This section is the part that is not written
in one place: what the microphone rule actually binds, three routes that need no IME and no
accessibility service, what blind Android users use in practice, and what gets a dictation
session started in one gesture on a Poco X5 Pro.

## 10.1 The warm-service trick: the rule binds the first start, not the session

**[doc]** The while-in-use rule is written about *creating* the service: "it cannot create
the service while the app is in the background", and "you must call
`Context.startForegroundService()` or `Context.bindService()` while your app has a visible
activity". <https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start>

That wording matters more than it looks. Once a microphone foreground service exists, it
keeps running when the app goes to the background, and a running foreground service is what
keeps the app in the state where while-in-use access applies. This app already proves it on
the device: background dictation works after the session was started from the visible app.

**[judgement]** So the exemption list in section 1 governs only the *first* start of a
session. After that, a trigger does not need an exemption at all: it only has to tell the
running service to start capturing. A Quick Settings tile, an accessibility overlay button,
a headset button, a back-tap gesture, a Wear message or a Tasker intent can all start
dictation on Android 14+, as long as a microphone session is already alive.

What that design costs:

- A permanent notification, and a foreground service running all the time. Battery cost of
  an idle microphone service with no active recording is small but not zero. **[judgement]**
- On HyperOS the service is the thing that gets killed, so Autostart, no battery
  restriction, and a recents lock stop being optional (section 5).
- If the service dies, the next trigger cannot restart it from the background; it has to
  come from a widget, a notification, or the app itself. So the persistent notification
  should carry a Restart action, and the widget should be able to start a session cold.
- **[doc]** A microphone service cannot be started from a `BOOT_COMPLETED` receiver on
  target Android 14+, so "start it at boot and forget it" is not available.
  <https://developer.android.com/about/versions/15/changes/foreground-service-types>
- A microphone-type service with no active recording does not show the microphone indicator.
  **[judgement]**, worth verifying on the device, because a permanently lit dot would be a
  privacy problem for a blind user who cannot see it.

This is the single biggest unlock for the "under a second" goal, and it is cheaper to build
than any new trigger.

## 10.2 Getting a visible activity on screen fast enough to be worth it

When a session is cold, the trigger needs a visible activity, and getting one is governed by
the background-activity-launch rules. **[doc]** The exceptions include: the app has a visible
window; it is the current IME; a PendingIntent sent by the system; it holds
SYSTEM_ALERT_WINDOW; `START_ACTIVITIES_FROM_BACKGROUND`; **it is bound by a service granted
permission to start background activities**; a launcher or widget interaction.
<https://developer.android.com/guide/components/activities/background-starts>

That middle clause has a concrete API behind it: **[doc]** `BIND_ALLOW_ACTIVITY_STARTS`, "if
binding from an app that is visible, the bound service is allowed to start an activity from
background". <https://developer.android.com/reference/android/content/Context>

**[judgement]** In practice that means: a launcher widget, a system notification, the app
icon, a share target and PROCESS_TEXT can all put an activity on screen instantly, and a
small transparent activity that starts the session and finishes is the cheap way to convert
any of them into a microphone start. Expect a few hundred milliseconds of nothing plus a
tone; with TalkBack the user hears the tone, not the flash.

The triggers that cannot get an activity on screen without SYSTEM_ALERT_WINDOW are the ones
that live in another app's process: a tile (tile taps that launch an activity are allowed,
because the system starts it), an overlay, a hardware key. **[judgement]**

## 10.3 Becoming the system voice input (RecognitionService), no IME and no accessibility

This is the route that is almost never mentioned, and it is the closest thing to "dictation
everywhere" without shipping a keyboard.

**[doc]** `RecognitionService` is the base class for implementing a speech recognizer: "This
class should be extended only in case you wish to implement a new speech recognizer", it is
declared as a service, and it is stateless.
<https://developer.android.com/reference/android/speech/RecognitionService> The recognition
request itself comes from `RecognizerIntent`.
<https://developer.android.com/reference/android/speech/RecognizerIntent>

**[vendor]** A `RecognitionService` becomes the device's voice input provider when the user
selects it under Settings > System > Language & region > Speech > Voice input, with the ADB
fallback `settings put secure voice_recognition_service <package>/<service>` for ROMs where
the menu is hidden. A user asked an offline recognition project for exactly this in 2026,
with that path and that command, so their engine would serve apps that "use the speech
recognizer API directly without showing the keyboard".
<https://github.com/georgernstgraf/polished-recognition/issues/82>
**[vendor]** A vendor help page confirms the setting exists and that the default provider is
"Speech Recognition & Synthesis" on Android 13+.
<https://www.lang-journal.com/en/feature/android-speech-recognition>

What it buys:

- Any app that has its own microphone button and calls `SpeechRecognizer` runs his engine,
  with no keyboard and no accessibility service: search boxes, note apps, language apps,
  some assistive tools.
- **[vendor]** Keyboards whose voice key uses the system recognizer route to him too. The
  keyboards FUTO documents as working with a third-party offline recogniser are HeliBoard,
  AnySoftKeyboard, Unexpected Keyboard and OpenBoard.
  <https://accessibleandroid.com/app/futo-voice-input/>
- No Play declaration, no restricted-settings step, and it keeps working if accessibility
  services get switched off by HyperOS, which is the failure mode he actually has.

What it does not do:

- It does not insert text itself. The calling app or keyboard inserts the result, so the
  field has to be one where that app offers its own voice input.
- Gboard's microphone does not use the system recognizer; it is tied to Google's own service.
  **[judgement]**
- The setting can be hidden on some OEM builds; the ADB command above sets it anyway.

## 10.4 Autofill as an insertion route: dictate, then fill

**[doc]** An autofill service can return a `FillResponse` that requires authentication:
`FillResponse.Builder().setAuthentication(autofillIds, intentSender, presentation)`. The user
picks the dataset, the authentication activity runs, and when it finishes with
`RESULT_OK` plus `EXTRA_AUTHENTICATION_RESULT` containing the dataset, the views are filled.
<https://developer.android.com/guide/topics/text/autofill-services>

**[judgement]** The authentication screen can be the dictation screen, and the returned
dataset is the transcript. That is an insertion route with no accessibility service and no
IME, and autofill is expected by banking and password apps rather than blocked by them.

Limits, and they are real:

- Autofill only fires on fields the app marks autofillable. Chat boxes usually are not; login
  forms, addresses, search boxes and checkout fields are.
- The user has to choose the dataset from the autofill strip above the keyboard.
- **[doc]** "Autofill services must not use information for purposes other than providing
  suggestions."
- Verdict: a good answer for forms and logins, not for messaging.

## 10.5 Insertion without accessibility, the honest list

PROCESS_TEXT, share targets that land in a compose field, autofill, the clipboard, per-app
intents (`sms_body`, `ACTION_SENDTO`, `ACTION_INSERT`) and, on Android 16+, `AppFunctions`.
That is the whole list. **[judgement]** There is no general text-injection API outside the
accessibility framework and the input method framework.

- **[doc]** `AppFunctions` (Android 16+, experimental) lets an app publish functions that
  agents and assistants can call through `AppFunctionManager`, gated by
  `EXECUTE_APP_FUNCTIONS`. <https://developer.android.com/ai/appfunctions> A "dictate"
  function would let Gemini start a session. Preview only; not shippable as a primary route.
- PROCESS_TEXT variations worth building: several activities, so the selection toolbar shows
  "Dictate" and "Dictate and replace", and one that returns the text unchanged for apps that
  only allow read-only processing.

## 10.6 What blind Android users actually use

**[vendor]** In 2026 the screen readers are doing the gluing. SReader, a new Android screen
reader, added "direct dictation" that finds the dictation button on whatever keyboard is up
and, if it cannot find one, hands off to a voice IME such as Marmalade STT or FUTO Voice
Input. The same thread names Talk Forward, Backtalk and Jieshuo, and notes that Gboard has
the most reliable dictation key.
<https://www.applevis.com/forum/android/sreader-new-screenreader-android>

**[vendor]** FUTO Voice Input is the reference example: fully offline, integrates through
`ACTION_RECOGNIZE_SPEECH` and as a voice IME, and is documented against HeliBoard,
AnySoftKeyboard, Unexpected Keyboard and OpenBoard.
<https://accessibleandroid.com/app/futo-voice-input/>

**[vendor]** Tasker recipes for typing into another app are AutoInput (which drives fields
through an accessibility service) plus AutoVoice for the trigger; the long-standing pattern
is "open the app, focus the field, type" with AutoInput doing the typing.
<https://www.reddit.com/r/tasker/comments/2kebcu/voice_dictation_in_google_keep/>

**[vendor]** Button Mapper remaps a hardware button to an app, shortcut or action, with
advanced features unlocked by ADB or Shizuku. <https://buttonmapper.com/adb>

**[vendor]** Tap, Tap ports the double-tap-on-the-back gesture to Android 7+, with actions
including launching an app, launching a shortcut and running a Tasker task.
<https://github.com/KieronQuinn/TapTap>

**[vendor]** On HyperOS the accessibility leg is the fragile one: users report third-party
accessibility services being switched off repeatedly even with battery optimisation off,
Autostart on and the app locked in recents, and the reported workaround is MacroDroid's
"keep accessibility services active" toggle, which itself needs ADB-granted permissions.
<https://www.reddit.com/r/HyperOS/comments/1urixal/question_hyperos_cn_rom_keeps_disabling/>

Read together, these say something uncomfortable and useful: the community's answer to
"dictate into any app" is a keyboard or a voice IME, glued to the screen reader by a magic
tap. Without a keyboard, his two legs are the accessibility service (which HyperOS keeps
revoking) and the system voice input (which needs the target app to have its own mic
button). That is the real cost of dropping the IME, and it is the reason the warm-service
trick and the system recognizer matter so much.

## 10.7 One gesture on a Poco X5 Pro

Ranked for that device, given everything above:

1. **Home screen widget, one big button.** One double-tap, TalkBack friendly, and it is a
   documented way to open the microphone cold.
2. **Tap, Tap (double-tap the back of the phone).** One gesture from any screen, launches a
   shortcut or a Tasker task. Costs an accessibility permission and a one-time ADB or
   Shizuku step, which is exactly the permission HyperOS revokes. **[vendor]**
3. **Button Mapper on a volume-key long press.** Works anywhere, needs the same one-time ADB
   or Shizuku setup. **[vendor]**
4. **MIUI Quick ball.** MIUI's own floating shortcut ball, which is an overlay that cannot
   type but can hold a shortcut to the app. **[judgement]**, and it is another floating
   thing competing for the same screen.
5. **Quick Settings tile.** Two swipes; fine as a second entry, not as the main one.
6. **The persistent notification.** Always there, always works, never fast.

## 10.8 Sources added in this section

- <https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start>
- <https://developer.android.com/about/versions/15/changes/foreground-service-types>
- <https://developer.android.com/guide/components/activities/background-starts>
- <https://developer.android.com/reference/android/content/Context>
- <https://developer.android.com/reference/android/speech/RecognitionService>
- <https://developer.android.com/reference/android/speech/RecognizerIntent>
- <https://developer.android.com/guide/topics/text/autofill-services>
- <https://developer.android.com/ai/appfunctions>
- <https://github.com/georgernstgraf/polished-recognition/issues/82>
- <https://www.lang-journal.com/en/feature/android-speech-recognition>
- <https://accessibleandroid.com/app/futo-voice-input/>
- <https://www.applevis.com/forum/android/sreader-new-screenreader-android>
- <https://www.reddit.com/r/tasker/comments/2kebcu/voice_dictation_in_google_keep/>
- <https://www.reddit.com/r/HyperOS/comments/1urixal/question_hyperos_cn_rom_keeps_disabling/>
- <https://buttonmapper.com/adb>
- <https://github.com/KieronQuinn/TapTap>

## 10.9 Not verified in this section

- The warm-service behaviour is read off the wording of the rule and off this app's own
  background dictation working; I have not tested a tile or an overlay starting a session on
  an Android 14+ device.
- Whether an idle microphone foreground service shows the microphone indicator: not tested.
- Whether Gboard's microphone can be routed to a third-party recogniser: my judgement that
  it cannot, not documented.
- Which apps call `SpeechRecognizer` in 2026: not surveyed; the route only helps those that
  do.
- The community tools are described from their own pages and one forum thread each; none
  were installed or tested on a Poco.
