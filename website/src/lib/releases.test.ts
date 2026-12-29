import { describe, expect, it } from "vitest";
import {
  classifyGitHubRelease,
  formatBytes,
  formatDownloadCount,
  parseSha256Sums,
} from "./releases";

describe("release manifest parsing", () => {
  it("never offers debug or unsigned APKs when release builds are missing", () => {
    const release = classifyGitHubRelease({
      tag_name: "v1", name: "v1", published_at: "", html_url: "", body: "",
      prerelease: false, draft: false,
      assets: ["arm64-v8a", "x86_64"].flatMap(abi =>
        ["release-unsigned", "debug"].map(kind => ({
          name: `app-${abi}-${kind}.apk`, browser_download_url: "https://example.test/app.apk",
          size: 123, download_count: 0,
        }))),
    }, new Map());
    expect(release.assets.android).toEqual({ arm64: null, x64: null });
  });

  it("parses SHA256SUMS with relative paths and binary markers", () => {
    const raw = [
      "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  downloadforge_0.2.0_amd64.deb",
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *win/DownloadForge-Setup-0.2.0-x64.exe",
    ].join("\n");
    const sums = parseSha256Sums(raw);
    expect(sums.get("downloadforge_0.2.0_amd64.deb")).toBe("a".repeat(64));
    expect(sums.get("DownloadForge-Setup-0.2.0-x64.exe")).toBe("b".repeat(64));
  });

  it("classifies GitHub release assets and prefers signed Android APKs", () => {
    const sums = new Map<string, string>([
      ["DownloadForge-Setup-0.2.0-x64.exe", "1".repeat(64)],
      ["downloadforge_0.2.0_amd64.deb", "2".repeat(64)],
    ]);
    const manifest = classifyGitHubRelease(
      {
        tag_name: "v0.2.0",
        name: "DownloadForge v0.2.0",
        published_at: "2026-12-16T08:00:00Z",
        html_url: "https://github.com/MernDevelopers1/DownloadForge/releases/tag/v0.2.0",
        body: "Release notes",
        prerelease: false,
        draft: false,
        assets: [
          {
            name: "DownloadForge-Setup-0.2.0-x64.exe",
            browser_download_url: "https://example.test/setup.exe",
            size: 50_000_000,
            download_count: 120,
          },
          {
            name: "DownloadForge-0.2.0-windows-x64-portable.zip",
            browser_download_url: "https://example.test/win-portable.zip",
            size: 52_000_000,
            download_count: 35,
          },
          {
            name: "downloadforge_0.2.0_amd64.deb",
            browser_download_url: "https://example.test/app.deb",
            size: 14_000_000,
            download_count: 80,
          },
          {
            name: "app-arm64-v8a-debug.apk",
            browser_download_url: "https://example.test/debug.apk",
            size: 20_000_000,
          },
          {
            name: "app-arm64-v8a-release.apk",
            browser_download_url: "https://example.test/release.apk",
            size: 18_000_000,
          },
          {
            name: "downloadforge-chrome.zip",
            browser_download_url: "https://example.test/chrome.zip",
            size: 120_000,
          },
          {
            name: "SHA256SUMS",
            browser_download_url: "https://example.test/SHA256SUMS",
            size: 512,
            download_count: 999,
          },
        ],
      },
      sums,
    );

    expect(manifest.version).toBe("v0.2.0");
    expect(manifest.assets.windows.installer?.sha256).toBe("1".repeat(64));
    expect(manifest.assets.linux.deb?.sha256).toBe("2".repeat(64));
    expect(manifest.assets.android.arm64?.name).toBe("app-arm64-v8a-release.apk");
    expect(manifest.assets.extension.chrome?.name).toBe("downloadforge-chrome.zip");
    expect(manifest.checksumsUrl).toBe("https://example.test/SHA256SUMS");
    // Excludes metadata files (SHA256SUMS) from download count
    expect(manifest.totalDownloads).toBe(235);
  });

  it("formats byte sizes cleanly", () => {
    expect(formatBytes(null)).toBe("Latest build");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(14_680_064)).toBe("14.0 MB");
  });

  it("formats download counts cleanly", () => {
    expect(formatDownloadCount(0)).toBe("0 downloads");
    expect(formatDownloadCount(1)).toBe("1 download");
    expect(formatDownloadCount(420)).toBe("420 downloads");
    expect(formatDownloadCount(1250)).toBe("1.3K downloads");
  });
});
