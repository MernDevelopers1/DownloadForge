import { ImageResponse } from "next/og";
import { getLatestRelease } from "@/lib/releases";

export const alt = "DownloadForge — Native Multi-Connection Download Accelerator";
export const size = { width: 1200, height: 630 };
export const contentType = "image/png";

export default async function OpenGraphImage() {
  const release = await getLatestRelease();

  return new ImageResponse(
    (
      <div
        style={{
          width: "100%",
          height: "100%",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          padding: "64px 72px",
          background:
            "radial-gradient(circle at 80% 15%, rgba(92, 108, 255, 0.35), transparent 55%), linear-gradient(145deg, #17171d 0%, #111116 100%)",
          color: "#fbfbfb",
          fontFamily: "system-ui, sans-serif",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
            <div
              style={{
                width: 48,
                height: 48,
                borderRadius: 12,
                background: "linear-gradient(135deg, #5c6cff, #8c9eff)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                fontSize: 24,
                fontWeight: 800,
                color: "#ffffff",
              }}
            >
              DF
            </div>
            <span style={{ fontSize: 30, fontWeight: 700, letterSpacing: "-0.02em" }}>
              DownloadForge
            </span>
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              padding: "8px 18px",
              borderRadius: 999,
              border: "1px solid rgba(255,255,255,0.16)",
              background: "rgba(92, 108, 255, 0.2)",
              color: "#a5b4fc",
              fontSize: 20,
              fontWeight: 600,
            }}
          >
            {`${release.version} • Open Source`}
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
          <div
            style={{
              fontSize: 64,
              fontWeight: 800,
              lineHeight: 1.06,
              letterSpacing: "-0.03em",
              maxWidth: 920,
            }}
          >
            Native download speed. Zero compromises.
          </div>
          <div style={{ fontSize: 26, color: "#a1a8b3", maxWidth: 860 }}>
            32-connection dynamic segmentation built in Rust, Tokio &amp; Qt 6. Auto-detects your
            OS for instant Windows, Linux &amp; Android installers.
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div style={{ display: "flex", gap: 12 }}>
            {["Windows .exe", "Linux .deb", "Android .apk", "MV3 Extension"].map((pill) => (
              <div
                key={pill}
                style={{
                  padding: "10px 18px",
                  borderRadius: 12,
                  background: "rgba(255,255,255,0.06)",
                  border: "1px solid rgba(255,255,255,0.12)",
                  fontSize: 18,
                  color: "#e2e8f0",
                }}
              >
                {pill}
              </div>
            ))}
          </div>

          <div
            style={{
              display: "flex",
              gap: 6,
              alignItems: "center",
            }}
          >
            {[72, 100, 88, 100, 64, 94].map((w, i) => (
              <div
                key={i}
                style={{
                  width: 28,
                  height: 14,
                  borderRadius: 4,
                  background: w === 100 ? "#4ade80" : "#6366f1",
                }}
              />
            ))}
          </div>
        </div>
      </div>
    ),
    { ...size },
  );
}
