# The Android app, as laptops carry it

`mars-link.apk` and `mars-link.apk.version` are the app every laptop serves on its setup network
and pushes to linked phones and tablets (`../daemon/CONTEXT.md`, "Installing the app" and
"Updating the app"). Both are committed, so a laptop without the Android SDK (Judy's) gets the
app by `git pull`; `../install.sh` copies them to `$XDG_DATA_HOME/mars/link/`.

## Making a new one

`build.sh` (only on the laptop with the app's source and the SDK) runs `assembleRelease` in
`${MARS_LINK_APP:-~/dev/mars-link}` with the SDK at `${MARS_LINK_SDK:-~/Android/Sdk}` (not
`ANDROID_HOME`: this laptop's points at `/opt/android-sdk`, whose licences aren't accepted) and
writes the two files here: the APK, and
`versionCode=`, `versionName=`, `sha256=` lines. Commit both together. The release APK is about
6 MB (R8 with narrow keep rules: `@LoadablePlugin` classes and `LinkCore`'s natives).

## The app's identity

- Application id `dev.marsian.link`, label "mars-link". The Gradle `namespace` stays
  `org.kde.kdeconnect_tp`: it names the generated `R` and `BuildConfig` classes that every KDE
  source imports. Kotlin packages stay as they were. Package-keyed spots follow the id
  (`${applicationId}.fileprovider`, `BuildConfig.APPLICATION_ID`, `context.packageName`).
- Phones get the release build only. The debug build is `dev.marsian.link.debug`, signed with
  the KDE debug key in the app's repo, for adb work on a test device; it is never served or
  pushed, and it can't update or be updated by the release build.
- Signed with the mars-link release key, which lives outside every repo:
  `${XDG_CONFIG_HOME:-~/.config}/mars-link/signing/release.jks` (PKCS12, alias `mars-link`,
  EC P-256) and `release.pass` beside it (the store and key password), folder 0700, files 0600.
  Gradle looks there, or in the folder named by the Gradle property `marsLink.signing` or
  `MARS_LINK_SIGNING`; without the key a release build stops with a message, never falling back
  to the debug key. Android only installs an update signed by the same key: losing it means
  every phone reinstalls by hand and pairs again. Back it up.

## Versions

- `versionName` comes from `version.properties` in the app's repo (starts at 0.1.0); bump it by
  hand for changes people notice.
- `versionCode` is the minutes since 2026-01-01 00:00 UTC at the moment the release build is
  configured, so every build is higher than the last, two laptops building minutes apart never
  collide in practice, and an Int holds it for about 4000 years. Debug builds stay at 1.
- The daemon only ever pushes a higher versionCode than the device reports; Android refuses a
  lower one anyway.

## On the phone (`backends/mars/AppUpdates.kt`)

- The app sends its versionCode as `appVersion` in `mars.capabilities` on every link.
- An offer with `app` never goes to Downloads: `AppUpdates` takes it into
  `files/update/<versionCode>-<sha256>.apk` (refused when not newer than the app and any update
  already waiting, or without room for it plus 64 MiB), checks the SHA-256 when it ends, and
  keeps the newest. Leftovers are checked again when the app starts.
- It installs only while the screen is off and no file transfer runs (checked on screen off,
  when an update arrives, and when a transfer ends), so an update never drops a link in use:
  a PackageInstaller session with `USER_ACTION_NOT_REQUIRED`, `INSTALL_REASON_USER` and
  `PACKAGE_SOURCE_OTHER`. The app restarts itself after (`MY_PACKAGE_REPLACED`).
- Android skips the confirm step (12+) only when all hold: "Install unknown apps" is allowed
  for mars-link, the manifest declares `UPDATE_PACKAGES_WITHOUT_USER_ACTION`, the app updates
  itself, and the new APK targets a recent enough SDK (on Android 17 it must target 35 or more;
  the bar rises each year, the app targets 37). Otherwise Android answers
  `STATUS_PENDING_USER_ACTION` and the app posts a silent "Update ready" notification that opens
  the confirm screen; it never opens UI on its own. A declined confirm isn't asked again until
  the app restarts; a failed install drops that APK.
- "Install unknown apps": the last of the pairing flow's asks (after background use) opens
  Settings for it when it isn't allowed, the welcome screen lists it, and Settings shows an
  "Allow updates from the laptop" row until it is.

## Speaker and microphone (`backends/mars/sound/`)

The laptop uses this device's speaker and microphone (`../audio/CONTEXT.md` is the contract).
The app lists `mars.audio.speaker` and `mars.audio.microphone` in `incomingCapabilities` and
`mars.audio.state` in `outgoingCapabilities`, and sends `mars.audio.state` on every change and
when a link opens (`Sound.kt`; one worker thread owns the state).

### Speaker

- `Sound.start` runs one thread on `LinkCore.nextAudio()` (`Speaker.onRecord`). A new `stream`
  id gets a fresh `OpusDecoder`: MediaCodec `audio/opus`, 48 kHz stereo, CSD-0 an OpusHead with
  pre-skip 0, CSD-1 codec delay 0, CSD-2 seek pre-roll 80 ms (LE u64 ns), async callbacks on its
  own thread. The packet's play-at (device ns) rides the codec as `presentationTimeUs`
  (play-at / 1000), so each decoded block comes back with its time. Blocks already over
  (`play-at + length < now`) are dropped when they come out.
- `SpeakerOutput` is the playback thread (priority URGENT_AUDIO). It starts with the first packet and ends after
  3 s with no packet: the track, the decoder and the Wi-Fi lock are released and the state is
  `idle`. `AudioTrack`: USAGE_MEDIA, CONTENT_TYPE_MUSIC, PERFORMANCE_MODE_LOW_LATENCY, 48 kHz,
  stereo, 16-bit, stream mode, no audio focus request. Buffer 960 frames (20 ms), grown by
  240 frames per underrun up to 3840. Writes are 240 frames (5 ms), blocking. AudioTrack, not
  AAudio: the Kotlin side has no AAudio API, and a LOW_LATENCY AudioTrack takes the same fast
  mixer / MMAP path on the devices that have one.
- `SpeakerSync` (pure, unit-tested in `SpeakerSyncTest`) decides what the next written frame is.
  `AudioTrack.getTimestamp()` (frame position + CLOCK_MONOTONIC ns) gives the time the next
  written frame will be heard: `stamp.ns + (written - stamp.frames) / 48000`. The error is that
  minus the play-at of the input sample the resampler would write next (`+` = would be heard
  late). Input blocks sit in a 64k-frame ring, each with an anchor (ring index, play-at).
  - A first block, a starved ring, or a block whose play-at is more than 2 ms off the end of the
    one before (a lost packet, a clock step) sets "realigning": silence is written (error < 0)
    or input is skipped (error > 0) by exactly the error, until |error| < 1 ms. Gaps and quiet
    become silence by placement; late audio is cut, never queued.
  - Three consecutive 5 ms chunks with |error| > 20 ms realign the same way.
  - Otherwise a cubic (Catmull-Rom) resampler consumes `1 + r` input frames per output frame.
    `r` = median of the last 32 chunk errors (160 ms) / 2 s, dead band 0.2 ms, clamped to
    +/- 0.1 %, smoothed 5 % per chunk. A steady hardware-clock difference of 150 ppm settles
    below 1 ms (test).
- `outputLatencyMs` is the time from writing a frame to hearing it (`heard - now`, smoothed
  2 %), sent when it moves by 3 ms or more. It includes the AudioTrack buffer and the HAL
  but not the speaker, the DAC, or a Bluetooth route (a Bluetooth sink's timestamps are not
  trusted).
- `nextAudio` carries no device: the name shown for "playing sound from" is the laptop that last
  linked, last asked for the microphone, or the first linked one.
- On Android 17 (SDK 37) with target 37 a background app's playback is silenced; `speakerMayPlay`
  treats a missing while-in-use as "allow" (below) from SDK 37 up and drops the records until it
  is granted.

### Microphone

- `{"on": true}` (`MicrophoneCapture`): `AudioRecord` VOICE_COMMUNICATION (the device's echo
  canceller and noise suppression apply when the same device plays), 48 kHz mono 16-bit, 20 ms
  reads; a MediaCodec `audio/opus` encoder at 64 kb/s, async output; codec-config buffers are
  skipped; every output buffer is one microphone record, `stream` new per start, `sequence`
  from 0, sent with `LinkCore.sendRecord` (a full lane drops it). `{"on": false}`, the link
  ending, or an error closes both at once.
- An `AudioRecordingCallback` watches this recording: silenced by another app = state `busy`.
- No RECORD_AUDIO = `denied` (the permission is asked in the pairing flow, after notifications;
  the welcome list names it). Opening the app after granting it makes the next request work.

### Getting while-in-use (WIU)

Android gives a foreground service microphone access (11+) and, on 17, background playback only
when the service has while-in-use capability, which comes from being (re)started while an
activity of the app is visible. The service the boot receiver starts has none.

- `SoundAccess.watchActivities` (in `KdeConnect.onCreate`): every activity resume calls
  `BackgroundService.startWhileVisible` (a `startForegroundService` on the running service) and,
  when that worked, sets `hasWhileInUse` (a process-local flag; a new process starts without).
- `BackgroundService.refreshForeground` calls `startForeground` with `connectedDevice`, plus
  `microphone` once `hasWhileInUse` and RECORD_AUDIO are both true. It runs in `onStartCommand`
  and before a capture starts. Never `stopForeground`: the capability lives as long as the
  service record. A `SecurityException` means there was no WIU: the flag is cleared and the
  service stays `connectedDevice`.
- No WIU when the laptop asks (microphone, or speaker audio on SDK 37+): a heads-up notification
  on the `sound` channel, "<laptop> wants to use the microphone" or "<laptop> wants to play
  sound here", with an Allow action (also the tap target) that opens `AllowSoundActivity`, a
  transparent trampoline. Its resume calls `startWhileVisible` and finishes at once. State is
  `allow` meanwhile; when WIU arrives (`Sound.accessChanged`) a waiting microphone request starts
  by itself and a waiting speaker goes back to `idle` so the next record plays. The ask times
  out after 2 minutes and a speaker ask repeats at most every 2 minutes.
- Manifest: `FOREGROUND_SERVICE_MICROPHONE`, `RECORD_AUDIO`, service type
  `connectedDevice|microphone`. A boot-started service never has the microphone type (Android 15
  refuses it from BOOT_COMPLETED).

### While active

- The ongoing notification's text is "Playing sound from <laptop>" or "<laptop> is using the
  microphone" (expanded text keeps the link line). Not shown while a laptop-music media
  notification replaces it.
- `SoundLock`: a `WifiManager` lock held while playing or recording, `WIFI_MODE_FULL_LOW_LATENCY`
  where `isLowLatencyModeSupported`, else `WIFI_MODE_FULL_HIGH_PERF`. Per the framework's docs
  low-latency mode only takes effect while the app is in the foreground with the screen on;
  with the screen off it behaves like a normal lock (not measured here).
- Audio content is never logged.
