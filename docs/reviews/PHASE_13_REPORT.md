# Phase 13 report: design system and UI redesign

Implemented by Claude Code on branch `phase-13-design` (the user asked Claude Code to implement this phase). Plan: `DOCS/DownloadForge_Master_Implementation_Plan.md`, "PHASE 13". Design source: `design/canvas/*.dc.html`, `design/tokens.json`.

| Task | State |
|---|---|
| P13-0 desktop (tokens, generator, Dark/Light/System) | ✅ `b0fc5ee` |
| P13-0 hex grep test | ✅ P13-3 session (`desktopSourcesDefineNoColours`) |
| P13-0 extension and Android wiring | ✅ extension (§8); Android open (session D) |
| P13-1 logo and icons | ✅ `f915945` (§7) |
| P13-2 main window layout | ✅ `440281b` (§7) |
| P13-3 dialogs on the tokens, Dark and Light | ✅ colours, controls, live theme switch, screenshots |
| P13-3 board layouts | ✅ 11 of 11 (§5, §6) |
| P13-3 the plan's other screens | ✅ Download failed, File exists, Refresh address, Delete confirmation, Speed limiter, About, First run; ❌ Antivirus scan window (no engine event, §6) |
| P13-3 menus, accessible names / Tab order, fonts | ✅ §6 (fonts bundled, user decision 2026-11-25) |
| P13-4 browser extension | ✅ `a8a2139` (§8), Chrome check by the user pending |
| P13-5, P13-6, P13-7 (i18n) | open (session D) |

## 1. P13-3: what changed (2026-11-24)

- **One token-driven style sheet.** `AppTheme.cpp` builds the whole app sheet from `ThemeTokens` (`@token` placeholders): dialog = `surface`, text fields = `background`, combos and secondary buttons = `raised`, the dialog's main button = `primary` on `onPrimary`, focus = `primary` border, radius 12 (canvas components). Because every dialog is styled by the app sheet, an open dialog follows a theme switch at once; nothing has to be re-applied per dialog.
- **No per-dialog colours left.** The 12 hard-coded Cyber-Industrial sheets (Add URL, Progress, Complete, Options, Site Manager, Site Grabber, Category, Scheduler label, main-window search, limiter chip, storage banner, drop target) are gone. Widgets opt in with dynamic properties: `accent=true` (one main action per dialog), `dfRole=muted|success|warning|danger|accent` (status text, set at run time with `setThemeRole`), `dfChip`, `dfBanner`, `dfDrop`. `DialogStyle.h` is folded into the sheet and deleted.
- **Painters and models read the current tokens** (`currentThemeColours()`): the job table's status column, the playlist's unavailable rows, and the segment bar (canvas signature: finished = `primary`, in progress = `active`, waiting = `border`).
- **Controls that a style sheet otherwise breaks:** combo and spin-box arrows and the checkbox tick are painted at run time from the token colour (a style sheet cannot tint an image; no SVG plugin or other dependency added). Checkboxes inside tables (Link Picker) use the same indicator. Unchecked boxes use a `muted` outline (the `border` outline was nearly invisible in Dark).
- **Contrast gate widened.** `generate-tokens.py` now also checks every pair the sheet draws (success/warning text on background and surface, muted on raised and backgroundDeep, danger on raised, text on backgroundDeep). One design choice failed it (Light `active` on `selection` = 3.89:1 for the checked limiter chip) and was changed to `text`.
- Fixed on the way: the Site Manager group titles showed "Sites_Servers" (a bare `&` made the space a mnemonic).

## 2. Tests (all in `desktop/tests/test_desktop_units.cpp`)

| Test | Checks |
|---|---|
| `desktopSourcesDefineNoColours` | no hex, `rgb()`/`rgba()`, numeric `QColor` or named Qt colour in `desktop/src` and `desktop/include` outside the generated `ThemeTokens.h` (scans > 40 files) |
| `everyDialogIsDrawnFromTheTokensInLightAndDark` | 11 dialogs (Add URL, Options, Site Manager, Site Grabber, Scheduler, Batch, Link Picker, Power countdown, Progress, Complete, Category via the real slot): rendered background = `surface`, text fields = `background`, exactly one accent button = `primary`; in Light, then again after a live switch to Dark |
| `statusTextRolesUseTheTokenColoursInBothThemes` | every `dfRole` label in Add URL and Progress resolves to its token in both themes; a role set at run time takes effect at once |
| `jobTableStatusColoursComeFromTheTheme` | `DownloadsTableModel::data(ForegroundRole)` for error, complete, downloading, paused, stopped and the error description |
| `segmentBarUsesTheCanvasColoursInBothThemes` | rendered pixels of finished / in-progress / waiting slots |
| `comboArrowsAndTicksArePaintedInTheThemeColour` | arrow and tick images exist, are `muted` / `onPrimary`, and change with the theme |
| `everyStyledDialogShowsDisabledButtonsAsDisabled` (now in Light and Dark), `addDownloadDialogDisabledStartLooksDisabled` (now expects `primary`) | R-11 kept |

**Mutation check** (scratch script; each mutant built and run, then restored and rebuilt):

| # | Mutant | Result |
|---|---|---|
| 1 | a `#1A2B3C` comment in `SchedulerDialog.cpp` | killed (grep test) |
| 2 | dialog background `surface` → `background` | killed |
| 3 | accent button `primary` → `raised` | killed |
| 4 | text field `background` → `raised` | killed |
| 5 | `applyAppTheme` stops updating the current colours | killed (3 tests) |
| 6 | `setThemeRole` without re-polish | killed |
| 7 | `danger` role → `muted` | killed |
| 8 | table "complete" → `active` | killed |
| 9 | segment bar finished/active swapped | killed |
| 10 | drop the `[accent]:disabled` selector | **equivalent**: same specificity, the later `:disabled` rule already wins; selector kept as a guard against reordering |
| 11 | Options OK loses `accent` | killed after a test fix (the test first ignored dialogs without an accent button; it now requires exactly one) |
| 12 | Power countdown loses `accent` | killed |
| 13 | disabled button background = enabled (`raised`) | killed |
| 14 | an unknown role name | killed |
| 15 | arrow painted in `border` | killed |
| 16 | arrow cache file not keyed by colour (theme switch reuses the old one) | killed |
| 17 | tick painted in `primary` (invisible on the fill) | killed |

16 killed, 1 equivalent. (A first run of the script restored files with an older mtime, so make skipped the rebuild; the whole set was re-run after the fix and the numbers above are from that run.)

## 3. Screenshots and canvas comparison

`desktop/build/capture_screenshots` (real `MainWindow`, sandbox folders, live downloads from the local test server, A5.18) now takes every picture in Dark and then in Light: `docs/reviews/media/phase13/<name>_dark.png` / `_light.png`, 16 views × 2 = 32 files. Added views: Site Manager, Category dialog.

| Board | Colours / controls | Layout vs the board |
|---|---|---|
| AddUrl | ✅ tokens, primary Start, focus border | 🟡 grid form; the board has a file card with a "Ready" chip, caps mono labels, a header with ×, and a connections slider |
| Progress | ✅ tokens, segment bar in canvas colours | 🟡 the board has a large %, vertical per-connection bars and three stat cards |
| Complete | ✅ | 🟡 the board leads with "412 MB in 33 s · avg"; "Open file" is the primary action (here "Open") |
| Options | ✅ tabs, groups, fields | 🟡 the board has a sidebar and three Appearance cards (System/Dark/Light); here a combo on the Appearance tab |
| Scheduler | ✅ | 🟡 the board lists queues on the left with a schedule summary per queue |
| LinkPicker | ✅ incl. table checkboxes | 🟡 the board shows a size total and "Download selected" |
| SiteManager | ✅ | 🟡 the board uses "Site logins" wording and a keyring note |
| Power | ✅ (Cancel is the main action, as on the board) | 🟡 the board shows a large 30 s countdown |
| Category, Batch | ✅ | 🟡 caps labels, "Save category", "Add 250 to queue" wording |
| SiteGrabber | ✅ | 🟡 the board is a 4-step wizard with file-type chips |
| ContextMenu, TrayMenu | `QMenu` rule in the sheet | ❌ not captured yet (menus need a harness hook) |

**Open for P13-3** (beyond colours): the board layouts above, menu screenshots, the bundled fonts (Google Sans Flex, Source Code Pro: asset files, to be confirmed with the user before adding), and the accessible-name / Tab-order QtTest the plan's Accept column asks for. Toolbar and tree icons are the old assets (P13-1); the black "Main download queue" icon is hard to see in Dark. The progress-bar percentage uses `text` over the `primary` fill, about 4.1:1 in Light where the fill passes under the label (P13-6 accessibility pass).

## 4. Verification (2026-11-24, tree as committed)

```
cargo fmt --all -- --check                                  ok
cargo clippy --workspace --all-targets -- -D warnings       ok
cargo test --workspace                                      410 passed 0 failed 4 ignored
(cd extension && npm test)                                  110 pass, 0 fail
ctest --test-dir desktop/build                              4/4 (c_abi, packaging_linux, design_tokens, desktop_units)
test_desktop_units                                          84 passed, 0 failed (78 before)
python3 design/generate-tokens.py --check                   ok (contrast pairs 13 → 21)
grep for /run/media, /home/... in crates desktop/src include  nothing
```

No new crate, npm package, Gradle dependency or tool. No engine, FFI or IPC change (`DF_ABI_VERSION` unchanged).

## 5. P13-3 board layouts (2026-11-24, session 2)

User decision 2026-11-24: `phase-13-design` stays unmerged until the board layouts and the new icons land.

| Board | Commit | What matches the board | Differences kept on purpose |
|---|---|---|---|
| Progress | `ac63b04` | file-type badge, name, host; big %; speed and time left; one vertical bar per connection (`ConnectionBarsWidget`: done = primary, in progress = secondary, empty = border); Downloaded / Total cards; live 60 s speed chart (`SpeedChartWidget`); inline per-job limit; Hide \| Cancel (danger) \| Pause | third card is **Status**, not "Resume": the engine reports no resume flag and the phase changes no FFI; "Skip to finished" is a canvas link, not a feature; the "when done" boxes stay as one row |
| Add URL | `6c16cee` | "Add download" header; caps labels (mnemonics kept); file card with badge, name, size · resume, probe status and a Ready / Problem chip; Category \| Queue; Save to + Browse; Cancel \| Download later \| Start download | Save as, Quality and the yt-dlp switch stay (features the board does not show); connections stay a combo (the board has a slider) |
| Complete | `81aa9d2` | done icon; "Download complete" with size, time and average speed (MainWindow times each job from its first DOWNLOADING event in the session); card with name, path and a full bar; Open folder \| Open with... \| Close \| Open file | "Open with..." kept; the bar is one strip, not one per connection |
| Power | `f34b76a` | title, message, countdown ring (border track, secondary arc), full-width "Cancel shutdown" | a secondary "Turn off now" kept; wording per action (sleep, hibernate, exit) |
| Category | `3d2b14a` | "Add category" header, NAME / FILE TYPES / SAVE FOLDER, Cancel \| Save category | — |
| Options | `6910e5e` | "Options" header; sidebar on `backgroundDeep` instead of tabs, a title per page; Appearance with three theme cards whose swatches use each theme's own tokens; a card switches the whole app at once, Cancel restores, Save keeps; Cancel \| Apply \| Save | nine pages (the board shows seven); page contents still use their group boxes (the board uses caps-label sections): follow-up polish |

New style-sheet pieces (all from tokens): cards, caps and value labels, file-type badge, hero number, header/footer rules, danger buttons, status chips, done icon and bar. Contrast pairs 21 → 22 (`warningText` on `raised`, the badge).

**Tests added:** `progressDialogFollowsTheBoardLayout`, `progressWindowFromTheListShowsTheJobsHost` (real path), `connectionBarsFillFromTheBottomInTheCanvasColours`, `speedChartKeepsTheLastMinuteAndUsesTheTheme`, `addUrlDialogFollowsTheBoardLayout` (real probe of the local server, then a refused port), `completeDialogFollowsTheBoardLayout`, `completeDialogAppearsOnCompletion` (now also checks the measured time), `powerCountdownFollowsTheBoardLayout` (ring pixels at full and half time), `categoryDialogFollowsTheBoardLayout` (real slot). Updated: `downloadCompleteDialogOpensAfterItHasClosed` ("Open file").

**Mutations:** Progress 11 killed + 1 equivalent (`[danger]:disabled`, same specificity as the later `:disabled` rule); two survivors first (redownload after completion, time left past a minute) were killed after the test was extended. Add URL 6 killed + 1 equivalent (`unpolish` before `polish`). Complete 7 killed (one first try only broke the build and was redone as a value mutant). Power 4, Category 3 killed. Total this session: 31 killed, 2 equivalent.

**Numbers:** fmt/clippy clean, Rust 410/0/4, extension 110, ctest 4/4, `desktop_units` 92, tokens check ok, path grep empty. Screenshots refreshed in `docs/reviews/media/phase13/`.

**Options test** `optionsDialogFollowsTheBoardLayout`: 7 mutants killed; `desktop_units` 93; screenshot `p13_options_appearance_*.png` added (34 files).

**Left in P13-3:** Scheduler (queue list), Link Picker, Site Manager ("Site logins"), Batch, Site Grabber (4-step wizard); the plan's screens not yet checked (Download failed, File exists, Refresh address, Delete confirmation, Speed limiter, Antivirus scan, About with the build version, First run); menu screenshots; the accessible-name / Tab-order test; bundled fonts (ask first).

## 6. P13-3 finished (2026-11-25, session A)

Commits `8423fd5`, `01d09ac`, `3e52da3`, `a4d2c9c`, `876517e`, `dda2b91`, `9dac921`, `99a9c48` on `phase-13-design`.

### 6.1 Board layouts (the last five)

| Board | Commit | What matches the board | Differences kept on purpose |
|---|---|---|---|
| Scheduler | `8423fd5` | header; queues in a side list on `backgroundDeep` with a schedule summary per queue ("Off", "Daily · 02:00", "Weekdays · 02:00 · 4 files") and a dashed "New queue"; "Start this queue at" + time + repeat preset; day chips Monday first; "Stop at"; one "when the queue finishes" combo; Close \| Apply | "Start now" / "Stop" and FILES AT ONCE / RETRIES kept (real queue controls); the repeat combo is a preset for the chips (Every day, Weekdays, Weekends, Chosen days) |
| Link Picker | `8423fd5` | "Download all links" with "N FOUND ON THIS PAGE"; file-kind chips All / Documents / Archives / Media (+ Programs); one row per link with an extension badge; "N of M selected"; Cancel \| Download selected | no size column or MB total (the browser does not send sizes); extension and regex filters and All / None / Invert kept |
| Site Manager | `01d09ac` | "Site logins"; side list (address in mono, user name); SITE ADDRESS / USER NAME / PASSWORD; keyring note; Remove (danger) \| Close \| Save | the FFI cannot list logins, so the dialog keeps a desktop index (QSettings `siteLogins/users`: address and user name, never a password); sites saved before this change appear once saved again. Custom headers and plain-HTTP Basic kept |
| Batch | `01d09ac` | "Batch download"; ADDRESS WITH WILDCARD with the help line; preview card with the count ("250 files", success); QUEUE \| SAVE TO; Cancel \| "Add 250 to queue" / "Download 250 files" | the help line's wildcard samples are mono but not accent-coloured (rich text would not follow a theme switch) |
| Site Grabber | `01d09ac` | "Site grabber" with step bars and "STEP n OF 3"; step 1 "What should we collect?" (START PAGE, LINK DEPTH slider + value, file-type boxes, Custom..., Stay on this site only) | 3 steps, not 4: step 2 holds the limits and filters (include, exclude, max pages/files, delay, robots.txt), step 3 scans; the file choice that follows is the Link Picker |

### 6.2 The plan's other screens

| Screen | Commit | Entry point | Notes |
|---|---|---|---|
| Download failed | `3e52da3` | the watched job's progress window hands over to it on an ERROR event (like Download complete) | warning tile, saved progress, mono error card, Close \| Refresh address \| Retry now; queue downloads still report only in the list and the tray |
| File already exists | `3e52da3` | Add URL under the "ask" policy | Overwrite (danger) \| Cancel \| Keep both (= the numbered copy) |
| Refresh address | `3e52da3` | right-click > Refresh address | NEW ADDRESS field; "Refresh and resume" restarts the job after a successful refresh; instead of the board's green "same file and size" line a muted note says the engine checks this (the check happens on the click) |
| Delete confirmation | `3e52da3` | Delete key / menu / toolbar | "Delete N downloads?", "Also delete the files" (finished files leave the disk only when ticked; unfinished data always goes), Cancel \| Delete (filled danger: `dangerText` with `background` text, new contrast pair) |
| Speed limiter | `a4d2c9c` | the status-bar chip and the tray | caps header, Off / 1 / 2 / 5 MB/s with the KB/s value in the shortcut column, check on the limit in force, Custom... with its value. The old 50–500 KB/s presets are gone (Custom covers them) |
| About | `a4d2c9c` | Help > About | the real version (`df_version()`) and `df_abi_version()` instead of `[VERSION]`; the update check answers in a note |
| First run | `a4d2c9c` | `main.cpp`, once (QSettings `ui/firstRunDone`) | folder (Change...), browser (informative: the extension is installed from the browser), start at sign-in, theme preview; Skip saves nothing |
| Antivirus scan | — | — | ❌ **not built**: the engine runs the scanner inside its post-download hooks and reports no scan progress, so a progress window needs an engine/FFI event, which Phase 13 does not change. The Options > Downloads page holds the scanner settings |

Menus (`a4d2c9c`): the right-click menu follows the board order and gains Pause / Resume (wired to the window); only working shortcut hints are shown (Enter = Properties, Del = Delete). The tray menu has a header with the live speed and active count, then the board's actions and "Speed limit: <current>". **Kept:** Delete and Exit are not red (a `QMenu` style sheet cannot colour one item).

### 6.3 Options pages, accessibility, fonts

- **Options without group boxes** (`876517e`): every page is caps-labelled fields (buddies, mnemonics kept) and plain checkboxes; paired fields and the limiter card on Connection; category folders and sounds as named rows / cards; Site logins lists the saved sites and has a dashed "Open site manager". The sound rows have no play button (the board's ▶; no preview feature).
- **Accessible names and Tab order** (`dda2b91`): `everyDialogHasAccessibleNamesAndATabOrder` checks 15 dialogs (each Options page, both grabber steps, Category through its slot): every Tab stop has a `QAccessible` name, Tab reaches each stop exactly once, the footer comes after the body; an exclusive button group is one stop (Qt's radio pattern, arrows inside). Found and fixed: the Scheduler queue list had no name, the Link Picker table kept Tab in its cells, the Options theme cards took a stop each (now one group).
- **Fonts** (`9dac921`, user decision 2026-11-25): Google Sans Flex and Source Code Pro, unmodified variable TTFs from `google/fonts` with their OFL texts, in `assets/fonts` and the Qt resources; `applyAppTheme` loads them once and makes Google Sans Flex the app font. **Size: 4.1 MB together** (Google Sans Flex alone is 3.9 MB; the question estimated 1–2 MB). NOTICES.md §6.

### 6.4 Tests and mutations

17 tests added (`desktop_units` 93 → 110): `schedulerDialogFollowsTheBoardLayout`, `linkPickerFollowsTheBoardLayout`, `siteManagerFollowsTheBoardLayout`, `batchDialogFollowsTheBoardLayout`, `siteGrabberFollowsTheBoardLayout`, `deleteConfirmationFollowsTheBoard`, `fileExistsDialogFollowsTheBoard`, `refreshAddressDialogRefreshesAndResumes` and `downloadFailedDialogReplacesTheProgressWindow` (real paused jobs from the local test server finish after the refresh / the retry), `aboutDialogShowsTheRealVersion`, `helpAboutOpensTheAboutDialog`, `firstRunDialogFollowsTheBoardAndRunsOnce`, `speedLimiterAndTrayMenusFollowTheBoards`, `downloadContextMenuFollowsTheBoard`, `optionsPagesUseCapsLabelsNotGroupBoxes`, `everyDialogHasAccessibleNamesAndATabOrder`, `bundledFontsAreLoadedAndUsed`. Adapted: the Scheduler round trip (side list, day chips, when-done combo), the Link Picker filter test (new summary wording). Each test was seen failing against the old code first.

**Mutations** (scratch script, separate build directory, restored files touched so make rebuilds them; a mutant that only breaks the build does not count): **101 killed**. Scheduler 10, Link Picker 9, Site Manager 9, Batch / Site Grabber / dashed button 18, message screens 16, About / First run / menus 20, Options pages 6, accessibility 9, fonts 4. Not counted: 5 mutants that only broke the build (my concurrent edits, re-run), one survivor (Batch: Cancel moved out of the footer passed the position check; the test now also checks the footer and the re-run killed it), one mutant equivalent for the accessibility test (a day chip without an accessible name is still named by its letter; the board test kills it).

**Seen on the way (not changed):** pausing a 512 KiB test download right before its end left the engine job not idle (`INVALID_STATE` on resume, refresh refused) while the desktop had shown Paused; the tests now use a 4 MiB transfer. Probably the pause landing during assembly; worth a look in an engine phase.

### 6.5 Screenshots

`capture_screenshots` now also takes Refresh address, Download failed, Delete confirmation and the right-click menu through their real slots (Download failed from a connection-reset event for a paused job), File exists, About, First run, the speed-limit and tray menus and three more Options pages: 29 views × Dark/Light = 58 files in `docs/reviews/media/phase13/`. Compared with the boards; the review fixed a greyed, cut-off tray header, "1 files", the Link Picker's missing inset and Fusion-grey scroll bars (`99a9c48`). The logo in About, First run and the tray is still the old asset (P13-1, session B).

### 6.6 Verification (2026-11-25, tree as committed)

```
cargo fmt --all -- --check                                  ok
cargo clippy --workspace --all-targets -- -D warnings       ok
cargo test --workspace                                      410 passed 0 failed 4 ignored
(cd extension && npm test)                                  110 pass, 0 fail
ctest --test-dir desktop/build                              4/4 (c_abi, packaging_linux, design_tokens, desktop_units)
test_desktop_units                                          110 passed, 0 failed (93 before; 3 runs in a row)
python3 design/generate-tokens.py --check                   ok (contrast pairs 22 -> 23)
grep for /run/media, /home/... in crates desktop/src include  nothing
```

No new crate, npm package, Gradle dependency or tool; one approved asset (the two fonts). No engine, FFI or IPC change (`DF_ABI_VERSION` 13).

**Next: session B** (P13-1 logo and icons, ask about the icon tool first; P13-2 main window), then ask to merge into `main`.

## 7. P13-1 and P13-2 (2026-11-25, session B)

### 7.1 P13-1 logo and icons (`f915945`)

User decision 2026-11-25: an in-house Qt generator. `desktop/tools/icon_generator` (QtGui only, not linked into the app) reads `design/canvas/logo.svg` and `design/icons/*.svg` through Qt's SVG image plugin (qt6-svg-plugins, already installed; no new package) and writes every file; the outputs are committed, so CI and Windows need nothing new.

| Output | From |
|---|---|
| `assets/branding/app-logo.png` (1024), `app-logo.svg` (master without the C2PA metadata) | the master |
| `assets/branding/hicolor/<N>x<N>/downloadforge.png`, 16–512 | the master; 16 and 24 px use a variant without the "DF" group (board "Logo": the letters drop out) |
| `assets/branding/app-logo.ico`, 16–256 (PNG entries, written by the tool) | as above |
| `extension/icons/icon{16,32,48,128}.png`, `assets/extension-icons/` | as above |
| Android `mipmap-*/ic_launcher.png`, `ic_launcher_foreground/background.png`, `mipmap-anydpi-v26/ic_launcher.xml`; manifest `@mipmap/ic_launcher` (was a system drawable) | the master split into the tile and the mark (inside the 66 % safe zone) |
| `assets/branding/tray-{idle,downloading,paused}.png` | board "BrandIcons": grey arrow, `active` arrow, amber bars |
| `assets/icons/*.png` (27 white masks, 48 px) | `design/icons/*.svg`: toolbar, tree, footer, empty state; paths from the Desktop / DesktopNarrow / EmptyMain boards, 6 in the same style |

- **Run-time tint:** `themedIcon(name)` tints a mask from the tokens (normal `muted`, active/selected `text`, disabled `border`; cached per colour); `ThemeNotifier::changed()` after every `applyAppTheme` re-tints the toolbar, tree, limiter chip, pill and search icons. `tintedIcon(name, token)` for icons on coloured surfaces. The old toolbar/category PNGs are removed.
- **Packaging:** `lib.sh` `df_install_icons` installs every hicolor size and the SVG (the .deb used to put the 1024 px master into `128x128`); the AppImage uses the 256 px icon at its root.
- **Tests:** ctest `icons_generated` (`--check`: a second run changes nothing; pixel comparison with a small tolerance; exit 77 = skipped without the plugin, as in CI), `brandLogoIsGeneratedFromTheMaster`, `uiIconsAreTintedFromTheTheme`, 9 packaging checks (each size in its own folder and of its size). Android: `./gradlew :app:processDebugResources` passes with the new mipmaps. Screenshot `p13_icons_small_*.png`: app icon, tray states and UI icons at 16 and 24 px on both backgrounds, readable.
- **Mutations:** 10 killed (tint roles, re-tint on theme switch, cache key, letters at 16 px, tray colour, Android layer position, packaging folder).
- **Kept:** `assets/branding/wordmark-banner.*` (old anvil wordmark) is unused and left in place; the first-run hero and About show the new logo PNG.

### 7.2 P13-2 main window (`440281b`)

| Board element | Implementation | Differences kept on purpose |
|---|---|---|
| Sidebar tree with counts | `CategoryTreeView` on `backgroundDeep` (`#categoryTree` rules), new icons, a count per row (`CountRole`, painted in muted mono) from `MainWindow::updateStatusBarCounts` | queue rows stay under the tree (the board has none) |
| Disk card | `DiskCard`: `QStorageInfo` of the download folder, ring (border track, primary used share), percent, folder (`~`-shortened, middle-elided), refreshed every 30 s | the button reads "Open folder" (opens the folder); the board's "Free up space" has no feature behind it |
| Add URL pill | field + primary round button; Enter or the button opens Add URL with the pasted link; the toolbar's own Add URL is hidden | — |
| Icon toolbar | `ToolbarView` in the right pane, labels under icons, tinted icons | Pause, Del Complete, Start/Stop Queue kept (board: Resume, Stop, Stop all, Delete, Options, Queues, Schedule) |
| List rows | `DownloadRowDelegate` for every cell: 60 px rows, rounded selection band, checkbox (toggles that row's selection), category icon, name over category, status over a 16-block mini segment bar, muted mono numbers; caps column titles; no grid | the checkbox is the row's selection, not a separate "checked" state; all IDM columns stay (Downloaded, Transfer rate, Last try, Description; hideable from the header menu) |
| Search | pill in the menu bar's corner | — |
| Footer | Select all, download icon + speed (mono), "N active", limiter chip, engine state, on `backgroundDeep` | "Browser extension connected" is not shown: the app does not know whether the extension is installed; the engine state stays |
| Narrow (< 760 px) | sidebar folds behind a menu button, icon-only toolbar | the sidebar opens in place, not as an overlay; no "⋯" overflow menu (the toolbar's own extension arrow) |
| Empty state | icon, "Nothing downloading yet", text, Add URL (accent), Install browser extension (opens the project page), "Tip: Ctrl+N adds a download" | — |
| Window frame | — | the native frame and title bar stay (no custom rounded window or title row) |

- **Stall check** (`eventLoopStaysResponsiveWithTenDownloads`, the row painter at work): p99 11 ms, worst 13–16 ms over three runs (gate 16 ms).
- **Tests:** `mainWindowFollowsTheDesktopBoard`, `downloadRowsFollowTheBoard` (block colours from pixels, checkbox toggle), `sidebarShowsCountsAndTheDiskCard`, `narrowWindowFoldsTheSidebar`, `emptyStateShowsWithoutDownloads`. Written before the code; the mutation run shows they bite.
- **Mutations:** 17 killed (sidebar background, pill accent and link hand-over, breakpoint, toolbar style, empty-state switch, counts, disk percent, block colours, checkbox toggle, caps titles, grid, search corner, toolbar Add URL, the empty-state text wrap fixed after the screenshot review).
- **Screenshot review fixes:** the disk card's percent was missing (a negative margin does nothing on a QLabel) and its path cut at the left; the empty-state text was cut to one line.

### 7.3 Verification (2026-11-25, tree as committed)

```
cargo fmt --all -- --check                                  ok
cargo clippy --workspace --all-targets -- -D warnings       ok
cargo test --workspace                                      410 passed 0 failed 4 ignored
(cd extension && npm test)                                  110 pass, 0 fail
ctest --test-dir desktop/build                              5/5 (c_abi, packaging_linux, design_tokens, icons_generated, desktop_units)
test_desktop_units                                          117 passed, 0 failed (110 before)
android ./gradlew :app:processDebugResources                ok
python3 design/generate-tokens.py --check                   ok
grep for /run/media, /home/... in crates desktop/src include  nothing
```

Screenshots: 32 views × Dark/Light = 64 files in `docs/reviews/media/phase13/`. No new crate, npm package or Gradle dependency; the generator uses an already-installed Qt plugin (user decision). No engine, FFI or IPC change (`DF_ABI_VERSION` 13).

**Merge (user decision 2026-11-25):** `phase-13-design` merged into `main` with `--no-ff` as `0ae241d` (local; the user pushes). Verification on `main`: fmt/clippy clean, Rust 410/0/4 (two full runs), extension 110, ctest 5/5, `desktop_units` 117, tokens ok, path grep empty. One run of the first pass failed `download-jni` `test_android_pause_resume_and_remove` (it pauses after a fixed 60 ms sleep); it passed 5 of 5 times alone and in both full runs after. Phase 13 changes no Rust code apart from the `appearance.theme` validator accepting `system` (`b0fc5ee`), so the flake predates it; worth a look in an engine phase. Next: session C (extension) and D (Android, final pass, translations), on a new branch from `main`.

## 8. P13-4 browser extension (2026-11-25, session C)

Branch `phase-13-extension` (from `main` `233a319`), commit `a8a2139`.

| Board | What matches | Differences kept on purpose |
|---|---|---|
| Browser, BrowserStates (floating button) | pill "Download this video" on `primary` with the download icon; states **ready**, **finding qualities** (raised), **added to DownloadForge** (success), **open DownloadForge first** (warning, when the native host or the app is missing); "Choose quality" menu with one row per choice: quality \| format · audio · bitrate \| size, then the playlist row and "Hide the button on this site"; × hides it on the page | no quality chip on the button before the menu opens (the app never picks a quality, and the qualities are only known after the lookup) |
| ExtPopup | logo, "Connected to desktop app" with a dot, pause-capture button, ON THIS PAGE (the media remembered for the tab, extension badge, name, host, a download button each), SETTINGS (capture, cookies), footer | the main button is **"Extension options"**, not "Open DownloadForge": the bridge has no request that brings the desktop window up and Phase 13 changes no bridge/IPC protocol; the size column shows the host (the extension does not know sizes) |
| CookiePrompt | "Allow cookies for this site?" with the site, Not now \| Allow; Allow is the user gesture that asks the browser for the optional permission | shown inside the popup |
| ExtOptions | CAPTURE card (capture downloads, show the button, send cookies), IGNORE THESE SITES (field, Add, chips with ×), connection note | an APPEARANCE card (System / Dark / Light) added; the ignored sites add to the desktop's own list (Options > File types), which the extension cannot edit |
| BrowserMenu | right-click "Download with DownloadForge" and "Download all links on page" | the multi-link panel is the desktop Link Picker (already on its board), not an in-page panel |

- **Theme:** `design/generate-tokens.py` now also writes `extension/theme-tokens.js` (the tokens on `:host` for the closed Shadow DOM; the drift check covers it). `prefs.theme` in `storage.local` drives `data-theme` on the popup, the options page and every button host; System leaves it off so the OS setting applies. The bundled fonts stay desktop-only (the extension falls back to system fonts).
- **Hostile page CSS:** the host gets `all:initial !important` plus `position`, `z-index`, `display`, `top`, `left` as inline `!important` (an inline `!important` beats any page rule); all looks live in the closed Shadow DOM, and custom properties are not reset by `all`. `fixtures/hostile-css.html` is a page for checking it in Chrome (not shipped).
- **Extension switches:** `storage.local` `prefs` = `capture_enabled`, `show_button`, `ignored_sites`, `theme`. `background.js` combines the first and third with the desktop's rules (`withPrefs`), so "capture off" hands every download back to the browser.
- **Tests:** `theme.test.cjs`, `floating-button.test.cjs` (closed Shadow DOM, tokens, stored theme, reset, the four states, the menu rows, the show-button switch), `options.test.cjs` (switches, ignored sites, cookies, connection, manifests: `options_ui`, no new permission), `popup.test.cjs` rewritten (prompt before the request, Not now, hide/show button, capture, page list, theme), `interception.test.cjs` (prefs, menu wording); `instagram-photo.test.cjs` reads a row's text from its spans now. Extension 110 → 124.
- **Mutations:** 20 killed (tokens in the Shadow DOM, light theme, host reset, `!important` display, finding/sent/error states, show-button switch, size text, capture switch and ignored sites in the rules, cookie prompt, popup theme and capture, ignored-site case and duplicates, System attribute, `:host` selector in the generator, menu wording, the tab's media list).
- **Not checked by me in a browser:** the user reloads the extension in Chrome (`chrome://extensions`, the reload icon on DownloadForge) and checks the popup, the options page (right-click the icon > Options), the button on a video page in Dark and Light, and `fixtures/hostile-css.html`.

**Verification (2026-11-25):** fmt/clippy clean, Rust 410/0/4, extension 124 pass / 0 fail, ctest 5/5, `desktop_units` 117, tokens ok, path grep empty; `node build.mjs --no-zip` puts the options page and the theme files into `dist/chrome`, `dist/chrome-store` and `dist/firefox`. No new npm package, crate or tool; no new manifest permission; no bridge/IPC change.

## 9. P13-0 Android, P13-5 and P13-6 (2026-11-25, session D)

Branch `phase-13-android` (from `main` `ea02e12`, the extension merge): `617edd1` (Android app), `76ab357` (fixes from the phone run), `414958b` (list reload), and the docs commit. User decisions 2026-11-25: **SharedPreferences, not DataStore** (no new dependency, read synchronously so the first frame has the right theme); **Compose ui-test** for androidTest (`ui-test-junit4` + `ui-test-manifest`, BOM-versioned, test-only); **Source Code Pro only** in the APK (+0.2 MB; text uses the phone's font); **P13-7 translations dropped** (the user does not need Urdu; no session E).

### 9.1 Boards

| Board | Implementation | Differences kept on purpose |
|---|---|---|
| Theme (P13-0) | `DownloadForgeTheme(appearance, dynamicColour)`: Material scheme mapped from the generated `Tokens.kt` (`dfColorScheme`), tokens for custom drawing via `LocalDfColours`; Dark / Light / System (`isSystemInDarkTheme`); wallpaper colours (Android 12+) a setting, off by default; window background and status-bar icons follow the choice from the first frame | — |
| MobDownloads | header with logo and search, total-speed card (hero gradient), All / Active / Queued / Done, a card per download: file-type badge, name, mono line, round action, 16-block bar (done primary, active edge secondary, empty border); Add button | Active = running and failed, Queued = queued and paused (the engine's statuses); the list is newest first with downloads in progress on top (user request) |
| MobEmpty | failed card in the warning colours with Retry / Remove; empty state | — |
| MobAdd | bottom sheet: link + Paste, file card from the link (badge, name, host, Ready / Check the link), SAVE TO, connections stepper, Start now, Start download | no size or "resume supported" (no probe call in the Android engine API; Phase 13 changes no FFI); an optional FILE NAME field kept; "Start now" instead of the board's "Wi-Fi only" (no such engine rule; unticked = Add to queue) |
| MobDetail | badge, name, host, big percentage, speed and time left, one cell per connection filled from the bottom (8 per row), DOWNLOADED / TOTAL / STATUS / SAVES TO, buttons by state (Cancel \| Pause, Cancel \| Resume, Delete \| Open, Remove \| Retry), menu Open / Share / Copy link / Delete | STATUS instead of RESUME (as on the desktop); the Pause button is primary, not the board's light violet with white text (1.9:1) |
| MobQueues | main queue (count, size, Running / Idle, Start or Pause queue), schedule: on/off, start time (time picker), day chips Monday first, only while charging, Wi-Fi only, next start | no "Sync queue" (Android has none). The schedule is new on Android: WorkManager with charging / unmetered constraints, the next run chained after the current one; it replaces the old "start in N minutes" presets |
| MobSettings | Appearance (Dark / Light / System cards, wallpaper colours), transfers (connections, speed limit, now saved across restarts), storage (save location, sort into category folders, new switch), notifications (speed in notification, sound when finished), video sites (sign in, update yt-dlp), sharing note | no "Wi-Fi only" and no "Resume after reboot" rows (no engine rule; interrupted downloads already resume when the app starts) |
| MobShare | sheet over the sending app: logo, "Download this link?", SHARED FROM <app> (the referrer), link card with the "Public link" chip, Cancel / Start download; the app then looks the link up (quality choice as before) | no size (no probe) |
| MobPermission | first start: notifications (system request) and run in background (opens the app's settings page for Battery > Unrestricted; no new permission), Allow / Not now, "Allowed" chips | — |
| MobNotification | ongoing 1001: total speed as title (or the file when the setting is off), "file · 62%", progress, Pause all / Cancel / Open; "Download complete" (Open / Share, sound per setting) and "Download failed" (Retry), one per job in a "Finished downloads" channel; yt-dlp completions use the same notifier | no segmented bar inside the notification (custom notification layouts are cut by Android 12+) |
| MobWidget | downloads widget (logo, "speed · N active", +, up to three downloads with %) and quick actions (Paste link, Pause all), Dark / Light layouts from `df_tokens.xml` following the app's appearance | — |
| MobTablet | from 600 dp: navigation rail with logo and +, list and detail side by side | — |

The quality and playlist dialogs moved to `ui/Dialogs.kt` on the tokens; their logic is unchanged.

### 9.2 User report fixed in this session

"Sometimes a download finishes but the list has no task for it, and the file cannot be opened from the app" (2026-11-25). Causes found on the phone and fixed test-first:

1. **yt-dlp downloads had no row** while running and the list was not reloaded when they finished. Now a running yt-dlp job is a row (title, percentage from the worker's progress data, Cancel), and the list reloads when one ends; the "Downloading with yt-dlp" popup is gone (user request).
2. **New downloads sank to the bottom:** the engine lists oldest first and yt-dlp files were appended after it. The list is now newest first with downloads in progress on top (user request); a new top row scrolls into view.
3. **Jobs added outside the screen** (playlist batch, TikTok fallback, a queued add) sent no engine event, so they never appeared and Start queue worked from a stale list. The list reloads when the app comes back and as a playlist batch progresses.
4. **Playlist entries saved without an extension** (`034 - Purani Jeans - Ali Haider _pakipop.com_`): no app could open them. A given name now gets the format's extension. Files already saved this way keep their names (rename by hand, e.g. add `.mp3`).

### 9.3 Accessibility (P13-6)

- Contrast: `ContrastTest` checks the roles the Android screens use in both themes. It found the selected navigation label (accent on `backgroundDeep`, 4.31:1 in Light): the label is now `text`, the icon keeps the accent (non-text, 3:1). The total speed (accent on hero, 3.96:1 in Light) is 30 sp bold, large text (3:1). New generator pairs: muted/text on hero, text on warningBg, muted on selection.
- The desktop progress-bar note (~4.1:1) no longer applies: no `QProgressBar` is created any more, and the segment visualizer picks its label colour per fill (`onPrimary` on `primary` 4.62:1).
- TalkBack: every icon button has a name (with the file name on row actions), whole-row checkboxes and switches are one control with their label, tabs and theme cards report "selected", day chips are checkboxes named by the full day, headings are marked; touch targets ≥ 48 dp (Material's minimum interactive size).
- Dark / Light / System: checked on the phone (System follows the OS switch live), on the desktop (session A) and in the extension (session C).

### 9.4 Tests and mutations

- **Unit (JVM):** 51 → 87: `ThemeTest`, `NoHardCodedColoursTest`, `DownloadRowsTest`, `LinkPreviewTest`, `QueueScheduleTest`, `NotificationModelTest`, `WidgetModelTest`, `ContrastTest`, plus `FileCategoriesTest` and `QualityOptionsTest` cases.
- **Device (Compose ui-test on the phone, `am instrument`, apps stay installed):** `ScreensTest` (12: each screen in Dark and Light with real pixels against the tokens, actions, the tablet breakpoint with the real `DownloadForgeApp`, the doc captures), `WidgetAndNotificationTest` (3: RemoteViews in both themes, finished / failed notifications), `ListRefreshTest` (1, needs `-e testkit_url`). 16/16, twice in a row (with the testkit server; without it `ListRefreshTest` is skipped by an assumption).
- **Mutations:** 51 killed, 0 counted survivors: 34 + 2 + 2 JVM (each by a named failing test; one first survivor, a link with a scheme but no host, was killed after its test was added), 11 + 1 + 1 on the device (each by the test aimed at it).

### 9.5 Device run (Galaxy S21 Ultra, Android 15, debug build next to the release app)

First start permission screen and the system request; Downloads list and the redesigned dialogs; YouTube through yt-dlp (row while running, top of Done when finished, Open with the chooser, "Download complete"); share flow (a loopback link refused, A5.15); engine download from the testkit at 64 MiB: notification 1001 with speed and Pause all, Pause all from the shade, Start queue, SHA-256 equal to the server's after pause and resume; Queues schedule screen; tablet layout in landscape; System theme following the OS switch; both widgets on the home screen (live row, Pause all from the widget). The phone's settings were restored (dark mode, rotation, stay-awake).

### 9.6 Not done / left

- P13-7 translations: dropped by the user (2026-11-25).
- The release app on the phone is the old one; the new UI is in the debug build only until a release APK is built (the user pushes; CI builds it).
- Old Android dialogs (quality, playlist, duplicate) keep their English literals; new screens use `strings.xml`.

## 10. Verification (2026-11-25, `phase-13-android`, tree as committed)

```
cargo fmt --all -- --check                                  ok
cargo clippy --workspace --all-targets -- -D warnings       ok
cargo test --workspace                                      410 passed 0 failed 4 ignored
(cd extension && npm test)                                  124 pass, 0 fail
ctest --test-dir desktop/build                              5/5 (c_abi, packaging_linux, design_tokens, icons_generated, desktop_units)
test_desktop_units                                          117 passed, 0 failed
(cd android && ./gradlew --no-watch-fs testDebugUnitTest)   87 passed, 0 failed (51 before)
device tests (am instrument, Galaxy S21 Ultra)              16/16, twice
python3 design/generate-tokens.py --check                   ok (contrast pairs 23 -> 27)
icon_generator --check                                      all icons up to date (df_logo.png added)
grep for /run/media, /home/... in crates desktop/src include  nothing
```

No new crate, npm package or tool. New with the user's OK: the Compose ui-test artifacts (androidTest / debug only, BOM-versioned) and Source Code Pro in the APK. No engine, FFI or IPC change (`DF_ABI_VERSION` 13). Mutations: 51 killed (§9.4).
