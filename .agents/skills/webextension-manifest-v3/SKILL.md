---
name: webextension-manifest-v3
description: Modern WebExtension Manifest V3 rules, permissions, cross-browser compatibility (Chrome vs Firefox), and background execution.
---

# WebExtension Manifest V3 Skill

## Cross-Browser Background Execution
- **Chromium (Chrome, Brave, Edge)**:
  `"background": { "service_worker": "background.js" }`
- **Firefox**:
  `"background": { "scripts": ["background.js"] }`
  *(Firefox MV3 requires `background.scripts`; `service_worker` throws an installation error).*

## Manifest Permissions Matrix
- `"nativeMessaging"`: Stdio communication with desktop engine.
- `"webRequest"`: Inspecting HTTP media requests before streaming begins.
- `"contextMenus"`: "Download with DownloadForge" right-click menu.
- `"storage"`: Local extension preferences and settings.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-G, 6**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
