---
name: connection-segment-visualizer
description: Mathematical rendering of IDM's per-connection segment progress visualization bars.
---

# Connection Segment Visualizer Skill

## Visualizer Mathematics
Given total file size $T$ and $N$ active connections:
1. Each connection $i$ owns a byte range $[S_i, E_i]$.
2. The percentage width of connection $i$'s segment slot in the overall visualizer bar:
   $$\text{SlotWidth}_i = \frac{E_i - S_i + 1}{T} \times 100\%$$
3. Within that slot, the filled downloaded progress percentage:
   $$\text{FillPercentage}_i = \frac{D_i}{E_i - S_i + 1} \times 100\%$$
4. Render each connection row with:
   - Connection index $i$
   - Downloaded bytes formatted ($D_i$)
   - Current status (`connecting`, `downloading`, `complete`)
   - Visual progress bar color-coded (green/blue for downloading, solid for complete).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **4**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
