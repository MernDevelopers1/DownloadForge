"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  Info,
  Monitor,
  ShieldCheck,
  Smartphone,
  Terminal,
} from "lucide-react";
import {
  buildSystemFromClientHints,
  type DetectedSystem,
} from "@/lib/os-detect";
import { formatBytes, type ReleaseAsset, type ReleaseManifest } from "@/lib/releases";

interface NavigatorUAData {
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{
    platform?: string;
    architecture?: string;
  }>;
}

interface PrimaryRecommendation {
  buttonLabel: string;
  subLabel: string;
  downloadHref: string;
  asset: ReleaseAsset | null;
  secondaryLabel: string | null;
  secondaryHref: string | null;
  badgeIcon: "windows" | "linux" | "android";
}

function getRecommendation(
  system: DetectedSystem,
  release: ReleaseManifest,
): PrimaryRecommendation {
  if (system.platform === "linux") {
    const deb = release.assets.linux.deb;
    return {
      buttonLabel: "Download for Linux (.deb)",
      subLabel: "Ubuntu 24.04+ / Debian x86_64 • Native Qt 6 + Rust Engine",
      downloadHref: release.isFallback ? release.releaseUrl : "/download/linux-deb",
      asset: deb,
      secondaryLabel: "Portable .tar.gz",
      secondaryHref: release.isFallback ? release.releaseUrl : "/download/linux-portable",
      badgeIcon: "linux",
    };
  }

  if (system.platform === "android") {
    const isX64 = system.arch === "x64";
    const apk = isX64 ? release.assets.android.x64 : release.assets.android.arm64;
    return {
      buttonLabel: isX64 ? "Download for Android (x86_64)" : "Download for Android (.apk)",
      subLabel: isX64
        ? "Android x86_64 • Kotlin Compose + Rust UniFFI"
        : "Android ARM64-v8a • Kotlin Compose + Rust UniFFI",
      downloadHref: release.isFallback
        ? release.releaseUrl
        : isX64
          ? "/download/android-x64"
          : "/download/android-arm64",
      asset: apk,
      secondaryLabel: isX64 ? "ARM64-v8a APK" : "x86_64 APK",
      secondaryHref: release.isFallback
        ? release.releaseUrl
        : isX64
          ? "/download/android-arm64"
          : "/download/android-x64",
      badgeIcon: "android",
    };
  }

  // Default & Windows
  const exe = release.assets.windows.installer;
  return {
    buttonLabel: "Download for Windows (64-bit)",
    subLabel: "Windows 10/11 x64 • Bundles Qt 6, FFmpeg, yt-dlp & Browser Bridge",
    downloadHref: release.isFallback ? release.releaseUrl : "/download/windows",
    asset: exe,
    secondaryLabel: "Portable .zip",
    secondaryHref: release.isFallback ? release.releaseUrl : "/download/windows-portable",
    badgeIcon: "windows",
  };
}

export function DownloadHeroCta({
  initialSystem,
  release,
}: {
  initialSystem: DetectedSystem;
  release: ReleaseManifest;
}) {
  const [system, setSystem] = useState<DetectedSystem>(initialSystem);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    const nav = navigator as Navigator & { userAgentData?: NavigatorUAData };
    if (!nav.userAgentData?.getHighEntropyValues) return;

    let cancelled = false;
    nav.userAgentData
      .getHighEntropyValues(["platform", "architecture"])
      .then((values) => {
        if (cancelled) return;
        const refined = buildSystemFromClientHints(
          values.platform ?? nav.userAgentData?.platform ?? "",
          values.architecture ?? "",
          navigator.userAgent,
        );
        if (refined.platform !== "unknown") {
          setSystem(refined);
        }
      })
      .catch(() => {
        // Keep SSR detection
      });

    return () => {
      cancelled = true;
    };
  }, []);

  const rec = getRecommendation(system, release);
  const sha = rec.asset?.sha256 ?? null;

  async function copySha() {
    if (!sha) return;
    try {
      await navigator.clipboard.writeText(sha);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard unavailable
    }
  }

  return (
    <div className="space-y-4">
      {!system.isSupported && (
        <div className="rounded-[var(--df-radius-control)] border border-warning/35 bg-warning-bg px-4 py-3 text-sm text-warning">
          <strong>{system.label}</strong> native installers are planned for a future release.
          You can still grab Windows, Linux, or Android builds below, or follow progress on GitHub.
        </div>
      )}

      <div className="flex flex-wrap items-center gap-3">
        <a
          href={rec.downloadHref}
          className="df-cta-primary inline-flex min-h-14 items-center gap-3 px-6 py-3.5 text-base font-semibold"
        >
          <Download className="h-5 w-5 shrink-0" />
          <span className="flex flex-col text-left leading-tight">
            <span>{rec.buttonLabel}</span>
            <span className="font-mono text-[11px] font-normal opacity-90">
              {release.version} • {formatBytes(rec.asset?.size ?? null)}
              {release.isFallback ? " • GitHub Releases" : ""}
            </span>
          </span>
        </a>

        {rec.secondaryLabel && rec.secondaryHref && (
          <a
            href={rec.secondaryHref}
            className="inline-flex min-h-14 items-center gap-2 rounded-[var(--df-radius-control)] border border-border bg-surface px-4 text-sm font-medium text-fg transition-colors hover:bg-raised"
          >
            <span>{rec.secondaryLabel}</span>
            <ExternalLink className="h-3.5 w-3.5 text-muted" />
          </a>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-muted">
        <span className="inline-flex items-center gap-1.5">
          {rec.badgeIcon === "linux" && <Terminal className="h-3.5 w-3.5 text-active" />}
          {rec.badgeIcon === "android" && <Smartphone className="h-3.5 w-3.5 text-active" />}
          {rec.badgeIcon === "windows" && <Monitor className="h-3.5 w-3.5 text-active" />}
          <span>{rec.subLabel}</span>
        </span>
      </div>

      <div className="flex flex-wrap items-center gap-3 pt-1 text-xs">
        {sha ? (
          <button
            type="button"
            onClick={copySha}
            className="inline-flex items-center gap-1.5 rounded-md border border-border bg-canvas-deep px-2.5 py-1 font-mono text-[11px] text-muted transition-colors hover:border-active/50 hover:text-fg"
            title="Copy SHA-256 checksum"
          >
            <ShieldCheck className="h-3.5 w-3.5 text-success" />
            <span>
              SHA-256: {sha.slice(0, 12)}…{sha.slice(-8)}
            </span>
            {copied ? (
              <Check className="h-3 w-3 text-success" />
            ) : (
              <Copy className="h-3 w-3" />
            )}
          </button>
        ) : (
          <span className="inline-flex items-center gap-1.5 rounded-md border border-border bg-canvas-deep px-2.5 py-1 font-mono text-[11px] text-muted">
            <ShieldCheck className="h-3.5 w-3.5 text-success" />
            <span>SHA256SUMS published with every GitHub Release</span>
          </span>
        )}

        <Link
          href="#all-platforms"
          className="font-medium text-active underline-offset-4 hover:underline"
        >
          All platforms & checksums ↓
        </Link>
      </div>

      {rec.badgeIcon === "windows" && (
        <p className="inline-flex items-start gap-1.5 text-xs leading-relaxed text-muted">
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-active" />
          <span>
            Windows SmartScreen prompt? Click <strong className="text-fg">More info</strong> →{" "}
            <strong className="text-fg">Run anyway</strong> (open-source build, SHA-256 verified).
          </span>
        </p>
      )}
    </div>
  );
}
