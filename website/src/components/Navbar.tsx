import Link from "next/link";
import { Github } from "lucide-react";
import { ThemeToggle } from "./ThemeToggle";
import { getRepoConfig } from "@/lib/releases";

export function Navbar({ version }: { version: string }) {
  const { repoUrl } = getRepoConfig();

  return (
    <header className="sticky top-0 z-50 border-b border-border/80 bg-canvas/85 backdrop-blur-md">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between px-4 sm:px-6">
        <Link href="/" className="flex items-center gap-2.5">
          <img
            src="/media/app-logo.svg"
            alt="DownloadForge logo"
            width={32}
            height={32}
            className="h-8 w-8 rounded-lg"
          />
          <span className="text-base font-semibold tracking-tight text-fg">
            DownloadForge
          </span>
          <span className="hidden rounded-full border border-border bg-surface px-2 py-0.5 font-mono text-[11px] font-medium text-active sm:inline-block">
            {version}
          </span>
        </Link>

        <nav className="hidden items-center gap-6 text-sm font-medium text-muted md:flex">
          <Link href="/#features" className="transition-colors hover:text-fg">
            Features
          </Link>
          <Link href="/downloads" className="transition-colors hover:text-fg">
            Downloads
          </Link>
          <Link href="/#extension" className="transition-colors hover:text-fg">
            Extension
          </Link>
          <Link href="/changelog" className="transition-colors hover:text-fg">
            Changelog
          </Link>
        </nav>

        <div className="flex items-center gap-2">
          <a
            href={repoUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex h-9 items-center gap-1.5 rounded-[var(--df-radius-control)] border border-border bg-surface px-3 text-xs font-medium text-fg transition-colors hover:bg-raised"
          >
            <Github className="h-4 w-4" />
            <span className="hidden sm:inline">GitHub</span>
          </a>
          <ThemeToggle />
        </div>
      </div>
    </header>
  );
}
