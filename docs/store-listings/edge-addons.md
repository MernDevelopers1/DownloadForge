# Microsoft Edge Add-ons Listing — DownloadForge Integration

## Basic Information
- **Title:** DownloadForge Integration
- **Short Description (max 150 characters):**
  Integrate Microsoft Edge with DownloadForge for high-speed multi-connection downloads, video stream grabber, and download queue management.
- **Category:** Productivity
- **Language:** English (United States)

---

## Detailed Description

Supercharge your browser downloads with DownloadForge Integration for Microsoft Edge. Connect Edge directly with the native DownloadForge desktop app to access high-speed multi-connection downloading, advanced media capture, and queue controls.

### Highlights
- **Lightning-Fast Downloads:** Automatically passes download links to the DownloadForge desktop engine, utilizing multi-threaded segment fetching and intelligent rate-limiting.
- **Media & Video Grabber:** Effortlessly detect and download online videos and audio from websites including YouTube, Instagram reels and photo carousels, Facebook videos, and TikTok.
- **Explicit Quality Controls:** Clear selection of available video resolutions and audio formats — DownloadForge never silently downscales or selects qualities without your confirmation.
- **Intelligent Link Interception:** Configure file types to capture automatically, whitelist trusted domains, or bypass the extension instantly by holding the Alt key while clicking any download link.
- **Privacy & Security First:** Open-source architecture with zero telemetry, zero analytics tracking, and zero remote data harvesting. Your downloads remain completely private.

---

### Requirements
Requires the DownloadForge desktop application installed on Windows or Linux.
Download the latest version:
https://github.com/MernDevelopers1/DownloadForge/releases

---

### Permissions Details
- `nativeMessaging`: Enables secure communication with the local desktop companion (`downloadforge-bridge.exe` or `downloadforge-bridge`).
- `downloads`: Captures browser download requests matching your configured preferences.
- `storage`: Saves user preferences locally within your browser profile.
- `contextMenus`: Adds context menu shortcuts to send links or images directly to DownloadForge.
- `webRequest`: Analyzes network requests to detect video playlists and streaming manifests.
- `cookies` (optional): Requested only if you choose to enable authenticated media stream capture.

---

### Links
- **Source Code & Documentation:** https://github.com/MernDevelopers1/DownloadForge
- **Privacy Policy:** https://github.com/MernDevelopers1/DownloadForge/blob/main/PRIVACY.md
- **Support:** https://github.com/MernDevelopers1/DownloadForge/issues
