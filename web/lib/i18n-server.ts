import { cookies } from "next/headers";
import { LOCALE_COOKIE, type Locale } from "./i18n";

/** Server-only locale read, safe during SSR and generateMetadata. */
export async function getLocale(): Promise<Locale> {
  const value = (await cookies()).get(LOCALE_COOKIE)?.value;
  return value === "hi" ? "hi" : "en";
}
