# DownloadForge — Graphics Asset Pipeline & Master Design System

> **Phase 13 (2026-11-25) supersedes the Cyber-Industrial assets below for the logo and every icon.** The master is `design/canvas/logo.svg` (globe with DF and a download badge, from the design canvas) plus the 24-unit UI icons in `design/icons/*.svg`. `desktop/build/icon_generator .` (run from `downloadforge/`; Qt's SVG image plugin, user decision 2026-11-25) writes every file from them: `assets/branding/app-logo.png` (1024), `app-logo.svg`, `hicolor/<N>x<N>/downloadforge.png` (16–512, the letters drop out at 16 and 24 px), `app-logo.ico` (16–256, PNG entries), the tray states `tray-idle/downloading/paused.png`, `extension/icons/icon{16,32,48,128}.png` (and `assets/extension-icons/`), the Android launcher mipmaps with adaptive foreground/background layers, and white masks in `assets/icons/` that the desktop tints from the theme tokens at run time. A second run changes nothing; ctest `icons_generated` fails when a committed file drifts from the masters (skipped where the plugin is missing). The sections below are kept as history.

> **Document Version:** 1.0.0  
> **Target Project:** DownloadForge (Native High-Speed Download Accelerator)  
> **Base Storage Directory:** `downloadforge/assets/`  
> **Generation Protocol:** **Strict Sequential Processing — ONE ASSET AT A TIME**

---

## 1. Brand Identity & Visual Design Direction

DownloadForge is the next-generation native successor to classic Internet Download Manager (IDM).  
To replace both the outdated 1990s skeuomorphic style of original IDM and the generic assets of `awesome-downloader`, DownloadForge employs a unified visual theme:

- **Theme Codename:** *Cyber-Industrial Forge*
- **Primary Colors:**
  - **Electric Cyan / Plasma Blue** (`#00E5FF` / `#0088FF`): Symbolizing extreme download velocity, multi-connection streaming, and low latency.
  - **Molten Amber / Forge Glow** (`#FF9100` / `#FF3D00`): Symbolizing chunk assembly, active processing, and the "forge" metaphor.
  - **Obsidian / Slate Dark Matrix** (`#0D1117`, `#161B22`, `#21262D`): Premium dark-mode foundation with crisp contrast and high accessibility.
  - **Pure White / Metallic Frost** (`#F0F6FC`): High-clarity foreground icons and text.
- **Aesthetic Principles:**
  - Crisp, modern, semi-flat geometry with subtle depth and neon accents.
  - Exceptional legibility at ultra-small sizes (16x16, 24x24, 32x32).
  - Cross-platform parity across Linux (GTK/KDE dark & light) and Windows 11 Fluent UI.

---

## 2. Strict Sequential Workflow ("One at a Time" Protocol)

```mermaid
graph TD
    A[Select Next Pending Asset GFX-XXX] --> B[Set Status: ACTIVE - GENERATING]
    B --> C[Generate Graphic using AI / SVG]
    C --> D[Save Asset into Target Path]
    D --> E[Present Preview & Context to User]
    E --> F{User Approval Received?}
    F -- Revision Needed --> G[Adjust Prompt / Regenerate]
    G --> D
    F -- Approved --> H[Mark Status: APPROVED]
    H --> I{Remaining Assets in Queue?}
    I -- Yes --> A
    I -- No --> J[Graphics Pipeline Complete!]
```

### Execution Rules:
1. **Never batch-generate multiple assets in parallel.**
2. Only **one asset** may hold the `[ACTIVE - GENERATING]` status at any given time.
3. Once an asset is generated, it must be saved in its official path, previewed to the user, and explicitly reviewed.
4. When approved, its status updates to `[APPROVED]`, and the next item in the queue becomes `[ACTIVE - GENERATING]`.

---

## 3. Master Asset Queue

### Status Legend
- `[ ] PENDING`: In queue, awaiting turn.
- `[>] ACTIVE - GENERATING`: Currently being generated or refined.
- `[?] USER REVIEW`: Generated, awaiting user inspection and feedback.
- `[x] APPROVED`: Completed, verified, and committed to project.

---

### Tier 1: Core Brand Identity & Application Icons

#### `GFX-001` — Master Application Logo & Primary Icon
- **Status:** `[x] APPROVED` *(Generated & saved to `downloadforge/assets/branding/app-logo.png`)*
- **Target File:** `downloadforge/assets/branding/app-logo.png`
- **Dimensions:** 1024x1024 px (Square 1:1)

---

#### `GFX-002` — Horizontal Brand Wordmark & Banner
- **Status:** `[x] APPROVED` *(Generated & saved to `downloadforge/assets/branding/wordmark-banner.png`)*
- **Target File:** `downloadforge/assets/branding/wordmark-banner.png` (and `.jpg`)
- **Dimensions:** 16:9 widescreen master render

---

#### `GFX-003` — Browser Extension Toolbar Icons (Multi-Resolution Pack)
- **Status:** `[x] APPROVED` *(Generated & deployed to `downloadforge/assets/extension-icons/` and extensions)*
- **Target Files:**
  - `downloadforge/assets/extension-icons/icon-16.png` (16x16)
  - `downloadforge/assets/extension-icons/icon-32.png` (32x32)
  - `downloadforge/assets/extension-icons/icon-48.png` (48x48)
  - `downloadforge/assets/extension-icons/icon-128.png` (128x128)
- **Format:** Pixel-aligned transparent PNGs
- **Description:** Optimized downscaled representations of GFX-001 with enhanced contrast and simplified silhouettes for browser toolbars.

---

### Tier 2: In-Browser Media Sniffing & Floating Overlay UI

#### `GFX-004` — Floating Video Sniffer Download Button (Default State)
- **Status:** `[x] COMPLETED & DEPLOYED`
- **Target File:** `downloadforge/assets/floating-panel/download-button-normal.png`
- **Dimensions:** 180x42 px

---

#### `GFX-005` — Floating Video Sniffer Download Button (Hover & Active States)
- **Status:** `[x] COMPLETED & DEPLOYED`
- **Target File:** `downloadforge/assets/floating-panel/download-button-hover.png`
- **Dimensions:** 180x42 px

---

#### `GFX-006` — Stream Quality & Format Badges
- **Status:** `[x] COMPLETED & DEPLOYED`
- **Target File:** `downloadforge/assets/floating-panel/quality-badges.png`
- **Dimensions:** 56x24 px badges (4K, 1080p, 720p, 480p, MP3, M4A)

---

### Tier 3: Desktop Main Window Toolbar Icons (32x32 px)

| ID | Action Name | File Path | Status |
|---|---|---|---|
| `GFX-007` | **Add URL** | `assets/toolbar/tb-add-url.png` | `[x] DEPLOYED` |
| `GFX-008` | **Resume** | `assets/toolbar/tb-resume.png` | `[x] DEPLOYED` |
| `GFX-009` | **Stop / Pause** | `assets/toolbar/tb-stop.png` | `[x] DEPLOYED` |
| `GFX-010` | **Stop All** | `assets/toolbar/tb-stop-all.png` | `[x] DEPLOYED` |
| `GFX-011` | **Delete** | `assets/toolbar/tb-delete.png` | `[x] DEPLOYED` |
| `GFX-012` | **Delete Completed** | `assets/toolbar/tb-delete-completed.png` | `[x] DEPLOYED` |
| `GFX-013` | **Options** | `assets/toolbar/tb-options.png` | `[x] DEPLOYED` |
| `GFX-014` | **Scheduler** | `assets/toolbar/tb-scheduler.png` | `[x] DEPLOYED` |
| `GFX-015` | **Start Queue** | `assets/toolbar/tb-start-queue.png` | `[x] DEPLOYED` |
| `GFX-016` | **Stop Queue** | `assets/toolbar/tb-stop-queue.png` | `[x] DEPLOYED` |
| `GFX-017` | **Speed Limiter** | `assets/toolbar/tb-speed-limiter.png` | `[x] DEPLOYED` |

---

### Tier 4: Category Tree Navigation Icons (16x16 px)

| ID | Category Name | Target File Path | Visual Motif | Status |
|---|---|---|---|---|
| `GFX-018` | **All Downloads** | `assets/categories/cat-all.png` | Master folder with cyan download arrow | `[x] DEPLOYED` |
| `GFX-019` | **Compressed / Archives** | `assets/categories/cat-compressed.png` | Archive box with zipper / lock clamp | `[x] DEPLOYED` |
| `GFX-020` | **Documents** | `assets/categories/cat-documents.png` | Clean document sheet with text lines | `[x] DEPLOYED` |
| `GFX-021` | **Music / Audio** | `assets/categories/cat-music.png` | Modern musical eighth-note | `[x] DEPLOYED` |
| `GFX-022` | **Programs / Executables**| `assets/categories/cat-programs.png` | Binary executable window / gear tile | `[x] DEPLOYED` |
| `GFX-023` | **Video / Movies** | `assets/categories/cat-video.png` | Film clapperboard / play reel | `[x] DEPLOYED` |
| `GFX-024` | **Finished / Complete** | `assets/categories/cat-finished.png` | Green circular shield with white checkmark | `[x] DEPLOYED` |
| `GFX-025` | **Unfinished / Active** | `assets/categories/cat-unfinished.png` | Clockwise circular progress ring | `[x] DEPLOYED` |

---

### Tier 5: System Tray & Dynamic Status Indicators (22x22 px)

| ID | State Name | File Path | Status |
|---|---|---|---|
| `GFX-026` | **Tray: Idle** | `assets/branding/tray-idle.png` | `[x] DEPLOYED` |
| `GFX-027` | **Tray: Downloading** | `assets/branding/tray-downloading.png` | `[x] DEPLOYED` |
| `GFX-028` | **Tray: Paused** | `assets/branding/tray-paused.png` | `[x] DEPLOYED` |

---

### Tier 6: Multi-Connection Segment Visualizer & Audio Assets

| ID | Asset Name | File Path | Status |
|---|---|---|---|
| `GFX-029` | **Segment Visualizer Pattern** | `assets/toolbar/segment-visualizer-pattern.png` | `[x] DEPLOYED` |
| `GFX-030` | **Download Complete Audio Chime** | `assets/sounds/download-complete.wav` | `[x] DEPLOYED` |

---

## 4. Current Pipeline Execution State

```text
============================================================
GRAPHICS PIPELINE STATE: 100% COMPLETE & VERIFIED
Total Assets Generated: 30 / 30
External Scraping:      0% (All in-house proprietary creation)
Design System:          Phase 13 tokens (design/tokens.json), see §5; the
                        Cyber-Industrial palette above is superseded
Status:                 ALL TIERS FULLY DEPLOYED
============================================================
```

---

## 5. Phase 13: generated design system (2026-11-25)

Every look now comes from two masters; nothing is drawn by hand per platform.

| Master | Generator | Writes |
|---|---|---|
| `design/tokens.json` (Dark and Light colours in oklch, radii, fonts) | `python3 design/generate-tokens.py` (`--check`: drift and WCAG AA contrast pairs; ctest `design_tokens`) | `desktop/include/ThemeTokens.h`, `extension/theme.css`, `extension/theme-tokens.js`, Android `ui/theme/Tokens.kt` and `res/values/df_tokens.xml` (window background, widget layouts, notification accent) |
| `design/canvas/logo.svg`, `design/icons/*.svg` | `desktop/build/icon_generator .` (`--check`; ctest `icons_generated`) | app icons 16–1024, `.ico`, hicolor sizes, tray states, the 27 desktop UI icon masks, extension icons, Android launcher layers and the in-app logo `res/drawable-nodpi/df_logo.png` |

Rules: no colour outside the generated files (desktop grep test, Android `NoHardCodedColoursTest` over Kotlin and resources); the Android nav label uses `text` where the accent is under 4.5:1 (`ContrastTest`). Small Android vector icons (status bar, widget tiles) reuse the board paths of `design/icons/download.svg` and reference token colours only. The boards themselves are in `design/canvas/*.dc.html` (README there).

---

## Related documents
- [Documentation Index](docs/planning/INDEX.md): the map of every project document
- [Master Implementation Plan](docs/planning/DownloadForge_Master_Implementation_Plan.md): the active phase-by-phase plan
- [Gap Analysis Report](docs/planning/DownloadForge_Gap_Analysis_Report.md): verified status and known bugs
- New assets for Master Plan Phase 4 (Options dialog icons, classic light theme) go into the queue above. · [native-design-system skill](.agents/skills/native-design-system/SKILL.md)
