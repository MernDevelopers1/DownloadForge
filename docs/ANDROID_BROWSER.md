# Downloading from the Android browser

Open **DownloadForge Test** for the side-by-side Android build. Choose how to
handle notifications at first launch. Select **Browser** in the bottom bar
or tablet rail. Type a web address or search with Google.

## Start a session

* Choose **Add site** to save a shortcut. Only the site origin is stored.
  Use **Edit** to remove your own shortcuts. The default sites stay in place.
* Tap **+** for a new tab or tap the number to switch and close tabs.
  Up to eight tabs are kept in memory. At the limit, shared links use an
  empty tab first, then the active tab. Use Back to return to the prior page.
* Use the bottom controls on a website to go back, go forward, return to the
  start page, find media or view downloads. Home resets the current tab.
  Open a new tab if you want to keep a page available.

## Save a file or media

* Tap a download link, or press and hold a file link or image. Check the host
  and filename before tapping **Download**. The job appears in **Downloads**.
* For one clip, tap the small arrow at the upper right of its player or
  above the audio controls. On supported feeds, a video thumbnail with a
  unique post link can have its own arrow. The browser checks the target
  again when tapped. If the feed changes, wait for the arrow to settle
  and tap the desired clip again.
* Open a video or audio page. Start playback if needed. A floating
  **download arrow** appears near the lower right when the browser detects
  a source or streaming player. Drag the arrow vertically to uncover controls.
  A badge counts multiple direct audio and video sources.
  Use this page-wide arrow or **Find media** when the individual player
  is too small, covered by a dialog or cannot be associated with a post.
* Tap the arrow to review the list. Check the type, host and filename.
  A video height is shown when the player reports one. Choose a direct file
  to review its name, then tap **Download** or **Cancel**.
* For a streaming player, choose **Check page for more** to ask the extractor
  for formats. If the arrow does not appear, tap **Find media** to check
  manually. When the page exposes no sources or player this starts page lookup.
  Cross-origin frames and protected players may expose no usable choices.
* On YouTube, Facebook, TikTok and X, open an individual video or post and
  tap the arrow to see available qualities. A portrait 1080 x 1920 clip is
  listed as **1080p**. Some qualities require a separate audio stream to be
  merged with the video. If the requested quality expires, reopen the post
  and choose an available size.
* Choose **Audio only** for a separate sound file. When TikTok or X provides
  audio inside a video, the M4A option downloads a temporary MP4 and copies
  its AAC track without re-encoding. Allow extra data and space for the clip.
* For Instagram, open the specific Reel or video post in Browser. If Instagram
  provides MP4 versions, tapping the arrow checks the exact post ID and
  shows the available video sizes. **No audio** means Instagram marks that
  source as silent. If no video file is available, the arrow offers
  **Check Instagram post**.
  This checks the original post for formats. A visible arrow alone does not
  guarantee a downloadable file. If access is required, sign in on Instagram
  inside DownloadForge, reopen the post and play it. A sign-in in the separate
  Instagram app does not automatically sign in the embedded browser.
  Press and hold an individual photo to save it.
* For Windows installers, use the site's Windows download button. If you
  paste the Git or ChatGPT download page into Add, choose **Open in browser**
  to select the installer. Windows EXE files cannot be installed on Android.

Only save content you have permission to download. An accessible page does
not guarantee a downloadable file. Some sites require a login, expire their
links, restrict automated requests, use blob URLs or serve protected streams.
The browser does not remove access restrictions or DRM. A long press on a
normal page link can save the page itself. Use **Find media** for a player.

## S21 Ultra previews

[Dark theme](testing/browser/dark.png) | [Light theme](testing/browser/light.png) | [Media button on the test page](testing/browser/media.png)

## Testing on a phone

Use [the Windows toolchain setup](AGENT_HANDOFF.md) and build the native
library and bindings first. For an arm64 phone, run these commands in the
Android directory from Command Prompt with the project environment loaded.

```bat
gradlew.bat -Pandroid.injected.build.abi=arm64-v8a :app:testDebugUnitTest :app:assembleDebug :app:assembleDebugAndroidTest :app:processReleaseMainManifest
set "ADB=%ANDROID_HOME%\platform-tools\adb.exe"
"%ADB%" -d install -r -t app\build\intermediates\apk\debug\app-arm64-v8a-debug.apk
"%ADB%" -d install -r -t app\build\intermediates\apk\androidTest\debug\app-debug-androidTest.apk
"%ADB%" -d shell am instrument -w -e publicNetwork true -e class com.downloadforge.app.ui.BrowserDownloadTest com.downloadforge.app.debug.test/androidx.test.runner.AndroidJUnitRunner
```

Use a fresh, signed-out test profile. Keep the device awake and unlocked.
The network checks use Example.org, W3C video and PDF examples, MDN audio, RFC 9110 and a public Instagram
example. The Git and Microsoft checks inspect the WebView download callback
without saving or running the installers. The PDF and text checks use known
SHA-256 hashes in temporary app cache.
Omit the publicNetwork option to skip live requests. Never capture login
screens, session data or signed URLs in test reports.

### Public media tests in a separate profile

Build with the debug-only property below to isolate the public tests from
the regular app and DownloadForge Test. The APK output directory is shared
with the normal debug build. Rebuild without the property to return to it.

~~~bat
gradlew.bat -PpublicMediaQa=true -Pandroid.injected.build.abi=arm64-v8a :app:assembleDebug :app:assembleDebugAndroidTest
set "ADB=%ANDROID_HOME%\platform-tools\adb.exe"
"%ADB%" -d install -r -t app\build\intermediates\apk\debug\app-arm64-v8a-debug.apk
"%ADB%" -d install -r -t app\build\intermediates\apk\androidTest\debug\app-debug-androidTest.apk
"%ADB%" -d shell am instrument -w -r -e publicNetwork true -e class com.downloadforge.app.ui.PublicMediaButtonTest com.downloadforge.app.debug.publicqa.test/androidx.test.runner.AndroidJUnitRunner
"%ADB%" -d shell am instrument -w -r -e publicNetwork true -e class com.downloadforge.app.ui.VideoSiteTest com.downloadforge.app.debug.publicqa.test/androidx.test.runner.AndroidJUnitRunner
~~~

VideoSiteTest taps the floating arrow and quality picker on fixed public
posts. It downloads into private cache, checks track types, resolution and
sample data, then removes its files. It runs only in the public QA package.
Use `-e maxSide 720` to limit the selected video size or `-e onlyAudio true`
to test just the audio option. Add `-e inline true` on a single visible
video to test its player arrow. Direct files use the download engine. Merged
formats and M4A exports use the background worker and check its history
entry. The test does not check the appearance of Android notifications.

The direct-file checks tap the arrow, review the selection, use a temporary
engine directory and inspect Android media tracks. The Reel fallback checks
stop at the handoff to the original post when Instagram exposes no file.
Report those as handoff checks only. Keep authentication separate from the
public run. Session testing requires explicit owner approval and a normal
debug build with a working web sign-in. The opt-in instrumentation flag
`publicReelsWithSession` applies only to the fixed public Reel examples.
