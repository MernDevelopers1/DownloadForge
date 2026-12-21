---
name: desktop-system-integration
description: OS desktop integration patterns including system tray, native notifications, file icons, and autostart for Linux and Windows.
---

# Desktop System Integration Skill

## Linux Integration (Ubuntu/XDG)
1. **Desktop Entry**:
   `~/.local/share/applications/downloadforge.desktop`
2. **Autostart**:
   `~/.config/autostart/downloadforge.desktop`
3. **Tray & Notifications**:
   - `libnotify` for native desktop banners on completion.
   - StatusNotifierItem / AppIndicator for system tray icon.

## Windows Integration
1. **Registry Run Key**:
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
2. **Taskbar & Tray**:
   `Shell_NotifyIconW` with custom tray context menu.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **4, 9**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
