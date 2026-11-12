# ADR-0007: On Android, yt-dlp may download the file itself (fallback)

- **Status:** accepted (user, 2026-11-12). Amends ADR-0004 for Android only.
- **Context:** ADR-0004 keeps yt-dlp to extraction; the DownloadForge engine downloads. On the phone, TikTok's CDN refuses the engine (HTTP 403) even with yt-dlp's headers and cookies: the stream is bound to yt-dlp's own session. Seal and YTDLnis let yt-dlp download, which is why they work "most of the time".
- **Decision:** the Android `DownloadRouter` tries the engine first (extract → engine with yt-dlp's headers). If the site refuses the engine (401/403/429) or extraction fails in-process, `YtDlpDownloadWorker` runs yt-dlp's downloader into the same folder, with a progress notification, and registers the file with MediaStore. Login-only content uses cookies from an in-app WebView sign-in, stored in a private `cookies.txt` read only by yt-dlp. Shared links to loopback/LAN hosts never reach yt-dlp.
- **Consequences:** those downloads skip segmentation, pause/resume and the job list; they are single files (no ffmpeg merge yet). The desktop keeps ADR-0004 unchanged.
