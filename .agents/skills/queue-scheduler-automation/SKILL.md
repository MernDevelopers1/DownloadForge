---
name: queue-scheduler-automation
description: Multi-queue management, time-triggered scheduling, concurrency throttles, and post-download power actions.
---

# Queue Scheduler Automation Skill

## Features & Logic
1. **Named Queues**:
   - Main Download Queue (default FIFO queue).
   - Synchronization Queue (checks for updated remote files periodically).
   - Custom Queues (e.g. "Work", "Night Downloads").
2. **Time Triggers**:
   - `start_at`: Cron or ISO 8601 timestamp to wake and process queue.
   - `stop_at`: Pause queue at scheduled time.
3. **Power Actions**:
   - `Shutdown PC`: `systemctl poweroff` (Linux) / `shutdown /s /t 30` (Windows).
   - `Sleep PC`: `systemctl suspend` (Linux) / `rundll32.exe powrprof.dll,SetSuspendState` (Windows).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **5**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
