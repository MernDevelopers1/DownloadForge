---
name: dom-media-sniffing
description: Detecting HTML5 media elements, MutationObserver tracking, dynamic player overlays, and quality extraction.
---

# DOM Media Sniffing Skill

## Media Detection Strategy
1. **MutationObserver**:
   Observe `document.body` for added `<video>` and `<audio>` elements.
2. **Player Coordinates**:
   Use `element.getBoundingClientRect()` to calculate viewport position:
   $$\text{top} = \text{rect.top} + \text{window.scrollY} + 12\text{px}$$
   $$\text{right} = \text{window.innerWidth} - \text{rect.right} + 12\text{px}$$
3. **Floating Download Button**:
   Attach a non-intrusive panel widget (`#idm-floating-panel`) styled with modern CSS.
4. **Resolution Extraction**:
   Query HTML5 video attributes (`videoWidth`, `videoHeight`) or player format catalogs.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-G, 6**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
