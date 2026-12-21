---
name: native-design-system
description: Proprietary Cyber-Industrial visual design system, custom SVG icon generation, and AI asset creation for DownloadForge without external web scraping.
---

# Native Design System & Asset Development Skill

## Core Directives
1. **Zero External Scraping**: Never copy, scrape, or hotlink design assets or icon packs from external websites or third-party web kits.
2. **Proprietary Creation**: Develop all brand assets, toolbar icons, category glyphs, floating overlay panels, and badges in-house.
3. **Dual Generation Pipeline**:
   - **Vector Artwork & Icons (SVG/PNG)**: Handcraft clean, pixel-aligned SVG definitions with gradients and drop shadows, converted to 16x16, 24x24, and 32x32 PNGs.
   - **Master Branding & Rendered Art**: Utilize the `generate_image` tool with precise prompt engineering adhering to the project's visual identity.
4. **Strict Sequential Execution**: Follow `GRAPHICS_PIPELINE.md` one asset at a time with user review before proceeding.

---

## Current design system

Use [Phase 13 design tokens](../../../design/tokens.json) and the
[graphics pipeline](../../../GRAPHICS_PIPELINE.md) for current colors, icon sizes
and source artwork. The earlier palette and dimensions below are historical.

## Original Cyber-Industrial Color Palette

| Token Name | Hex Code | Purpose |
|---|---|---|
| **Electric Cyan** | `#00E5FF` | Velocity, primary progress fill, active download links |
| **Plasma Blue** | `#0088FF` | Secondary connection gradient, button highlights |
| **Molten Amber** | `#FF9100` | Active processing, assembly, warnings, pause indicators |
| **Forge Glow Red** | `#FF3D00` | Stop indicators, error states, critical alerts |
| **Cyber Green** | `#3FB950` | Completed downloads, resume triggers, verification passes |
| **Obsidian Dark** | `#0D1117` | Window background, table background |
| **Matrix Slate** | `#161B22` | Toolbar surface, header rows, card containers |
| **Border Steel** | `#30363D` | Widget boundaries, grid lines, separators |
| **Metallic Frost**| `#F0F6FC` | High-contrast foreground icons and primary text |
| **Muted Steel** | `#8B949E` | Secondary captions, timestamps, inactive units |

---

## Standard Icon Dimensions & Grid Alignments
- **Toolbar Icons**: 32x32 px (24x24 px visual box with 4px optical margin).
- **Category Tree Icons**: 16x16 px (crisp 1px strokes, high contrast).
- **System Tray**: 22x22 px (monochrome/cyan silhouette for XDG AppIndicator and Windows Tray).
- **Extension Floating Grabber**: 180x42 px pill shape with backdrop blur (`#161b22ee`) and cyan download arrow.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **4**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
