# DownloadForge — Graphics Asset Pipeline & Master Design System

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
- **Status:** `[?] USER REVIEW` *(Generated & saved to `downloadforge/assets/branding/app-logo.png`)*
- **Target File:** `downloadforge/assets/branding/app-logo.png` (and `app-logo.svg`)
- **Dimensions:** 1024x1024 px (Square 1:1)
- **Format:** High-resolution PNG with transparent background + scalable SVG
- **Description:** An iconic, high-tech emblem combining a downward sonic speed arrow with a futuristic anvil/forge geometry, surrounded by subtle cyan electrical energy arcs and molten amber core highlights. Sleek, powerful, and unmistakably distinct.
- **Generation Prompt:**
  ```text
  Minimalist modern app icon for a high-speed download accelerator named DownloadForge, featuring a sleek geometric downward arrow fused into a high-tech glowing anvil, obsidian dark background, neon electric cyan (#00E5FF) speed streaks and molten amber-orange (#FF9100) energy core, premium 3D isometric bevel, crisp edges, vector-like clarity, translucent glassmorphism accents, no text, clean transparent background, 8k render.
  ```
- **Review Notes:** Successfully generated! Ready for user inspection and approval before advancing to GFX-002.

---

#### `GFX-002` — Horizontal Brand Wordmark & Banner
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/branding/wordmark-banner.png`
- **Dimensions:** 1200x300 px (4:1)
- **Format:** PNG with transparent background
- **Description:** The full "DownloadForge" wordmark with the GFX-001 emblem on the left, rendered in modern geometric sans-serif typography (e.g. Outfit/Inter aesthetic) with cyan-to-amber gradient on "Forge".
- **Generation Prompt:**
  ```text
  High-tech modern horizontal logotype for "DownloadForge", geometric bold typography, "Download" in crisp metallic white, "Forge" in electric cyan to molten amber gradient with glowing forge hammer accent, dark minimalist aesthetic, transparent background.
  ```

---

#### `GFX-003` — Browser Extension Toolbar Icons (Multi-Resolution Pack)
- **Status:** `[ ] PENDING`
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
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/floating-panel/download-button-normal.png`
- **Dimensions:** 180x42 px
- **Format:** PNG / SVG sprite
- **Description:** The signature IDM-style floating overlay button that appears above HTML5 video players (YouTube, Vimeo, Twitter). Modern pill shape with dark obsidian glass backdrop, cyan download glyph, and "Download this video" crisp text.

---

#### `GFX-005` — Floating Video Sniffer Download Button (Hover & Active States)
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/floating-panel/download-button-hover.png`
- **Dimensions:** 180x42 px
- **Format:** PNG / SVG sprite
- **Description:** Hover/active variant featuring an illuminated cyan border glow, brighter text, and subtle molten amber accent on the download arrow.

---

#### `GFX-006` — Stream Quality & Format Badges
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/floating-panel/quality-badges.png`
- **Dimensions:** 48x24 px each (4K, 1080p, 720p, 480p, Audio MP3, M4A)
- **Format:** Multi-badge PNG spritesheet
- **Description:** Sleek rounded tags displayed in the floating drop-down menu when the user clicks the download button to choose a video resolution or audio stream.

---

### Tier 3: Desktop Main Window Toolbar Icons (24x24 & 32x32)

#### `GFX-007` — Toolbar Icon: "Add URL"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-add-url.png`
- **Dimensions:** 32x32 px
- **Description:** Web link chain with a vibrant electric-cyan plus badge.

---

#### `GFX-008` — Toolbar Icon: "Resume"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-resume.png`
- **Dimensions:** 32x32 px
- **Description:** Forward play triangle in bright cyber green / cyan with dynamic motion streaks.

---

#### `GFX-009` — Toolbar Icon: "Stop / Pause"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-stop.png`
- **Dimensions:** 32x32 px
- **Description:** Double vertical pause bars in glowing amber with high-contrast bevel.

---

#### `GFX-010` — Toolbar Icon: "Stop All"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-stop-all.png`
- **Dimensions:** 32x32 px
- **Description:** Solid red/amber octagonal halt icon with stacked layer silhouettes.

---

#### `GFX-011` — Toolbar Icon: "Delete"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-delete.png`
- **Dimensions:** 32x32 px
- **Description:** High-tech trash can / shredder glyph with crimson red highlight.

---

#### `GFX-012` — Toolbar Icon: "Delete Completed"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-delete-completed.png`
- **Dimensions:** 32x32 px
- **Description:** Checkmark inside a clean disposal badge.

---

#### `GFX-013` — Toolbar Icon: "Options / Settings"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-options.png`
- **Dimensions:** 32x32 px
- **Description:** Precision mechanical gear in brushed titanium with cyan axis core.

---

#### `GFX-014` — Toolbar Icon: "Scheduler"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-scheduler.png`
- **Dimensions:** 32x32 px
- **Description:** Analog clock face merged with a calendar sheet, styled in neon blue.

---

#### `GFX-015` — Toolbar Icon: "Start Queue"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-start-queue.png`
- **Dimensions:** 32x32 px
- **Description:** Stacked list lines with an overlaid green forward trigger.

---

#### `GFX-016` — Toolbar Icon: "Stop Queue"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-stop-queue.png`
- **Dimensions:** 32x32 px
- **Description:** Stacked list lines with an overlaid amber/red pause marker.

---

#### `GFX-017` — Toolbar Icon: "Speed Limiter"
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/tb-speed-limiter.png`
- **Dimensions:** 32x32 px
- **Description:** Speedometer dial with a throttle needle and dynamic gauge arc.

---

### Tier 4: Category Tree Navigation Icons (16x16 & 20x20)

| ID | Category Name | Target File Path | Visual Motif | Status |
|---|---|---|---|---|
| `GFX-018` | **All Downloads** | `assets/categories/cat-all.png` | Master folder with cyan download arrow | `[ ] PENDING` |
| `GFX-019` | **Compressed / Archives** | `assets/categories/cat-compressed.png` | Archive box with zipper / lock clamp | `[ ] PENDING` |
| `GFX-020` | **Documents** | `assets/categories/cat-documents.png` | Clean document sheet with text lines | `[ ] PENDING` |
| `GFX-021` | **Music / Audio** | `assets/categories/cat-music.png` | Modern musical eighth-note / frequency wave | `[ ] PENDING` |
| `GFX-022` | **Programs / Executables**| `assets/categories/cat-programs.png` | Binary executable window / gear tile | `[ ] PENDING` |
| `GFX-023` | **Video / Movies** | `assets/categories/cat-video.png` | Film clapperboard / play reel | `[ ] PENDING` |
| `GFX-024` | **Finished / Complete** | `assets/categories/cat-finished.png` | Green circular shield with white checkmark | `[ ] PENDING` |
| `GFX-025` | **Unfinished / Active** | `assets/categories/cat-unfinished.png` | Clockwise circular progress ring | `[ ] PENDING` |

---

### Tier 5: System Tray & Dynamic Status Indicators

#### `GFX-026` — System Tray: Idle State
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/branding/tray-idle.png`
- **Dimensions:** 22x22 px (Linux AppIndicator / Windows Tray standard)
- **Description:** Monochrome/subtle cyan DownloadForge anvil glyph for system taskbars.

---

#### `GFX-027` — System Tray: Active Downloading (Animated Sprite)
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/branding/tray-downloading.png`
- **Dimensions:** 22x22 px (4-frame pulse sprite)
- **Description:** Downward pulsing electric cyan arrow inside the tray frame.

---

#### `GFX-028` — System Tray: Paused / Error
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/branding/tray-paused.png`
- **Dimensions:** 22x22 px
- **Description:** Tray glyph with subtle amber pause or red warning badge.

---

### Tier 6: Multi-Connection Segment Visualizer & Audio Assets

#### `GFX-029` — Multi-Connection Segment Progress Bar Texture
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/toolbar/segment-visualizer-pattern.png`
- **Dimensions:** 64x16 px (tileable horizontal pattern)
- **Description:** IDM-style striped per-connection byte progress pattern with animated glow shader effect.

---

#### `GFX-030` — Download Complete Audio Chime
- **Status:** `[ ] PENDING`
- **Target File:** `downloadforge/assets/sounds/download-complete.wav`
- **Description:** Crisp, futuristic two-tone confirmation chime indicating successful file assembly and SHA256 integrity check.

---

## 4. Current Pipeline Execution State

```text
============================================================
CURRENT PIPELINE FOCUS:
Asset ID: GFX-001 (Master Application Logo & Primary Icon)
Status:   [?] USER REVIEW
Asset:    downloadforge/assets/branding/app-logo.png
Next Up:  GFX-002 (Horizontal Brand Wordmark & Banner)
============================================================
```

To proceed:
1. Inspect the generated design for `GFX-001`.
2. Upon user feedback or approval, mark `GFX-001` as `[x] APPROVED`.
3. Advance `GFX-002` to `[>] ACTIVE - GENERATING` and generate the next asset.
