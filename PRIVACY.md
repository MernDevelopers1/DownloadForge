# DownloadForge Privacy Policy

**Effective Date:** November 12, 2026

DownloadForge is a high-performance native download manager and video grabber suite consisting of:
1. The desktop application (Linux and Windows)
2. The browser companion extension (Chromium and Firefox)
3. The mobile application (Android)

DownloadForge operates entirely locally on your device. We do not operate any tracking, analytics, user profiling, advertising, or proxy servers.

---

## 1. Data Processed by the Browser Extension

To enable media capture, quality selection, and download acceleration, the DownloadForge browser extension processes:
- The URL, title, and media element metadata of the active web page when opened by the user.
- Video stream formats, available audio streams, DASH/HLS manifest descriptors, and video resolutions.
- Standard HTTP request headers required for media authentication (`Referer`, `Origin`, `User-Agent`, and cookies required by the hosting server).

### How This Data is Handled:
- Media candidates and streaming session data are stored temporarily in volatile memory within your browser process.
- All session data is immediately deleted when the tab navigates or closes, or when the browser session ends.
- When you click "DownloadForge" to start a download, the selected media URL and required authentication headers are forwarded over local Native Messaging directly to the local DownloadForge engine running on your machine.
- No browsing history or media data is ever transmitted to DownloadForge or any third-party analytics service.

---

## 2. Data Processed by the Desktop Application

The desktop application manages downloads, dynamic multi-connection chunking, and file assembly:
- Download records (URL, destination file path, file size, download progress, and completion timestamp) are stored in a local SQLite database (`downloads.db`) in your user application directory.
- Site credentials saved in Site Manager are stored securely in your operating system's native keyring (Secret Service / KWallet on Linux, Windows Credential Manager on Windows). Passwords are never stored in plaintext.
- The desktop application connects directly to the remote server hosting the requested file. No proxying occurs.

---

## 3. Data Processed by the Android Application

The mobile application provides download management and yt-dlp media extraction:
- Download tasks, URLs, and progress are stored strictly in local application storage.
- Storage and Media access permissions are used exclusively to write downloaded files to your chosen destination folder (e.g., `Downloads/` or `Movies/DownloadForge/`) and index them in Android MediaStore.
- Post notifications permission is requested to display download progress notifications and completion alerts.
- In-app site logins (for platforms requiring authentication to extract media) occur within a local Android WebView. Extracted session cookies are saved exclusively in private app-internal storage (`cookies.txt`) and are accessible only to the local extraction engine.

---

## 4. Updates and Network Requests

- **Update Checks:** If configured, DownloadForge checks GitHub Releases (`https://api.github.com/repos/downloadforge/downloadforge/releases/latest`) to determine if a newer version is available. No device identifier or telemetry payload is sent.
- Update prompts always ask for user confirmation before navigating or downloading, and never interrupt or restart while active downloads are in progress.

---

## 5. Third-Party Sharing and Selling

We do not collect, sell, lease, or share personal data or browsing activity. Data is transferred solely between your device and the remote web servers hosting the files you choose to download.

---

## 6. User Control and Data Deletion

- You can delete any download record or erase downloaded files directly from the app interface at any time.
- Uninstalling DownloadForge removes the application and all associated extension components.
- Stored credentials can be viewed and deleted anytime via **Downloads → Site Logins / Manager**.

---

## 7. Contact and Support

If you have questions about this privacy policy or DownloadForge's open-source architecture:
- Project Repository: [https://github.com/downloadforge/downloadforge](https://github.com/downloadforge/downloadforge)
- Issue Tracker: [https://github.com/downloadforge/downloadforge/issues](https://github.com/downloadforge/downloadforge/issues)

