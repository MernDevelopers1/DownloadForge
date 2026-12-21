---
name: token-bucket-rate-limiter
description: Bandwidth throttling algorithms for per-download and global speed limiters.
---

# Token-Bucket Rate Limiter Skill

## Algorithm
1. Configured speed limit in KB/s ($S$).
2. Compute delay wait interval:
   $$\text{wait\_ms} = \frac{\text{chunk\_bytes} \times 1000}{S \times 1024}$$
3. Maintain `rate_next` timestamp:
   $$\text{rate\_next} = \max(\text{now}, \text{rate\_next}) + \text{wait\_ms}$$
4. If `rate_next > now`, sleep for `rate_next - now` before reading or writing next chunk.
5. If $S = 0$, throttling is disabled (unlimited speed).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **3**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
