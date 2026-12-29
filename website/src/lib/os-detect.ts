export type PlatformId = "windows" | "linux" | "android" | "macos" | "ios" | "unknown";
export type ArchId = "x64" | "arm64" | "unknown";

export interface DetectedSystem {
  platform: PlatformId;
  arch: ArchId;
  label: string;
  isSupported: boolean;
  /** Default tab to highlight in the All Platforms matrix */
  recommendedTab: "windows" | "linux" | "android";
}

export interface HeaderSource {
  get(name: string): string | null;
}

function unquote(value: string | null): string {
  if (!value) return "";
  return value.trim().replace(/^"+|"+$/g, "");
}

function normalizeArch(rawArch: string, userAgent: string): ArchId {
  const arch = rawArch.toLowerCase();
  if (arch.includes("arm") || arch.includes("aarch64")) return "arm64";
  if (arch.includes("x86") || arch.includes("amd64") || arch.includes("x64")) return "x64";

  const ua = userAgent.toLowerCase();
  if (ua.includes("aarch64") || ua.includes("arm64") || ua.includes("armv8")) return "arm64";
  if (ua.includes("x86_64") || ua.includes("win64") || ua.includes("wow64") || ua.includes("x64")) {
    return "x64";
  }
  return "unknown";
}

function buildResult(platform: PlatformId, arch: ArchId): DetectedSystem {
  switch (platform) {
    case "windows":
      return {
        platform: "windows",
        arch: arch === "unknown" ? "x64" : arch,
        label: "Windows",
        isSupported: true,
        recommendedTab: "windows",
      };
    case "linux":
      return {
        platform: "linux",
        arch: arch === "unknown" ? "x64" : arch,
        label: arch === "arm64" ? "Linux ARM64" : "Linux",
        isSupported: arch !== "arm64",
        recommendedTab: "linux",
      };
    case "android":
      return {
        platform: "android",
        arch: arch === "unknown" ? "arm64" : arch,
        label: "Android",
        isSupported: true,
        recommendedTab: "android",
      };
    case "macos":
      return {
        platform: "macos",
        arch: arch === "unknown" ? "arm64" : arch,
        label: "macOS",
        isSupported: false,
        recommendedTab: "linux",
      };
    case "ios":
      return {
        platform: "ios",
        arch: "arm64",
        label: "iOS",
        isSupported: false,
        recommendedTab: "android",
      };
    default:
      return {
        platform: "unknown",
        arch: "x64",
        label: "Your System",
        isSupported: true,
        recommendedTab: "windows",
      };
  }
}

/**
 * Pure server-side OS + architecture detection using Client Hints first
 * (`Sec-CH-UA-Platform`, `Sec-CH-UA-Arch`) and falling back to `User-Agent`.
 */
export function detectSystemFromHeaders(headers: HeaderSource): DetectedSystem {
  const chPlatform = unquote(headers.get("sec-ch-ua-platform")).toLowerCase();
  const chArch = unquote(headers.get("sec-ch-ua-arch"));
  const ua = headers.get("user-agent") ?? "";
  const arch = normalizeArch(chArch, ua);

  if (chPlatform) {
    if (chPlatform.includes("android")) return buildResult("android", arch);
    if (chPlatform.includes("windows")) return buildResult("windows", arch);
    if (chPlatform.includes("linux") || chPlatform.includes("chrome os")) {
      return buildResult("linux", arch);
    }
    if (chPlatform.includes("macos") || chPlatform.includes("mac os")) {
      return buildResult("macos", arch);
    }
    if (chPlatform.includes("ios")) return buildResult("ios", arch);
  }

  return detectSystemFromUserAgent(ua, arch);
}

/**
 * Pure User-Agent parser used as both SSR fallback and client-side fallback.
 */
export function detectSystemFromUserAgent(
  userAgent: string,
  explicitArch?: ArchId,
): DetectedSystem {
  const ua = userAgent.toLowerCase();
  const arch = explicitArch && explicitArch !== "unknown" ? explicitArch : normalizeArch("", ua);

  if (ua.includes("android")) return buildResult("android", arch);
  if (ua.includes("iphone") || ua.includes("ipad") || ua.includes("ipod")) {
    return buildResult("ios", "arm64");
  }
  if (ua.includes("windows")) return buildResult("windows", arch);
  if (ua.includes("macintosh") || ua.includes("mac os x")) return buildResult("macos", arch);
  if (ua.includes("linux") || ua.includes("ubuntu") || ua.includes("debian") || ua.includes("x11")) {
    return buildResult("linux", arch);
  }
  return buildResult("unknown", arch);
}

export function buildSystemFromClientHints(
  platformRaw: string,
  archRaw: string,
  fallbackUa: string,
): DetectedSystem {
  const p = platformRaw.toLowerCase();
  const arch = normalizeArch(archRaw, fallbackUa);
  if (p.includes("android")) return buildResult("android", arch);
  if (p.includes("win")) return buildResult("windows", arch);
  if (p.includes("linux") || p.includes("chrome")) return buildResult("linux", arch);
  if (p.includes("mac")) return buildResult("macos", arch);
  if (p.includes("ios")) return buildResult("ios", "arm64");
  return detectSystemFromUserAgent(fallbackUa, arch);
}
