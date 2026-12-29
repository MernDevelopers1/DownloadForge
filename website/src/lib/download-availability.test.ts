import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { DownloadHeroCta } from "@/components/DownloadHeroCta";
import { PlatformMatrix } from "@/components/PlatformMatrix";
import { detectSystemFromUserAgent } from "./os-detect";
import { createFallbackManifest, getLatestRelease } from "./releases";

afterEach(() => vi.unstubAllGlobals());

it("rejects stale metadata advertising unsigned or missing files", async () => {
  const stale = createFallbackManifest();
  stale.assets.android.arm64 = { name: "app-arm64-v8a-release-unsigned.apk", size: 42, url: "bad", sha256: null };
  vi.stubGlobal("fetch", vi.fn()
    .mockResolvedValueOnce(Response.json({
      tag_name: "v1", assets: [{ name: "release-manifest.json", browser_download_url: "fixture" }],
    }))
    .mockResolvedValueOnce(Response.json(stale)));
  const release = await getLatestRelease();
  expect(release.isFallback).toBe(false);
  expect(release.assets.android.arm64).toBeNull();
});

it("only links the published installer, without portable or checksum buttons", () => {
  const release = createFallbackManifest();
  release.isFallback = false;
  release.assets.windows.installer = {name: "setup.exe", url: "fixture", size: 3, sha256: null};
  const hero = renderToStaticMarkup(createElement(DownloadHeroCta, {
    initialSystem: detectSystemFromUserAgent("Windows"), release,
  }));
  const matrix = renderToStaticMarkup(createElement(PlatformMatrix, {defaultTab: "windows", release}));
  for (const html of [hero, matrix]) {
    expect(html).toContain('href="/download/windows"');
    expect(html).not.toContain("/download/windows-portable");
    expect(html).not.toContain("/download/checksums");
  }
});

it("does not advertise unavailable APKs or Linux x64 on ARM", () => {
  const release = createFallbackManifest();
  release.isFallback = false;
  release.assets.linux.deb = {name: "amd64.deb", url: "fixture", size: 3, sha256: null};
  for (const ua of ["Linux aarch64", "Android arm64"]) {
    const html = renderToStaticMarkup(createElement(DownloadHeroCta, {
      initialSystem: detectSystemFromUserAgent(ua), release,
    }));
    expect(html).not.toContain('href="/download/');
    expect(html).toContain("View available builds");
  }
  const matrix = renderToStaticMarkup(createElement(PlatformMatrix, {defaultTab: "android", release}));
  expect(matrix).not.toContain('href="/download/');
});
