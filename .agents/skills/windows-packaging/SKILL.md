---
name: windows-packaging
description: Building Windows NSIS installers (.exe) and portable single-binary releases for DownloadForge.
---

# Windows Packaging Skill

## NSIS Installer Specification
- Target architecture: Windows x64.
- Installs to: `%ProgramFiles%\DownloadForge`.
- Creates desktop shortcut, Start Menu shortcut, and registers uninstaller.
- Automatically creates Windows Native Messaging registry keys:
  `HKCU\Software\Google\Chrome\NativeMessagingHosts\com.downloadforge.nativehost`

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **9, 12**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
