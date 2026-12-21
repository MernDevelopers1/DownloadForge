---
name: cookie-context-forwarding
description: Securely capturing and forwarding session cookies, user-agents, and referer headers from browser to engine.
---

# Cookie Context Forwarding Skill

## Principles of Authenticated Streaming
Protected media (e.g. cloud storage links, premium streaming sites) fail if downloaded without browser session headers.

## Context Capture Rules
1. Capture `Referer`, `User-Agent`, and active session `Cookie` via `chrome.cookies.getAll({ url })` or webRequest interception.
2. Filter out unnecessary tracking/analytics cookies; forward only authentication tokens.
3. Transmit securely over authenticated local native-messaging pipe.
4. **Security boundary**: Never persist session cookies in permanent download history logs; retain strictly in ephemeral in-memory structs during transfer.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **6**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
