import { NextResponse } from "next/server";
import { getLatestRelease, getRepoConfig } from "@/lib/releases";

export const dynamic = "force-dynamic";

type PlatformSlug =
  | "windows"
  | "windows-portable"
  | "linux"
  | "linux-deb"
  | "linux-portable"
  | "android"
  | "android-arm64"
  | "android-x64"
  | "ext-chrome"
  | "ext-edge"
  | "ext-firefox"
  | "checksums";

export async function GET(
  _request: Request,
  context: { params: Promise<{ platform: string }> },
) {
  const { platform } = await context.params;
  const slug = platform.toLowerCase() as PlatformSlug;
  const release = await getLatestRelease();
  const { releasesUrl } = getRepoConfig();

  const targetBySlug: Record<PlatformSlug, string | null> = {
    windows: release.assets.windows.installer?.url ?? null,
    "windows-portable": release.assets.windows.portable?.url ?? null,
    linux: release.assets.linux.deb?.url ?? null,
    "linux-deb": release.assets.linux.deb?.url ?? null,
    "linux-portable": release.assets.linux.portable?.url ?? null,
    android: release.assets.android.arm64?.url ?? null,
    "android-arm64": release.assets.android.arm64?.url ?? null,
    "android-x64": release.assets.android.x64?.url ?? null,
    "ext-chrome": release.assets.extension.chrome?.url ?? null,
    "ext-edge": release.assets.extension.edge?.url ?? null,
    "ext-firefox": release.assets.extension.firefox?.url ?? null,
    checksums: release.checksumsUrl ?? null,
  };

  const target = targetBySlug[slug] ?? release.releaseUrl ?? releasesUrl;
  return NextResponse.redirect(target, { status: 302 });
}
