import { headers } from "next/headers";
import Link from "next/link";
import {
  ArrowRight,
  Cpu,
  Database,
  Film,
  Gauge,
  Globe,
  Layers,
  ShieldCheck,
  Smartphone,
} from "lucide-react";
import { detectSystemFromHeaders } from "@/lib/os-detect";
import { formatDownloadCount, getLatestRelease } from "@/lib/releases";
import { DownloadHeroCta } from "@/components/DownloadHeroCta";
import { SegmentVisualizerDemo } from "@/components/SegmentVisualizerDemo";
import { PlatformMatrix } from "@/components/PlatformMatrix";

export const dynamic = "force-dynamic";

const FEATURES = [
  {
    icon: Gauge,
    title: "Dynamic 32-Connection Engine",
    body: "Written in Rust & Tokio. Finished workers automatically split the slowest active byte range in real time — true IDM-style acceleration.",
  },
  {
    icon: Cpu,
    title: "100% Native C++/Qt 6 UI",
    body: "Zero Electron overhead. Instant startup, crisp system tray integration, category tree, scheduler, batch grabber, and per-connection bars.",
  },
  {
    icon: Database,
    title: "Crash-Safe SQLite WAL",
    body: "Every byte range is tracked atomically in SQLite. Pause, reboot, or survive a power cut — resume right where you left off with SHA-256 verification.",
  },
  {
    icon: Film,
    title: "HLS, DASH & Video Capture",
    body: "Sniffs streaming playlists and media elements, downloads .ts segments in parallel, and muxes lossless MP4/MKV via FFmpeg & yt-dlp.",
  },
  {
    icon: Globe,
    title: "Manifest V3 Browser Bridge",
    body: "First-class extension for Chrome, Edge, Brave, and Firefox with a floating video grabber, cookie forwarding, and 4-byte LE Native Messaging.",
  },
  {
    icon: Smartphone,
    title: "Android App (Kotlin + UniFFI)",
    body: "The exact same Rust download core on Android with share-to-download, bundled yt-dlp, pause-all notifications, and home-screen widgets.",
  },
];

export default async function HomePage() {
  const [reqHeaders, release] = await Promise.all([headers(), getLatestRelease()]);
  const detectedSystem = detectSystemFromHeaders(reqHeaders);

  const jsonLd = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "DownloadForge",
    operatingSystem: "Windows, Linux, Android",
    applicationCategory: "UtilitiesApplication",
    softwareVersion: release.version,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
  };

  return (
    <>
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{ __html: JSON.stringify(jsonLd) }}
      />

      {/* HERO SECTION */}
      <section className="df-hero-grid border-b border-border/70">
        <div className="mx-auto grid max-w-6xl items-center gap-10 px-4 py-14 sm:px-6 lg:grid-cols-12 lg:py-20">
          <div className="lg:col-span-6">
            <div className="inline-flex flex-wrap items-center gap-2 rounded-full border border-border bg-surface/90 px-3 py-1 text-xs font-medium text-muted">
              <span className="h-2 w-2 rounded-full bg-success" />
              <span className="font-mono text-fg">{release.version}</span>
              {release.totalDownloads > 0 && (
                <>
                  <span>•</span>
                  <span className="font-mono text-fg">
                    {formatDownloadCount(release.totalDownloads)}
                  </span>
                </>
              )}
              <span>•</span>
              <span>
                Detected:{" "}
                <strong className="text-active">{detectedSystem.label}</strong>
              </span>
            </div>

            <h1 className="mt-5 text-4xl font-bold tracking-tight text-fg sm:text-5xl lg:text-[3.25rem] lg:leading-[1.08]">
              Native download speed.{" "}
              <span className="text-active">Zero compromises.</span>
            </h1>

            <p className="mt-4 max-w-xl text-base leading-relaxed text-muted sm:text-lg">
              DownloadForge is an original, high-performance download manager in the spirit of
              IDM. Powered by a Rust &amp; Tokio dynamic-chunk engine with native Qt 6 desktop
              and Kotlin Android apps.
            </p>

            <div className="mt-7">
              <DownloadHeroCta initialSystem={detectedSystem} release={release} />
            </div>
          </div>

          {/* RIGHT: REAL DESKTOP SCREENSHOT (DARK/LIGHT SYNCED) */}
          <div className="lg:col-span-6">
            <div className="df-card overflow-hidden p-2">
              <div className="flex items-center justify-between border-b border-border/70 px-3 py-2 text-xs text-muted">
                <div className="flex items-center gap-1.5">
                  <span className="h-2.5 w-2.5 rounded-full bg-danger/80" />
                  <span className="h-2.5 w-2.5 rounded-full bg-warning/80" />
                  <span className="h-2.5 w-2.5 rounded-full bg-success/80" />
                  <span className="ml-2 font-mono text-[11px] text-fg">
                    DownloadForge — Native Qt 6 Desktop
                  </span>
                </div>
                <span className="font-mono text-[11px] text-active">32 conn max</span>
              </div>

              <div className="relative bg-canvas-deep">
                <img
                  src="/media/p4_mainwindow_dark.png"
                  alt="DownloadForge desktop application main window in dark mode"
                  className="df-img-dark h-auto w-full object-cover"
                />
                <img
                  src="/media/p4_mainwindow_light.png"
                  alt="DownloadForge desktop application main window in light mode"
                  className="df-img-light h-auto w-full object-cover"
                />
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* ALL PLATFORMS & OS INSTALLERS */}
      <section className="mx-auto max-w-6xl px-4 py-14 sm:px-6 sm:py-16">
        <PlatformMatrix defaultTab={detectedSystem.recommendedTab} release={release} />
      </section>

      {/* INTERACTIVE DYNAMIC SEGMENTATION VISUALIZER */}
      <section className="mx-auto max-w-6xl px-4 py-8 sm:px-6">
        <SegmentVisualizerDemo />
      </section>

      {/* CORE CAPABILITIES BENTO GRID */}
      <section id="features" className="mx-auto max-w-6xl px-4 py-14 sm:px-6 sm:py-20">
        <div className="max-w-2xl">
          <div className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-active">
            <Layers className="h-4 w-4" />
            <span>Engineered for Throughput</span>
          </div>
          <h2 className="mt-2 text-3xl font-bold tracking-tight text-fg sm:text-4xl">
            Every IDM workflow, rebuilt natively.
          </h2>
          <p className="mt-3 text-base text-muted">
            One shared Rust core powers desktop and mobile with identical protocol handling,
            rate limiting, and crash recovery.
          </p>
        </div>

        <div className="mt-10 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {FEATURES.map((item) => {
            const Icon = item.icon;
            return (
              <div key={item.title} className="df-card flex flex-col p-6">
                <div className="inline-flex h-10 w-10 items-center justify-center rounded-[var(--df-radius-control)] bg-selection text-active">
                  <Icon className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-base font-semibold text-fg">{item.title}</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted">{item.body}</p>
              </div>
            );
          })}
        </div>
      </section>

      {/* DESKTOP PROGRESS + ANDROID SHOWCASE */}
      <section className="border-y border-border/70 bg-canvas-deep/70 py-14 sm:py-20">
        <div className="mx-auto grid max-w-6xl items-center gap-8 px-4 sm:px-6 lg:grid-cols-12">
          <div className="lg:col-span-7">
            <h2 className="text-2xl font-bold tracking-tight text-fg sm:text-3xl">
              Per-connection progress &amp; mobile companion
            </h2>
            <p className="mt-3 max-w-xl text-sm leading-relaxed text-muted sm:text-base">
              Inspect every active byte range in real time on desktop, or queue downloads on
              the go with the native Android app built on the exact same Rust engine.
            </p>
            <div className="mt-6 df-card overflow-hidden p-2">
              <img
                src="/media/p4_progress_dialog_dark.png"
                alt="DownloadForge transfer progress dialog dark theme"
                className="df-img-dark h-auto w-full rounded-lg"
              />
              <img
                src="/media/p4_progress_dialog_light.png"
                alt="DownloadForge transfer progress dialog light theme"
                className="df-img-light h-auto w-full rounded-lg"
              />
            </div>
          </div>

          <div className="flex justify-center lg:col-span-5">
            <div className="df-card w-full max-w-[280px] overflow-hidden p-2">
              <img
                src="/media/downloads_dark.png"
                alt="DownloadForge Android downloads screen dark theme"
                className="df-img-dark h-auto w-full rounded-xl"
              />
              <img
                src="/media/downloads_light.png"
                alt="DownloadForge Android downloads screen light theme"
                className="df-img-light h-auto w-full rounded-xl"
              />
            </div>
          </div>
        </div>
      </section>

      {/* BROWSER EXTENSION + VERIFICATION BAND */}
      <section id="extension" className="mx-auto max-w-6xl px-4 py-14 sm:px-6 sm:py-20">
        <div className="df-card grid items-center gap-8 p-6 sm:p-10 lg:grid-cols-12">
          <div className="lg:col-span-7">
            <div className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-active">
              <ShieldCheck className="h-4 w-4 text-success" />
              <span>Seamless Browser Capture</span>
            </div>
            <h2 className="mt-2 text-2xl font-bold tracking-tight text-fg sm:text-3xl">
              Automatic handoff from Chrome, Edge, Brave &amp; Firefox
            </h2>
            <p className="mt-3 text-sm leading-relaxed text-muted sm:text-base">
              The Manifest V3 extension intercepts downloads by file type, forwards authenticated
              session cookies safely over local Native Messaging IPC, and adds a floating
              &ldquo;Download this video&rdquo; quality picker directly onto media players.
            </p>
            <div className="mt-6 flex flex-wrap gap-3">
              <Link
                href="/downloads"
                className="df-cta-primary inline-flex h-11 items-center gap-2 px-5 text-sm font-semibold"
              >
                <span>Get Extension &amp; Installers</span>
                <ArrowRight className="h-4 w-4" />
              </Link>
              <Link
                href="/changelog"
                className="inline-flex h-11 items-center gap-2 rounded-[var(--df-radius-control)] border border-border bg-surface px-5 text-sm font-semibold text-fg transition-colors hover:bg-raised"
              >
                <span>View Release Notes</span>
              </Link>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 lg:col-span-5">
            {[
              { name: "Google Chrome", desc: "MV3 + Native Host" },
              { name: "Brave Browser", desc: "Chromium MV3" },
              { name: "Microsoft Edge", desc: "Chromium MV3" },
              { name: "Mozilla Firefox", desc: "WebExtension MV3" },
            ].map((b) => (
              <div
                key={b.name}
                className="rounded-[var(--df-radius-control)] border border-border bg-canvas-deep p-4"
              >
                <div className="text-sm font-semibold text-fg">{b.name}</div>
                <div className="mt-1 font-mono text-xs text-muted">{b.desc}</div>
              </div>
            ))}
          </div>
        </div>
      </section>
    </>
  );
}
