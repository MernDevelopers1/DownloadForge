# Phase 13 report: design system and UI redesign

Implemented by Claude Code on branch `phase-13-design` (the user asked Claude Code to implement this phase). Plan: `DOCS/DownloadForge_Master_Implementation_Plan.md`, "PHASE 13". Design source: `design/canvas/*.dc.html`, `design/tokens.json`.

| Task | State |
|---|---|
| P13-0 desktop (tokens, generator, Dark/Light/System) | ✅ `b0fc5ee` |
| P13-0 hex grep test | ✅ P13-3 session (`desktopSourcesDefineNoColours`) |
| P13-0 extension and Android wiring | open |
| P13-1 logo and icons | open |
| P13-2 main window layout | open |
| P13-3 dialogs on the tokens, Dark and Light | ✅ colours, controls, live theme switch, screenshots |
| P13-3 board layouts | 🟡 6 of 11 done (Progress, Add URL, Complete, Power, Category, Options; §5) |
| P13-3 menus, accessible names / Tab order, fonts | open |
| P13-4, P13-5, P13-6, P13-7 (i18n) | open |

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
