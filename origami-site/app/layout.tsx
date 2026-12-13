import type { Metadata } from "next";
import { Inter } from "next/font/google";
import localFont from "next/font/local";
import "./globals.css";

const inter = Inter({
  variable: "--font-inter",
  subsets: ["latin"],
  axes: ["opsz"],
});

const paperMono = localFont({
  src: "./fonts/PaperMono.woff2",
  variable: "--font-mono",
  weight: "100 800",
});

const title = "Origami";
const description = "A simple, programmatic video editor.";
const beacon = process.env.ORIGAMI_BEACON;

export const metadata: Metadata = {
  metadataBase: new URL("https://origami.video"),
  title,
  description,
  openGraph: {
    title,
    description,
    url: "/",
    siteName: title,
    type: "website",
    videos: [{ url: "https://origami.video/media/og.mp4", width: 1200, height: 630, type: "video/mp4" }],
  },
  twitter: { card: "summary_large_image", title, description },
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${inter.variable} ${paperMono.variable}`}>
      <body>
        {children}
        {beacon && (
          <script
            defer
            src="https://static.cloudflareinsights.com/beacon.min.js"
            data-cf-beacon={JSON.stringify({ token: beacon })}
          />
        )}
      </body>
    </html>
  );
}
