import Link from "next/link";
import { getRepoConfig, type ReleaseManifest } from "@/lib/releases";

export function Footer({ release }: { release: ReleaseManifest }) {
  const { version, assets } = release;
  const { repoUrl, releasesUrl } = getRepoConfig();

  return (
    <footer className="mt-20 border-t border-border bg-canvas-deep">
      <div className="mx-auto grid max-w-6xl gap-8 px-4 py-12 sm:px-6 md:grid-cols-4">
        <div className="md:col-span-2">
          <div className="flex items-center gap-2.5">
            <img
              src="/media/app-logo.svg"
              alt="DownloadForge logo"
              width={28}
              height={28}
              className="h-7 w-7 rounded-md"
            />
            <span className="text-base font-semibold text-fg">DownloadForge</span>
            <span className="font-mono text-xs text-muted">{version}</span>
          </div>
          <p className="mt-3 max-w-md text-sm leading-relaxed text-muted">
            Native multi-connection download accelerator built with Rust, Tokio, C++/Qt 6,
            and Kotlin Compose. Zero Electron, zero telemetry, full SHA-256 integrity.
          </p>
        </div>

        <div>
          <h4 className="text-xs font-semibold uppercase tracking-wider text-fg">Downloads</h4>
          <ul className="mt-3 space-y-2 text-sm text-muted">
            {assets.windows.installer && (
              <li><Link href="/download/windows" className="hover:text-fg">Windows Setup (.exe)</Link></li>
            )}
            {assets.linux.deb && (
              <li><Link href="/download/linux-deb" className="hover:text-fg">Ubuntu / Debian x64 (.deb)</Link></li>
            )}
            {assets.android.arm64 && (
              <li><Link href="/download/android-arm64" className="hover:text-fg">Android ARM64 (.apk)</Link></li>
            )}
            <li>
              <Link href="/downloads" className="hover:text-fg">
                All Platforms & Checksums
              </Link>
            </li>
          </ul>
        </div>

        <div>
          <h4 className="text-xs font-semibold uppercase tracking-wider text-fg">Project</h4>
          <ul className="mt-3 space-y-2 text-sm text-muted">
            <li>
              <a href={repoUrl} target="_blank" rel="noopener noreferrer" className="hover:text-fg">
                GitHub Repository
              </a>
            </li>
            <li>
              <a href={releasesUrl} target="_blank" rel="noopener noreferrer" className="hover:text-fg">
                GitHub Releases
              </a>
            </li>
            <li>
              <Link href="/changelog" className="hover:text-fg">
                Changelog
              </Link>
            </li>
            <li>
              <a
                href={`${repoUrl}/blob/main/PRIVACY.md`}
                target="_blank"
                rel="noopener noreferrer"
                className="hover:text-fg"
              >
                Privacy Policy
              </a>
            </li>
            <li>
              <a
                href={`${repoUrl}/blob/main/NOTICES.md`}
                target="_blank"
                rel="noopener noreferrer"
                className="hover:text-fg"
              >
                Third-Party Notices
              </a>
            </li>
          </ul>
        </div>
      </div>

      <div className="border-t border-border/70">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-4 py-5 text-xs text-muted sm:px-6">
          <span>© {new Date().getFullYear()} DownloadForge Contributors.</span>
          <span>Installers served directly from GitHub Releases CDN.</span>
        </div>
      </div>
    </footer>
  );
}
