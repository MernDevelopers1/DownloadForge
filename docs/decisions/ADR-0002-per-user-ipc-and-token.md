# ADR 0002: Per-User IPC & Authentication Token

## Status
Accepted

## Context
DownloadForge consists of multiple components: the WebExtension native messaging bridge, the background download engine, and the Qt desktop UI. When running in a multi-user environment (such as shared Linux workstations or terminal servers), local inter-process communication must prevent cross-user snooping, unauthorized download triggering, or privilege escalation.

## Decision
1. Local IPC utilizes per-user endpoints:
   - On Linux: Unix domain socket placed in `$XDG_RUNTIME_DIR/downloadforge/engine.sock` (typically `/run/user/<UID>/downloadforge/engine.sock`) with strict `0600` file permissions.
   - On Windows: Named pipe under `\\.\pipe\DownloadForge-<SID>` restricted by user security descriptors.
2. In addition to OS-level user ACLs, each engine instance generates an ephemeral 64-character hexadecimal security token upon startup.
3. Any connecting client (desktop UI or native messaging host) must perform a handshake presenting this token before commands are accepted.

## Consequences
- **Strong Isolation**: Unprivileged local users on the same machine cannot inspect active download tasks, steal session cookies, or inject malicious downloads.
- **Low Overhead**: Unix domain sockets and named pipes provide zero-network overhead and microsecond latency compared to localhost TCP ports.
