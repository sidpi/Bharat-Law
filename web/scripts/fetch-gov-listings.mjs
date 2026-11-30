// Capture rendered India Code / eGazette listings when plain HTTP is blocked by a WAF.
// Saves HTML snapshots into ../../tmp/sync-cache for `cargo xtask sync --via-playwright`.
import fs from "node:fs";
import path from "node:path";
import { chromium } from "@playwright/test";

const out = path.resolve(process.cwd(), "..", "tmp", "sync-cache");
fs.mkdirSync(out, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  // These portals negotiate broken HTTP/2 streams; force HTTP/1.1.
  args: ["--disable-http2"],
});
const context = await browser.newContext({
  locale: "en-US",
  ignoreHTTPSErrors: true,
  userAgent:
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0 Safari/537.36",
});
async function capture(name, url) {
  // A fresh page per URL avoids one portal's redirect interrupting the next.
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    const page = await context.newPage();
    try {
      const response = await page.goto(url, { waitUntil: "domcontentloaded", timeout: 45_000 });
      await page.waitForTimeout(1200);
      const html = await page.content();
      fs.writeFileSync(path.join(out, name), html);
      console.log(`${name}: HTTP ${response?.status() ?? "unknown"}`);
      const finalUrl = page.url();
      await page.close();
      return finalUrl;
    } catch (error) {
      await page.close();
      if (attempt === 3) {
        const target = path.join(out, name);
        if (!fs.existsSync(target)) {
          fs.writeFileSync(target, `<!-- capture failed: ${error.message} -->`);
        }
        console.error(`${name}: capture failed — ${error.message}`);
        return "";
      }
      // 1.5s–3s jitter so a WAF throttle or broken negotiated stream clears.
      const backoff = 1500 + Math.floor(Math.random() * 1500);
      await new Promise((resolve) => setTimeout(resolve, backoff));
    }
  }
  return "";
}

const sessionUrl = await capture("egazette-default.html", "https://egazette.gov.in/default.aspx");
const session = sessionUrl.match(/\/(S\([^)]*\))\//);
const base = session ? `https://egazette.gov.in${session[0]}` : "https://egazette.gov.in";

await capture("egazette-section-1.html", `${base}/WriteReadData/Recent_Gazette/rpt75r.aspx`);
await capture("egazette-section-3.html", `${base}/WriteReadData/Recent_Gazette/rpt80r.aspx`);
await capture(
  "indiacode-central.html",
  "https://www.indiacode.nic.in/handle/123456789/1362/browse?type=actyear&order=DESC&rpp=20",
);
await capture(
  "indiacode-bihar.html",
  "https://www.indiacode.nic.in/handle/123456789/1859/browse?type=actyear&order=DESC&rpp=20",
);

await browser.close();
