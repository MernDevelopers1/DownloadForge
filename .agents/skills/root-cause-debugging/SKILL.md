---
name: root-cause-debugging
description: >-
  Scientific root-cause analysis and debugging skill. Apply when investigating failures, silent errors, hanging processes, unexpected state transitions, network blocks, or crashes. Never guess; prove with facts.
---

# Scientific Root-Cause Debugging Skill

## The 5-Phase Diagnostic Framework

### Phase 1: Formulate Exact Hypothesis
- Identify precisely what failed: What was expected vs. what was observed?
- Check inputs, arguments, environment variables (`PATH`, `DISPLAY`, `HOME`), and system return codes.
- Never make speculative code changes. First locate the precise line of execution where behavior diverged.

### Phase 2: Trace Execution Flow
- Check all IPC channels (stdio framing, the per-user desktop IPC endpoint named in `<data dir>/ipc.json`).
- Trace state machines: Verify transition points (`Queued` -> `Probing` -> `Downloading` -> `Assembling` -> `Complete`/`Error`).
- Inspect process output: In native messaging hosts, all diagnostics MUST go to `stderr` to preserve stdout binary framing.

### Phase 3: Reproduce Deterministically
- Write a minimal reproduction script or standalone CLI invocation to isolate the fault from complex UI interactions.
- Test isolated network probes using `curl -v` or mock HTTP servers before modifying production download clients.

### Phase 4: Surgical Fix
- Fix the defect at the fundamental design level rather than adding cosmetic patches or sleep timers.
- Guard against regression by adding an automated test case verifying the exact scenario.

### Phase 5: Verification & Post-Mortem
- Run the full test suite (`cargo test --workspace`, `cmake --build`, `node --test`).
- Verify live operation with real workloads to confirm the defect is permanently resolved.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0, all**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
