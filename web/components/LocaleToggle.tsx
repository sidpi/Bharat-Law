"use client";

import { LOCALE_COOKIE, type Locale } from "@/lib/i18n";

export default function LocaleToggle({ locale, label }: { locale: Locale; label: string }) {
  const next: Locale = locale === "hi" ? "en" : "hi";
  return (
    <button
      type="button"
      className="btn-ghost px-1.5 text-xs sm:px-2.5 sm:text-sm"
      aria-label={label}
      onClick={() => {
        document.cookie = `${LOCALE_COOKIE}=${next}; path=/; max-age=31536000; samesite=lax`;
        window.location.reload();
      }}
    >
      {locale === "hi" ? "EN" : "हिंदी"}
    </button>
  );
}
