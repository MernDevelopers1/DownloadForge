import { describe, expect, it } from "vitest";
import {
  buildSystemFromClientHints,
  detectSystemFromHeaders,
  detectSystemFromUserAgent,
} from "./os-detect";

function makeHeaders(map: Record<string, string>) {
  const lower = new Map(Object.entries(map).map(([k, v]) => [k.toLowerCase(), v]));
  return {
    get: (name: string) => lower.get(name.toLowerCase()) ?? null,
  };
}

describe("OS auto-detection", () => {
  it("does not recommend Linux x64 binaries on ARM", () => {
    for (const result of [
      detectSystemFromHeaders(makeHeaders({"sec-ch-ua-platform":"Linux", "sec-ch-ua-arch":"arm"})),
      detectSystemFromUserAgent("Mozilla/5.0 (X11; Linux aarch64)"),
      buildSystemFromClientHints("Linux", "arm64", ""),
    ]) {
      expect(result.isSupported).toBe(false);
    }
  });
  it("detects Windows 11 x64 from Client Hints", () => {
    const res = detectSystemFromHeaders(
      makeHeaders({
        "Sec-CH-UA-Platform": '"Windows"',
        "Sec-CH-UA-Arch": '"x86"',
      }),
    );
    expect(res.platform).toBe("windows");
    expect(res.arch).toBe("x64");
    expect(res.isSupported).toBe(true);
    expect(res.recommendedTab).toBe("windows");
  });

  it("detects Linux x64 from Client Hints", () => {
    const res = detectSystemFromHeaders(
      makeHeaders({
        "Sec-CH-UA-Platform": '"Linux"',
        "Sec-CH-UA-Arch": '"x86"',
      }),
    );
    expect(res.platform).toBe("linux");
    expect(res.arch).toBe("x64");
    expect(res.isSupported).toBe(true);
    expect(res.recommendedTab).toBe("linux");
  });

  it("detects Android ARM64 from User-Agent fallback", () => {
    const res = detectSystemFromUserAgent(
      "Mozilla/5.0 (Linux; Android 15; Pixel 9 Pro) AppleWebKit/537.36 Chrome/131.0.0.0 Mobile Safari/537.36",
    );
    expect(res.platform).toBe("android");
    expect(res.arch).toBe("arm64");
    expect(res.isSupported).toBe(true);
  });

  it("detects Android x86_64 emulator/Chromebook", () => {
    const res = buildSystemFromClientHints("Android", "x86", "Mozilla/5.0 (Linux; Android 14; x86_64)");
    expect(res.platform).toBe("android");
    expect(res.arch).toBe("x64");
  });

  it("detects macOS as currently unsupported with graceful fallback", () => {
    const res = detectSystemFromUserAgent(
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15 Safari/605.1.15",
    );
    expect(res.platform).toBe("macos");
    expect(res.isSupported).toBe(false);
  });

  it("detects Ubuntu Firefox without Client Hints", () => {
    const res = detectSystemFromHeaders(
      makeHeaders({
        "User-Agent": "Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0",
      }),
    );
    expect(res.platform).toBe("linux");
    expect(res.arch).toBe("x64");
  });

  it("falls back cleanly for unknown bots", () => {
    const res = detectSystemFromUserAgent("Googlebot/2.1 (+http://www.google.com/bot.html)");
    expect(res.platform).toBe("unknown");
    expect(res.recommendedTab).toBe("windows");
  });
});
