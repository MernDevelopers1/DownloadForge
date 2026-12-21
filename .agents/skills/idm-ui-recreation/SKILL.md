---
name: idm-ui-recreation
description: Design specifications and layout contracts for pixel-accurate IDM desktop interfaces.
---

# IDM UI Recreation Skill

## Layout Blueprint
1. **Toolbar (Top)**:
   - Primary action buttons with standard 32x32 / 24x24 icons:
     `Add URL`, `Resume`, `Stop`, `Stop All`, `Delete`, `Delete Completed`, `Options`, `Scheduler`, `Start Queue`, `Stop Queue`.
2. **Category Sidebar (Left)**:
   - Collapsible tree:
     - `All Downloads`
     - Categories: `Compressed`, `Documents`, `Music`, `Programs`, `Video`, `Other`
     - State filters: `Unfinished`, `Finished`, `Queues`
3. **Downloads Table (Main Pane)**:
   - Columns: `File Name`, `Queue Indicator (Q)`, `Size`, `Status`, `Time Left`, `Transfer Rate`, `Last Try Date`, `Description`.
4. **Dialogs**:
   - `Download File Info` (URL, Category, Save As, Save To, Description, Start Now, Download Later).
   - `Download Status` (Overall progress, speed graph, and connection visualizer).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-E, 4**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
