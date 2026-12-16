import type { Metadata } from "next";
import { ExternalLink, Tag } from "lucide-react";
import { getChangelog, getRepoConfig } from "@/lib/releases";

export const metadata: Metadata = {
  title: "Changelog",
  description: "Release history and notes for DownloadForge.",
};

export default async function ChangelogPage() {
  const entries = await getChangelog(15);
  const { releasesUrl } = getRepoConfig();

  return (
    <div className="mx-auto max-w-4xl px-4 py-12 sm:px-6 sm:py-16">
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-border pb-6">
        <div>
          <h1 className="text-3xl font-bold tracking-tight text-fg sm:text-4xl">Changelog</h1>
          <p className="mt-2 text-base text-muted">
            Synced automatically from GitHub Releases on every <code className="font-mono text-fg">v*</code> tag.
          </p>
        </div>
        <a
          href={releasesUrl}
          target="_blank"
          rel="noopener noreferrer"
          className="inline-flex h-9 items-center gap-1.5 rounded-[var(--df-radius-control)] border border-border bg-surface px-3.5 text-xs font-semibold text-fg hover:bg-raised"
        >
          <span>GitHub Releases</span>
          <ExternalLink className="h-3.5 w-3.5" />
        </a>
      </div>

      {entries.length === 0 ? (
        <div className="mt-8 df-card p-8 text-center">
          <p className="text-base font-medium text-fg">No published GitHub Releases yet.</p>
          <p className="mt-2 text-sm text-muted">
            Push a tag like <code className="font-mono text-active">git tag v0.1.0 &amp;&amp; git push origin v0.1.0</code>{" "}
            and GitHub Actions will automatically build all installers and populate this page.
          </p>
        </div>
      ) : (
        <div className="mt-8 space-y-6">
          {entries.map((entry) => (
            <article key={entry.tag} className="df-card p-6">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border/70 pb-4">
                <div className="flex items-center gap-2.5">
                  <span className="inline-flex items-center gap-1.5 rounded-full bg-selection px-3 py-1 font-mono text-xs font-semibold text-active">
                    <Tag className="h-3.5 w-3.5" />
                    {entry.tag}
                  </span>
                  <h2 className="text-lg font-semibold text-fg">{entry.name}</h2>
                  {entry.prerelease && (
                    <span className="rounded-full bg-warning-bg px-2 py-0.5 text-[11px] font-semibold text-warning">
                      Pre-release
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-3 text-xs text-muted">
                  {entry.publishedAt && (
                    <time dateTime={entry.publishedAt}>
                      {new Date(entry.publishedAt).toLocaleDateString("en-US", {
                        year: "numeric",
                        month: "short",
                        day: "numeric",
                      })}
                    </time>
                  )}
                  <a
                    href={entry.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1 font-medium text-active hover:underline"
                  >
                    <span>Assets ({entry.assetCount})</span>
                    <ExternalLink className="h-3 w-3" />
                  </a>
                </div>
              </div>

              <div className="mt-4 whitespace-pre-wrap font-mono text-xs leading-relaxed text-muted">
                {entry.body || "Automated release built by GitHub Actions."}
              </div>
            </article>
          ))}
        </div>
      )}
    </div>
  );
}
