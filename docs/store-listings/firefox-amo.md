# Firefox Add-ons (AMO) Listing — DownloadForge Integration

## Basic Information
- **Add-on Name:** DownloadForge Integration
- **Summary:**
  Seamless browser integration for DownloadForge: high-speed multi-part downloads, one-click media capture, and queue management.
- **Categories:**
  - Download Management
  - Photos, Music & Videos
- **Tags:**
  `download-manager`, `video-downloader`, `media-grabber`, `stream-capture`, `productivity`
- **License:** GPL-3.0 / MIT

---

## Full Description

DownloadForge Integration integrates Firefox with the open-source DownloadForge desktop application, empowering your browser with high-performance multi-connection downloads, advanced streaming media capture, and queue management.

### Key Capabilities
- **Multi-Connection Acceleration:** Automatically offloads browser downloads to the DownloadForge native engine, maximizing throughput via parallel segment streaming.
- **Smart Stream Grabber:** Floating quality menu appears over HTML5 videos across the web. Natively captures YouTube, Instagram (reels, carousels, photo posts), Facebook (SD, HD, inline DASH manifests), and TikTok.
- **User-Driven Quality:** No silent downscaling or arbitrary quality picks — choose your exact desired resolution (4K, 1080p, 720p, 480p, or audio extraction).
- **Flexible Interception Rules:** Set custom monitored extensions (e.g. `.zip`, `.iso`, `.mp4`), configure site blacklists, or hold the `Alt` key while clicking any link to use standard Firefox downloading.
- **Pure Privacy Guarantee:** No cloud telemetry, no analytics, no third-party tracking. All operations execute strictly locally between your Firefox instance and your local DownloadForge installation.

---

## Desktop Companion App Required
This WebExtension communicates with the native DownloadForge desktop app via standard Native Messaging.
1. Download DownloadForge for Linux or Windows: https://github.com/MernDevelopers1/DownloadForge/releases
2. Install the package (`.deb`, portable `.tar.gz`, or Windows installer).
3. The native messaging manifest will automatically register with Firefox.

---

## Permissions
- `nativeMessaging`: Hands intercepted URLs and media choices to the local desktop host.
- `downloads`: Intercepts file downloads when matched by extension rules.
- `storage`: Preserves your interception options and site exclusions locally.
- `contextMenus`: Right-click context actions to download any link or media.
- `webRequest`: Observes streaming manifests (HLS `.m3u8`, DASH `.mpd`) to populate video resolution options.
- `cookies` (optional): Used only when opting into authenticated stream resolution.

---

## Links
- **Homepage & Releases:** https://github.com/MernDevelopers1/DownloadForge
- **Privacy Policy:** https://github.com/MernDevelopers1/DownloadForge/blob/main/PRIVACY.md
- **Support & Issues:** https://github.com/MernDevelopers1/DownloadForge/issues
