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
| P13-3 board layouts, menus, accessible names / Tab order | 🟡 open (see §3) |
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
