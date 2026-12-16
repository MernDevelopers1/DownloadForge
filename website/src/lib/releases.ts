export interface ReleaseAsset {
  name: string;
  url: string;
  size: number | null;
  sha256: string | null;
}

export interface ReleaseManifest {
  version: string;
  publishedAt: string | null;
  releaseUrl: string;
  notes: string;
  isFallback: boolean;
  checksumsUrl: string | null;
  totalDownloads: number;
  assets: {
    windows: {
      installer: ReleaseAsset | null;
      portable: ReleaseAsset | null;
    };
    linux: {
      deb: ReleaseAsset | null;
      portable: ReleaseAsset | null;
    };
    android: {
      arm64: ReleaseAsset | null;
      x64: ReleaseAsset | null;
    };
    extension: {
      chrome: ReleaseAsset | null;
      edge: ReleaseAsset | null;
      firefox: ReleaseAsset | null;
    };
  };
}

export interface ChangelogEntry {
  tag: string;
  name: string;
  publishedAt: string;
  url: string;
  body: string;
  prerelease: boolean;
  assetCount: number;
}

interface GitHubAsset {
  name: string;
  browser_download_url: string;
  size: number;
  download_count?: number;
}

interface GitHubRelease {
  tag_name: string;
  name: string | null;
  published_at: string | null;
  html_url: string;
  body: string | null;
  prerelease: boolean;
  draft: boolean;
  assets: GitHubAsset[];
}

export const RELEASE_CACHE_TAG = "latest-release";

export function getRepoConfig() {
  const owner = process.env.GITHUB_OWNER || "MernDevelopers1";
  const repo = process.env.GITHUB_REPO || "DownloadForge";
  return {
    owner,
    repo,
    repoUrl: `https://github.com/${owner}/${repo}`,
    releasesUrl: `https://github.com/${owner}/${repo}/releases`,
  };
}

function githubHeaders(): HeadersInit {
  const headers: Record<string, string> = {
    Accept: "application/vnd.github+json",
    "User-Agent": "DownloadForge-Website/1.0",
    "X-GitHub-Api-Version": "2022-11-28",
  };
  if (process.env.GITHUB_TOKEN) {
    headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  }
  return headers;
}

export function parseSha256Sums(content: string): Map<string, string> {
  const map = new Map<string, string>();
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    const match = /^([a-fA-F0-9]{64})\s+\*?(.+)$/.exec(line);
    if (!match) continue;
    const hash = match[1].toLowerCase();
    const filename = match[2].trim().split("/").pop() ?? match[2].trim();
    map.set(filename, hash);
  }
  return map;
}

function toAsset(asset: GitHubAsset | undefined, sums: Map<string, string>): ReleaseAsset | null {
  if (!asset) return null;
  return {
    name: asset.name,
    url: asset.browser_download_url,
    size: typeof asset.size === "number" ? asset.size : null,
    sha256: sums.get(asset.name) ?? null,
  };
}

export function classifyGitHubRelease(
  release: GitHubRelease,
  sums: Map<string, string> = new Map(),
): ReleaseManifest {
  const list = release.assets ?? [];
  const find = (re: RegExp) => list.find((a) => re.test(a.name));

  // Prefer signed release APK over unsigned or debug APK
  const androidArm64 =
    find(/arm64-v8a-release\.apk$/i) ??
    find(/arm64-v8a-release-unsigned\.apk$/i) ??
    find(/arm64-v8a-debug\.apk$/i);
  const androidX64 =
    find(/x86_64-release\.apk$/i) ??
    find(/x86_64-release-unsigned\.apk$/i) ??
    find(/x86_64-debug\.apk$/i);

  const checksumAsset = find(/^SHA256SUMS(\.txt)?$/i);
  const totalDownloads = list
    .filter((a) => !/^(SHA256SUMS(\.txt)?|release-manifest\.json)$/i.test(a.name))
    .reduce((sum, a) => sum + (typeof a.download_count === "number" ? a.download_count : 0), 0);

  return {
    version: release.tag_name,
    publishedAt: release.published_at,
    releaseUrl: release.html_url,
    notes: release.body ?? "",
    isFallback: false,
    checksumsUrl: checksumAsset?.browser_download_url ?? null,
    totalDownloads,
    assets: {
      windows: {
        installer: toAsset(find(/DownloadForge-Setup-.*\.exe$/i) ?? find(/\.exe$/i), sums),
        portable: toAsset(find(/windows.*portable\.zip$/i), sums),
      },
      linux: {
        deb: toAsset(find(/\.deb$/i), sums),
        portable: toAsset(find(/linux.*portable\.tar\.gz$/i) ?? find(/\.AppImage$/i), sums),
      },
      android: {
        arm64: toAsset(androidArm64, sums),
        x64: toAsset(androidX64, sums),
      },
      extension: {
        chrome: toAsset(find(/downloadforge-chrome\.zip$/i), sums),
        edge: toAsset(find(/downloadforge-edge\.zip$/i), sums),
        firefox: toAsset(find(/downloadforge-firefox\.zip$/i), sums),
      },
    },
  };
}

export function createFallbackManifest(): ReleaseManifest {
  const { releasesUrl } = getRepoConfig();
  return {
    version: "v0.1.0",
    publishedAt: null,
    releaseUrl: releasesUrl,
    notes: "DownloadForge installers are built automatically by GitHub Actions on every v* release tag.",
    isFallback: true,
    checksumsUrl: null,
    totalDownloads: 0,
    assets: {
      windows: {
        installer: {
          name: "DownloadForge-Setup-0.1.0-x64.exe",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
        portable: {
          name: "DownloadForge-0.1.0-windows-x64-portable.zip",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
      },
      linux: {
        deb: {
          name: "downloadforge_0.1.0_amd64.deb",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
        portable: {
          name: "DownloadForge-0.1.0-linux-x86_64-portable.tar.gz",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
      },
      android: {
        arm64: {
          name: "app-arm64-v8a-release.apk",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
        x64: {
          name: "app-x86_64-release.apk",
          url: releasesUrl,
          size: null,
          sha256: null,
        },
      },
      extension: {
        chrome: { name: "downloadforge-chrome.zip", url: releasesUrl, size: null, sha256: null },
        edge: { name: "downloadforge-edge.zip", url: releasesUrl, size: null, sha256: null },
        firefox: { name: "downloadforge-firefox.zip", url: releasesUrl, size: null, sha256: null },
      },
    },
  };
}

/**
 * Fetches the latest GitHub Release for DownloadForge, preferring the
 * CI-generated `release-manifest.json` and falling back to classifying release
 * assets + parsing `SHA256SUMS`. Cached via Next.js ISR (`latest-release` tag).
 */
export async function getLatestRelease(): Promise<ReleaseManifest> {
  const { owner, repo } = getRepoConfig();
  const apiUrl = `https://api.github.com/repos/${owner}/${repo}/releases/latest`;

  try {
    const res = await fetch(apiUrl, {
      headers: githubHeaders(),
      next: { revalidate: 3600, tags: [RELEASE_CACHE_TAG] },
    });

    if (!res.ok) {
      return createFallbackManifest();
    }

    const release = (await res.json()) as GitHubRelease;

    // 1. Check for CI-generated release-manifest.json first
    const manifestAsset = release.assets?.find((a) => a.name === "release-manifest.json");
    if (manifestAsset) {
      try {
        const mRes = await fetch(manifestAsset.browser_download_url, {
          headers: { "User-Agent": "DownloadForge-Website/1.0" },
          next: { revalidate: 3600, tags: [RELEASE_CACHE_TAG] },
        });
        if (mRes.ok) {
          const parsed = (await mRes.json()) as Partial<ReleaseManifest>;
          if (parsed.version && parsed.assets) {
            const classified = classifyGitHubRelease(release);
            return {
              ...classified,
              ...parsed,
              totalDownloads: classified.totalDownloads,
              releaseUrl: release.html_url,
              notes: release.body ?? parsed.notes ?? "",
              isFallback: false,
            };
          }
        }
      } catch {
        // Fall through to standard asset classification
      }
    }

    // 2. Otherwise fetch SHA256SUMS if attached and classify assets by filename
    const sums = new Map<string, string>();
    const sumsAsset = release.assets?.find((a) => /^SHA256SUMS(\.txt)?$/i.test(a.name));
    if (sumsAsset) {
      try {
        const sRes = await fetch(sumsAsset.browser_download_url, {
          headers: { "User-Agent": "DownloadForge-Website/1.0" },
          next: { revalidate: 3600, tags: [RELEASE_CACHE_TAG] },
        });
        if (sRes.ok) {
          const parsedSums = parseSha256Sums(await sRes.text());
          for (const [k, v] of parsedSums) sums.set(k, v);
        }
      } catch {
        // Non-fatal: checksums remain null
      }
    }

    return classifyGitHubRelease(release, sums);
  } catch {
    return createFallbackManifest();
  }
}

export async function getChangelog(limit = 15): Promise<ChangelogEntry[]> {
  const { owner, repo } = getRepoConfig();
  const apiUrl = `https://api.github.com/repos/${owner}/${repo}/releases?per_page=${limit}`;

  try {
    const res = await fetch(apiUrl, {
      headers: githubHeaders(),
      next: { revalidate: 3600, tags: [RELEASE_CACHE_TAG] },
    });
    if (!res.ok) return [];
    const list = (await res.json()) as GitHubRelease[];
    return list
      .filter((r) => !r.draft)
      .map((r) => ({
        tag: r.tag_name,
        name: r.name || r.tag_name,
        publishedAt: r.published_at ?? "",
        url: r.html_url,
        body: r.body ?? "",
        prerelease: r.prerelease,
        assetCount: r.assets?.length ?? 0,
      }));
  } catch {
    return [];
  }
}

export function formatBytes(bytes: number | null): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return "Latest build";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex++;
  }
  return `${value.toFixed(value >= 100 || unitIndex === 0 ? 0 : 1)} ${units[unitIndex]}`;
}

export function formatDownloadCount(count: number): string {
  if (!Number.isFinite(count) || count <= 0) return "0 downloads";
  if (count === 1) return "1 download";
  if (count < 1000) return `${count.toLocaleString("en-US")} downloads`;
  if (count < 1_000_000) {
    const k = count / 1000;
    return `${k >= 100 ? Math.round(k) : k.toFixed(1).replace(/\.0$/, "")}K downloads`;
  }
  const m = count / 1_000_000;
  return `${m.toFixed(1).replace(/\.0$/, "")}M downloads`;
}
