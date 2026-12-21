---
name: linux-packaging
description: Packaging DownloadForge for Linux distributions via Debian (.deb) and standalone AppImage bundles.
---

# Linux Packaging Skill

## Debian Package (.deb)
Structure:
```text
downloadforge_0.1.0/
├── DEBIAN/
│   ├── control
│   └── postinst
├── usr/
│   ├── bin/
│   │   └── downloadforge
│   └── share/
│       ├── applications/downloadforge.desktop
│       └── icons/hicolor/scalable/apps/downloadforge.svg
```

## AppImage Bundling
- Use `appimagetool` with `AppRun` script.
- Package bundled `ffmpeg`, shared libraries, and native messaging manifests.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **12**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
