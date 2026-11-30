import en from "@/messages/en.json";
import hi from "@/messages/hi.json";

export type Locale = "en" | "hi";
export const LOCALE_COOKIE = "bharatlaw-lang";

const dictionaries = { en, hi } as const;

export function dictionary(locale: Locale) {
  return dictionaries[locale];
}

/** Append the language parameter to an API path. */
export function withLang(path: string, locale: Locale = "en"): string {
  return locale === "hi" ? `${path}${path.includes("?") ? "&" : "?"}lang=hi` : path;
}

/** Read the locale in the browser (client components). */
export function browserLocale(): Locale {
  if (typeof document === "undefined") return "en";
  return document.cookie
    .split("; ")
    .find((row) => row.startsWith(`${LOCALE_COOKIE}=`))
    ?.split("=")[1] === "hi"
    ? "hi"
    : "en";
}
