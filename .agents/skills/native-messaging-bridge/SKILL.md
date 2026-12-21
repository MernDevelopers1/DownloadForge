---
name: native-messaging-bridge
description: Standards, framing, and manifest registration for Linux and Windows Native Messaging between browsers and DownloadForge.
---

# Native Messaging Bridge Skill

## Bridge → Desktop IPC (since Phase 0)
- The desktop app listens on a per-user endpoint (Linux `$XDG_RUNTIME_DIR/downloadforge/ipc.sock`,
  Windows named pipe `downloadforge-<user>`) restricted to the current user.
- It writes `{"socket", "token"}` to `<data dir>/ipc.json` (mode 0600) at startup; the bridge reads it and
  adds `token` to every newline-delimited JSON message. Messages without the token are rejected.
- The bridge forwards only a sanitized filename (never a path) and rejects local/private URLs; the
  engine re-checks redirects and DNS answers for browser-originated jobs (`download-http::policy`).

## Framing Protocol
Communication between the browser extension and native host uses stdin/stdout:
1. Every message begins with a **4-byte unsigned integer in Little-Endian format** representing the payload length in bytes.
2. The payload is a UTF-8 encoded JSON string.
3. Maximum message length is 1MB ($1024 \times 1024$ bytes).
4. No extra trailing newlines or console logs on stdout; all diagnostic logs must go strictly to `stderr`.

## Linux Manifest Locations
- **Google Chrome**: `~/.config/google-chrome/NativeMessagingHosts/com.downloadforge.nativehost.json`
- **Chromium**: `~/.config/chromium/NativeMessagingHosts/com.downloadforge.nativehost.json`
- **Brave**: `~/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/com.downloadforge.nativehost.json`
- **Microsoft Edge**: `~/.config/microsoft-edge/NativeMessagingHosts/com.downloadforge.nativehost.json`
- **Mozilla Firefox**: `~/.mozilla/native-messaging-hosts/com.downloadforge.nativehost.json`

## Manifest Schema
### Chromium (Chrome, Brave, Edge):
```json
{
  "name": "com.downloadforge.nativehost",
  "description": "DownloadForge browser integration bridge",
  "path": "/absolute/path/to/downloadforge/bridge/native-host.sh",
  "type": "stdio",
  "allowed_origins": [
    "chrome-extension://<EXTENSION_ID>/"
  ]
}
```

### Firefox:
```json
{
  "name": "com.downloadforge.nativehost",
  "description": "DownloadForge browser integration bridge",
  "path": "/absolute/path/to/downloadforge/bridge/native-host.sh",
  "type": "stdio",
  "allowed_extensions": [
    "downloadforge@native.local"
  ]
}
```
Ensure `native-host.sh` has executable bit set (`chmod +x`).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-F, 6, 9**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
