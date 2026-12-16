import { revalidatePath, revalidateTag } from "next/cache";
import { NextResponse } from "next/server";
import { timingSafeEqual } from "node:crypto";
import { RELEASE_CACHE_TAG } from "@/lib/releases";

function safeCompare(a: string, b: string): boolean {
  const bufA = Buffer.from(a);
  const bufB = Buffer.from(b);
  if (bufA.length !== bufB.length) return false;
  return timingSafeEqual(bufA, bufB);
}

/**
 * Called by `.github/workflows/packages.yml` right after publishing a GitHub Release.
 * Immediately purges the cached release manifest so visitors get the new installers in seconds.
 */
export async function POST(request: Request) {
  const expected = process.env.REVALIDATE_SECRET || process.env.VERCEL_REVALIDATE_SECRET;
  if (!expected) {
    return NextResponse.json(
      { ok: false, error: "REVALIDATE_SECRET is not configured on the server." },
      { status: 503 },
    );
  }

  const provided =
    request.headers.get("x-revalidate-secret") ??
    request.headers.get("authorization")?.replace(/^Bearer\s+/i, "") ??
    "";

  if (!provided || !safeCompare(provided, expected)) {
    return NextResponse.json({ ok: false, error: "Unauthorized" }, { status: 401 });
  }

  revalidateTag(RELEASE_CACHE_TAG);
  revalidatePath("/");
  revalidatePath("/downloads");
  revalidatePath("/changelog");

  return NextResponse.json({
    ok: true,
    revalidatedTag: RELEASE_CACHE_TAG,
    revalidatedAt: new Date().toISOString(),
  });
}
