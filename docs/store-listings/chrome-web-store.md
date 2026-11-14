# Chrome Web Store Listing — DownloadForge Integration

## Basic Information
- **Extension Name:** DownloadForge Integration
- **Summary (Short Description, max 132 characters):**
  High-speed multi-connection video and download accelerator with DownloadForge.
- **Category:** Productivity
- **Language:** English

---

## Detailed Description

DownloadForge Integration seamlessly connects your browser to the native DownloadForge desktop application, providing lightning-fast multi-segmented downloads, rich media stream capture, and full control over your download queue.

### Key Features
- **High-Speed Acceleration:** Hands intercepted downloads over to the DownloadForge native engine, utilizing multi-connection chunked streaming and zero-copy assembly.
- **One-Click Video & Media Capture:** Automatically detects media streams across popular video and social platforms, including YouTube, Instagram (reels, carousels, and photo posts), Facebook (HD/SD and inline DASH resolutions), and TikTok.
- **Explicit Quality Choice:** DownloadForge never automatically downgrades or guesses stream quality — every available resolution and format is surfaced clearly for you to select.
- **Smart Interception & Alt-Click Bypass:** Configure monitored file extensions and excluded websites, or hold the Alt key while clicking any link to bypass DownloadForge and download directly through Chrome.
- **Privacy-First Architecture:** DownloadForge contains zero analytics, zero telemetry, and zero tracking code. All network requests and downloads stay strictly between your browser, your desktop, and the content server.

---

### Prerequisites
This extension requires the **DownloadForge Desktop Application** installed on your system (Linux or Windows).
Get DownloadForge from our GitHub releases:
https://github.com/MernDevelopers1/DownloadForge/releases

---

### Permissions Justification (CWS Review)
- **nativeMessaging:** Required to communicate via standard stdin/stdout JSON protocol with the local DownloadForge desktop companion (`downloadforge-bridge`).
- **downloads:** Required to intercept initiated browser downloads and hand them over to the desktop engine when matched by file extension or rule.
- **storage:** Used exclusively to store local user settings (monitored file extensions, minimum file size thresholds, site exclusion lists).
- **contextMenus:** Adds right-click options ("Download with DownloadForge", "Download Link with DownloadForge") for quick link capture.
- **webRequest:** Detects streaming media manifests (HLS, DASH) and media fragments to offer quality choices without altering page network traffic.
- **cookies (optional):** Requested only on-demand when the user enables authenticated downloads for specific private or credentialed media streams.
- **host_permissions (`http://*/*`, `https://*/*`):** Necessary for the content script to inspect embedded HTML5 media elements and display the DownloadForge floating quality selection menu across user-visited web pages.

---

### Privacy & Support Links
- **Privacy Policy:** https://github.com/MernDevelopers1/DownloadForge/blob/main/PRIVACY.md
- **Source Code & Issue Tracker:** https://github.com/MernDevelopers1/DownloadForge
