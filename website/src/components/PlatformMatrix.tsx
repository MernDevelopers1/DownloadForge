"use client";

import { useState } from "react";
import {
  Check,
  Copy,
  Download,
  Globe,
  Info,
  Monitor,
  ShieldCheck,
  Smartphone,
  Terminal,
} from "lucide-react";
import {
  formatBytes,
  formatDownloadCount,
  type ReleaseAsset,
  type ReleaseManifest,
} from "@/lib/releases";

type TabId = "windows" | "linux" | "android" | "extension";

interface DownloadCardProps {
  title: string;
  subtitle: string;
  href: string;
  asset: ReleaseAsset | null;
  primary?: boolean;
  cliSnippet?: string;
  note?: string;
}

function DownloadItemCard({
  title,
  subtitle,
  href,
  asset,
  primary,
  cliSnippet,
  note,
}: DownloadCardProps) {
  const [copiedHash, setCopiedHash] = useState(false);
  const [copiedCli, setCopiedCli] = useState(false);

  async function copy(text: string, which: "hash" | "cli") {
    try {
      await navigator.clipboard.writeText(text);
      if (which === "hash") {
        setCopiedHash(true);
        setTimeout(() => setCopiedHash(false), 1800);
      } else {
        setCopiedCli(true);
        setTimeout(() => setCopiedCli(false), 1800);
      }
    } catch {
      // ignore
    }
  }

  return (
    <div className="flex flex-col justify-between rounded-[var(--df-radius-card)] border border-border bg-canvas-deep p-5">
      <div>
        <div className="flex items-start justify-between gap-2">
          <div>
            <h4 className="text-base font-semibold text-fg">{title}</h4>
            <p className="mt-1 text-xs text-muted">{subtitle}</p>
          </div>
          {primary && (
            <span className="shrink-0 rounded-full bg-selection px-2.5 py-0.5 text-[11px] font-semibold text-active">
              Recommended
            </span>
          )}
        </div>

        <div className="mt-4 rounded-lg border border-border/80 bg-surface px-3 py-2 font-mono text-xs text-muted">
          <div className="truncate text-fg">{asset?.name ?? "See GitHub Releases"}</div>
          <div className="mt-1 flex items-center justify-between text-[11px]">
            <span>{formatBytes(asset?.size ?? null)}</span>
            {asset?.sha256 ? (
              <button
                type="button"
                onClick={() => copy(asset.sha256!, "hash")}
                className="inline-flex items-center gap-1 text-active hover:underline"
              >
                <ShieldCheck className="h-3 w-3 text-success" />
                <span>{copiedHash ? "Copied SHA-256" : `SHA-256: ${asset.sha256.slice(0, 8)}…`}</span>
              </button>
            ) : (
              <span>Verified via SHA256SUMS</span>
            )}
          </div>
        </div>

        {cliSnippet && (
          <div className="mt-3 flex items-center justify-between gap-2 rounded-lg border border-border/70 bg-canvas px-3 py-2 font-mono text-[11px] text-muted">
            <code className="truncate">{cliSnippet}</code>
            <button
              type="button"
              onClick={() => copy(cliSnippet, "cli")}
              className="shrink-0 text-muted hover:text-fg"
              title="Copy command"
            >
              {copiedCli ? <Check className="h-3.5 w-3.5 text-success" /> : <Copy className="h-3.5 w-3.5" />}
            </button>
          </div>
        )}

        {note && (
          <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-border/70 bg-surface/60 px-3 py-2 text-[11px] leading-relaxed text-muted">
            <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-active" />
            <span>{note}</span>
          </p>
        )}
      </div>

      <a
        href={href}
        className={`mt-5 inline-flex h-10 w-full items-center justify-center gap-2 rounded-[var(--df-radius-control)] text-sm font-semibold transition-all ${
          primary
            ? "df-cta-primary"
            : "border border-border bg-surface text-fg hover:bg-raised"
        }`}
      >
        <Download className="h-4 w-4" />
        <span>Download</span>
      </a>
    </div>
  );
}

export function PlatformMatrix({
  defaultTab,
  release,
}: {
  defaultTab: "windows" | "linux" | "android";
  release: ReleaseManifest;
}) {
  const [tab, setTab] = useState<TabId>(defaultTab);
  const link = (slug: string) =>
    release.isFallback ? release.releaseUrl : `/download/${slug}`;

  const tabs: { id: TabId; label: string; icon: React.ReactNode }[] = [
    { id: "windows", label: "Windows", icon: <Monitor className="h-4 w-4" /> },
    { id: "linux", label: "Linux", icon: <Terminal className="h-4 w-4" /> },
    { id: "android", label: "Android", icon: <Smartphone className="h-4 w-4" /> },
    { id: "extension", label: "Browser Extension", icon: <Globe className="h-4 w-4" /> },
  ];

  return (
    <div id="all-platforms" className="df-card p-5 sm:p-6">
      <div className="flex flex-wrap items-center justify-between gap-4 border-b border-border pb-4">
        <div>
          <h3 className="text-xl font-semibold text-fg">All Platforms & Installers</h3>
          <p className="mt-1 text-sm text-muted">
            Release <span className="font-mono text-fg">{release.version}</span>
            {release.totalDownloads > 0 && (
              <>
                {" "}• <span className="font-mono text-fg">{formatDownloadCount(release.totalDownloads)}</span>
              </>
            )}{" "}
            • Built automatically from source via GitHub Actions
          </p>
        </div>

        <div className="flex flex-wrap gap-1.5 rounded-[var(--df-radius-control)] border border-border bg-canvas-deep p-1">
          {tabs.map((t) => {
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                  active
                    ? "bg-primary text-on-primary shadow-sm"
                    : "text-muted hover:bg-raised hover:text-fg"
                }`}
              >
                {t.icon}
                <span>{t.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="mt-5 grid gap-4 md:grid-cols-2 lg:grid-cols-3">
        {tab === "windows" && (
          <>
            <DownloadItemCard
              title="Windows x64 Installer (.exe)"
              subtitle="NSIS Setup • Registers native messaging bridge, Start Menu & uninstaller. Includes Qt 6, FFmpeg & yt-dlp."
              href={link("windows")}
              asset={release.assets.windows.installer}
              primary
              note="SmartScreen prompt? Click More info → Run anyway (unsigned open-source build; verify with SHA-256 above)."
            />
            <DownloadItemCard
              title="Windows x64 Portable (.zip)"
              subtitle="Zero-install archive for USB drives or locked-down workstations. Extract and run downloadforge.exe."
              href={link("windows-portable")}
              asset={release.assets.windows.portable}
            />
            <DownloadItemCard
              title="SHA256SUMS Verification"
              subtitle="Full cryptographic checksum manifest generated directly by GitHub Actions during release packaging."
              href={link("checksums")}
              asset={{
                name: "SHA256SUMS",
                url: release.checksumsUrl ?? release.releaseUrl,
                size: null,
                sha256: null,
              }}
              cliSnippet="certutil -hashfile DownloadForge-Setup-*.exe SHA256"
            />
          </>
        )}

        {tab === "linux" && (
          <>
            <DownloadItemCard
              title="Debian / Ubuntu (.deb)"
              subtitle="Native amd64 package for Ubuntu 24.04+ & Debian. Registers .desktop launcher & browser bridge."
              href={link("linux-deb")}
              asset={release.assets.linux.deb}
              primary
              cliSnippet={`sudo apt install ./${release.assets.linux.deb?.name ?? "downloadforge_amd64.deb"}`}
            />
            <DownloadItemCard
              title="Linux Portable (.tar.gz)"
              subtitle="Standalone x86_64 archive for Fedora, Arch, and other distros with Qt 6 installed."
              href={link("linux-portable")}
              asset={release.assets.linux.portable}
              cliSnippet="tar -xzf DownloadForge-*-linux-x86_64-portable.tar.gz"
            />
            <DownloadItemCard
              title="SHA256SUMS Verification"
              subtitle="Verify downloaded packages locally before installing."
              href={link("checksums")}
              asset={{
                name: "SHA256SUMS",
                url: release.checksumsUrl ?? release.releaseUrl,
                size: null,
                sha256: null,
              }}
              cliSnippet="sha256sum -c SHA256SUMS --ignore-missing"
            />
          </>
        )}

        {tab === "android" && (
          <>
            <DownloadItemCard
              title="Android ARM64-v8a (.apk)"
              subtitle="For modern Android phones & tablets. Powered by the same Rust engine via UniFFI + bundled yt-dlp."
              href={link("android-arm64")}
              asset={release.assets.android.arm64}
              primary
            />
            <DownloadItemCard
              title="Android x86_64 (.apk)"
              subtitle="For x86_64 Android tablets, Chromebooks, and emulators."
              href={link("android-x64")}
              asset={release.assets.android.x64}
            />
            <DownloadItemCard
              title="SHA256SUMS Verification"
              subtitle="Verify APK integrity prior to sideloading."
              href={link("checksums")}
              asset={{
                name: "SHA256SUMS",
                url: release.checksumsUrl ?? release.releaseUrl,
                size: null,
                sha256: null,
              }}
            />
          </>
        )}

        {tab === "extension" && (
          <>
            <DownloadItemCard
              title="Chrome / Brave (MV3 .zip)"
              subtitle="Intercepts downloads by file type, injects the floating video grabber, and talks to DownloadForge over Native Messaging."
              href={link("ext-chrome")}
              asset={release.assets.extension.chrome}
              primary
            />
            <DownloadItemCard
              title="Microsoft Edge (MV3 .zip)"
              subtitle="Identical Manifest V3 extension pre-packaged for Edge."
              href={link("ext-edge")}
              asset={release.assets.extension.edge}
            />
            <DownloadItemCard
              title="Mozilla Firefox (MV3 .zip)"
              subtitle="Firefox-compatible manifest with native messaging host ID configured."
              href={link("ext-firefox")}
              asset={release.assets.extension.firefox}
            />
          </>
        )}
      </div>
    </div>
  );
}
