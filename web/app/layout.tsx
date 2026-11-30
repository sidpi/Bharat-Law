import type { Metadata } from "next";
import {
  Inter,
  JetBrains_Mono,
  Newsreader,
  Noto_Sans_Devanagari,
  Noto_Serif_Devanagari,
} from "next/font/google";
import Link from "next/link";
import ThemeToggle from "@/components/ThemeToggle";
import LocaleToggle from "@/components/LocaleToggle";
import { dictionary } from "@/lib/i18n";
import { getLocale } from "@/lib/i18n-server";
import { REPO_URL } from "@/lib/site";
import "./globals.css";

const inter = Inter({ subsets: ["latin"], variable: "--font-inter", display: "swap" });
const newsreader = Newsreader({ subsets: ["latin"], variable: "--font-newsreader", display: "swap" });
const mono = JetBrains_Mono({ subsets: ["latin"], variable: "--font-jetbrains", display: "swap" });
const devanagari = Noto_Sans_Devanagari({
  subsets: ["devanagari"],
  weight: ["400", "500", "600", "700"],
  variable: "--font-devanagari",
  display: "swap",
});
const devanagariSerif = Noto_Serif_Devanagari({
  subsets: ["devanagari"],
  weight: ["400", "600", "700"],
  variable: "--font-devanagari-serif",
  display: "swap",
});

export async function generateMetadata(): Promise<Metadata> {
  const locale = await getLocale();
  const t = dictionary(locale);
  return {
    title: {
      default: locale === "hi" ? "BharatLaw — भारतीय विधियाँ और संशोधन" : "BharatLaw — Read Indian statutes, trace every amendment",
      template: "%s · BharatLaw",
    },
    description: locale === "hi" ? t.hero.subtitle : t.hero.subtitle,
  };
}

const themeScript = `try{var t=localStorage.getItem('bharatlaw:theme');var d=t==='dark'||(!t&&window.matchMedia('(prefers-color-scheme: dark)').matches);if(d)document.documentElement.classList.add('dark')}catch(e){}`;

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  const locale = await getLocale();
  const t = dictionary(locale);
  return (
    <html
      lang={locale}
      suppressHydrationWarning
      className={`${inter.variable} ${newsreader.variable} ${mono.variable} ${devanagari.variable} ${devanagariSerif.variable} ${locale === "hi" ? "lang-hi" : ""}`}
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
            <nav aria-label={locale === "hi" ? "मुख्य नेविगेशन" : "Main navigation"} className="flex shrink-0 items-center gap-0 sm:gap-3">
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/amendments">{t.nav.amendments}</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/compare">{t.nav.compare}</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/saved">{t.nav.saved}</Link>
              <Link className="btn-ghost px-1 text-xs sm:px-2.5 sm:text-sm" href="/api-docs">{t.nav.api}</Link>
              <LocaleToggle locale={locale} label={locale === "hi" ? "EN" : "हिंदी"} />
              <ThemeToggle />
            </nav>
          </div>
        </header>

        <main>{children}</main>

        <footer className="mt-20 border-t border-line">
          <div className="shell grid gap-6 py-10 text-sm text-muted sm:grid-cols-2">
            <div className="space-y-2">
              <p className="font-semibold text-ink">{t.footer.sources}</p>
              <p>
                {t.footer.textFrom}{" "}
                <a className="link" href="https://www.indiacode.nic.in/" target="_blank" rel="noreferrer">India Code</a>{" "}
                (indiacode.gov.in) and{" "}
                <a className="link" href="https://egazette.gov.in/" target="_blank" rel="noreferrer">The Gazette of India</a>{" "}
                (egazette.gov.in).
              </p>
              <p>
                {t.footer.corpus}{" "}
                <a className="link" href="https://huggingface.co/datasets/vaquill/open-india-law" target="_blank" rel="noreferrer">
                  vaquill/open-india-law
                </a>{" "}
                — licensed CC BY 4.0.
              </p>
              <a className="link inline-block" href={REPO_URL} target="_blank" rel="noreferrer">
                {t.footer.repository}
              </a>
            </div>
            <div className="space-y-2">
              <p className="font-semibold text-ink">{t.footer.disclaimer}</p>
              <p>{t.footer.legal}</p>
            </div>
          </div>
        </footer>
      </body>
    </html>
  );
}
