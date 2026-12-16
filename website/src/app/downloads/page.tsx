import type { Metadata } from "next";
import { headers } from "next/headers";
import { ExternalLink, ShieldCheck } from "lucide-react";
import { detectSystemFromHeaders } from "@/lib/os-detect";
import { getLatestRelease } from "@/lib/releases";
import { PlatformMatrix } from "@/components/PlatformMatrix";

export const dynamic = "force-dynamic";

export const metadata: Metadata = {
  title: "Downloads",
  description:
    "Download DownloadForge installers for Windows (.exe, portable .zip), Linux (.deb, portable .tar.gz), Android (.apk), and browsers (Chrome, Edge, Firefox) with SHA-256 checksums.",
};

export default async function DownloadsPage() {
  const [reqHeaders, release] = await Promise.all([headers(), getLatestRelease()]);
  const detected = detectSystemFromHeaders(reqHeaders);

  return (
    <div className="mx-auto max-w-6xl px-4 py-12 sm:px-6 sm:py-16">
      <div className="max-w-2xl">
        <div className="inline-flex items-center gap-2 rounded-full border border-border bg-surface px-3 py-1 font-mono text-xs text-active">
          <span>Release {release.version}</span>
          <span>•</span>
          <span>Detected: {detected.label}</span>
        </div>
        <h1 className="mt-4 text-3xl font-bold tracking-tight text-fg sm:text-4xl">
          Download DownloadForge
        </h1>
        <p className="mt-3 text-base text-muted">
          Every binary is compiled in clean GitHub Actions runners and published with
          verifiable <code className="font-mono text-fg">SHA256SUMS</code>.
        </p>
      </div>

      <div className="mt-8">
        <PlatformMatrix defaultTab={detected.recommendedTab} release={release} />
      </div>

      <div className="mt-8 df-card p-6">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-start gap-3">
            <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-success" />
            <div>
              <h2 className="text-base font-semibold text-fg">
                Direct GitHub Releases Archive
              </h2>
              <p className="mt-1 text-sm text-muted">
                Need an older version, debug APK, or full source tarball? Browse all tagged
                releases directly on GitHub.
              </p>
            </div>
          </div>

          <a
            href={release.releaseUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex h-10 items-center gap-2 rounded-[var(--df-radius-control)] border border-border bg-raised px-4 text-sm font-semibold text-fg transition-colors hover:border-active/60"
          >
            <span>Open GitHub Releases</span>
            <ExternalLink className="h-4 w-4" />
          </a>
        </div>
      </div>
    </div>
  );
}
