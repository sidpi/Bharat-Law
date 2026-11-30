import type { Metadata } from "next";
import { Inter, JetBrains_Mono, Newsreader } from "next/font/google";
import Link from "next/link";
import ThemeToggle from "@/components/ThemeToggle";
import { REPO_URL } from "@/lib/site";
import "./globals.css";

const inter = Inter({ subsets: ["latin"], variable: "--font-inter", display: "swap" });
const newsreader = Newsreader({
  subsets: ["latin"],
  variable: "--font-newsreader",
  display: "swap",
});
const mono = JetBrains_Mono({
  subsets: ["latin"],
  variable: "--font-jetbrains",
  display: "swap",
});

export const metadata: Metadata = {
  title: {
    default: "BharatLaw — Read Indian statutes, trace every amendment",
    template: "%s · BharatLaw",
  },
  description:
    "Read Indian statutes, trace every amendment, and compare revisions of Acts with citations and deep links.",
};

const themeScript = `try{var t=localStorage.getItem('bharatlaw:theme');var d=t==='dark'||(!t&&window.matchMedia('(prefers-color-scheme: dark)').matches);if(d)document.documentElement.classList.add('dark')}catch(e){}`;

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html
      lang="en"
      suppressHydrationWarning
      className={`${inter.variable} ${newsreader.variable} ${mono.variable}`}
    >
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeScript }} />
      </head>
      <body className="min-h-screen bg-paper font-sans text-ink antialiased">
        <header className="sticky top-0 z-40 border-b border-line bg-paper/95 backdrop-blur">
          <div className="shell flex h-14 items-center justify-between gap-2 px-4 sm:gap-4 sm:px-8">
            <Link href="/" className="flex shrink-0 items-center gap-2.5 font-semibold tracking-tight">
              <span className="flex h-7 w-7 items-center justify-center rounded bg-accent font-serif text-lg text-white">
                §
              </span>
              <span>Bharat<span className="text-accent">Law</span></span>
            </Link>
            <nav aria-label="Main navigation" className="flex shrink-0 items-center gap-0 sm:gap-3">
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/amendments">Amendments</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/compare">Compare</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/saved">Saved</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/api-docs">API</Link>
              <ThemeToggle />
            </nav>
          </div>
        </header>

        <main>{children}</main>

        <footer className="mt-20 border-t border-line">
          <div className="shell grid gap-6 py-10 text-sm text-muted sm:grid-cols-2">
            <div className="space-y-2">
              <p className="font-semibold text-ink">Sources</p>
              <p>
                Text and metadata sourced from{" "}
                <a className="link" href="https://www.indiacode.nic.in/" target="_blank" rel="noreferrer">
                  India Code
                </a>{" "}
                (indiacode.gov.in) and{" "}
                <a className="link" href="https://egazette.gov.in/" target="_blank" rel="noreferrer">
                  The Gazette of India
                </a>{" "}
                (egazette.gov.in).
              </p>
              <p>
                Statutory corpus:{" "}
                <a
                  className="link"
                  href="https://huggingface.co/datasets/vaquill/open-india-law"
                  target="_blank"
                  rel="noreferrer"
                >
                  vaquill/open-india-law
                </a>{" "}
                — licensed CC BY 4.0.
              </p>
              <a className="link inline-block" href={REPO_URL} target="_blank" rel="noreferrer">
                View the Git repository ↗
              </a>
            </div>
            <div className="space-y-2">
              <p className="font-semibold text-ink">Disclaimer</p>
              <p>
                The Gazette is authoritative. This is an unofficial research aid for reference only —
                it is not legal advice. Verify the current text against the official Gazette before relying on it.
              </p>
            </div>
          </div>
        </footer>
      </body>
    </html>
  );
}
