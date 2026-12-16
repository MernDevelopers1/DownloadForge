import type { Metadata } from "next";
import localFont from "next/font/local";
import "./globals.css";
import { Navbar } from "@/components/Navbar";
import { Footer } from "@/components/Footer";
import { getLatestRelease } from "@/lib/releases";

const googleSans = localFont({
  src: "../../public/fonts/GoogleSansFlex.ttf",
  variable: "--font-google-sans",
  display: "swap",
});

const sourceCode = localFont({
  src: "../../public/fonts/SourceCodePro.ttf",
  variable: "--font-source-code",
  display: "swap",
});

function getMetadataBase(): URL {
  const raw =
    process.env.NEXT_PUBLIC_SITE_URL ||
    (process.env.VERCEL_URL ? `https://${process.env.VERCEL_URL}` : "https://downloadforge.vercel.app");
  try {
    return new URL(raw);
  } catch {
    return new URL("https://downloadforge.vercel.app");
  }
}

export const metadata: Metadata = {
  metadataBase: getMetadataBase(),
  title: {
    default: "DownloadForge — Native Multi-Connection Download Accelerator",
    template: "%s | DownloadForge",
  },
  description:
    "An original native download manager in the spirit of IDM for Windows, Linux, and Android. Built with Rust, Tokio, C++/Qt 6, and dynamic 32-connection segmentation.",
  icons: {
    icon: "/media/app-logo.svg",
    apple: "/media/app-logo.png",
  },
  openGraph: {
    title: "DownloadForge — Native Multi-Connection Download Accelerator",
    description:
      "Dynamic 32-connection acceleration, crash-safe resume, HLS/DASH capture, and browser integration for Windows, Linux, and Android.",
    type: "website",
  },
  twitter: {
    card: "summary_large_image",
    title: "DownloadForge — Native Multi-Connection Download Accelerator",
    description:
      "Dynamic 32-connection acceleration, crash-safe resume, and browser integration for Windows, Linux, and Android.",
  },
};

const THEME_INIT_SCRIPT = `(function(){try{var t=localStorage.getItem('df-website-theme');if(t==='dark'||t==='light'){document.documentElement.setAttribute('data-theme',t);}}catch(e){}})();`;

export default async function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  const release = await getLatestRelease();

  return (
    <html
      lang="en"
      suppressHydrationWarning
      className={`${googleSans.variable} ${sourceCode.variable}`}
    >
      <head>
        <script dangerouslySetInnerHTML={{ __html: THEME_INIT_SCRIPT }} />
      </head>
      <body className="min-h-screen bg-canvas text-fg antialiased">
        <Navbar version={release.version} />
        <main>{children}</main>
        <Footer version={release.version} />
      </body>
    </html>
  );
}
