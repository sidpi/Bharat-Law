import fs from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";

const SHOTS = path.resolve(__dirname, "../../tmp/screenshots");
const problems = new WeakMap<Page, string[]>();

test.beforeEach(({ page }) => {
  const found: string[] = [];
  problems.set(page, found);
  page.on("console", (message) => {
    if (message.type() === "error") found.push(`console: ${message.text()}`);
  });
  page.on("pageerror", (error) => found.push(`pageerror: ${error.message}`));
  page.on("response", (response) => {
    if (response.url().includes("/api/") && response.status() >= 400) {
      found.push(`api ${response.status()}: ${response.url()}`);
    }
  });
});

test.afterEach(({ page }) => {
  expect(problems.get(page) ?? []).toEqual([]);
});

async function shot(page: Page, label: string) {
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.screenshot({
    path: path.join(SHOTS, `${label}-${test.info().project.name}.png`),
    fullPage: true,
    caret: "initial",
  });
}

const routes: Array<[string, string]> = [
  ["/", "home"],
  ["/acts/constitution-1950", "act-reader"],
  ["/amendments", "amendments"],
  ["/compare", "compare"],
  ["/saved", "saved"],
  ["/api-docs", "api-docs"],
];

test("all six routes render with real content", async ({ page }) => {
  for (const [route, label] of routes) {
    const response = await page.goto(route, { waitUntil: "networkidle" });
    expect(response?.ok(), `${route} returned ${response?.status()}`).toBeTruthy();
    await expect(page.locator("h1").first()).toBeVisible();
    if (route === "/acts/constitution-1950") {
      await expect(page).toHaveURL(/\/acts\/constitution-1950$/);
    }
    await shot(page, label);
  }
});

test("instant search finds an act by alias and by clause", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  const search = page.getByRole("searchbox", { name: "Search Indian statutes" });
  await search.fill("BNS");
  const results = page.locator('[aria-live="polite"] ul li a');
  await expect(results.first()).toBeVisible();
  await expect(
    page.locator('[aria-live="polite"] ul li a[href="/acts/ind-central-20062"]').first(),
  ).toBeVisible();

  await search.fill("protection of life and personal liberty");
  await expect(results.first()).toContainText("Constitution of India");
  await shot(page, "search-results");

  await results.first().click();
  await expect(page).toHaveURL(/\/acts\/constitution-1950/);
});

test("Bihar aliases and the permanent redirect map resolve", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  const search = page.getByRole("searchbox", { name: "Search Indian statutes" });
  await search.fill("BGST");
  await expect(
    page.locator('[aria-live="polite"] ul li a[href="/acts/br-2017-12"]').first(),
  ).toBeVisible();

  const resolved = await page.evaluate(async () => {
    const response = await fetch(
      "http://127.0.0.1:8181/api/aliases/resolve?alias=constitution-of-india",
    );
    return (await response.json()) as { act_id: string };
  });
  expect(resolved.act_id).toBe("constitution-1950");
});

test("Hindi locale switcher localizes chrome and renders translated statutes", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  await page.getByRole("button", { name: "हिंदी" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "hi");
  await expect(page.getByRole("link", { name: "संशोधन", exact: true })).toBeVisible();
  await expect(page.getByRole("searchbox", { name: "भारतीय विधियाँ खोजें" })).toBeVisible();

  await page.goto("/acts/constitution-1950", { waitUntil: "networkidle" });
  await expect(page.getByRole("heading", { level: 1 })).toContainText("भारत का संविधान");
  await expect(page.locator('[data-provenance="official"]')).toBeVisible();

  await page.getByRole("button", { name: "Show Amendment Diff" }).click();
  await expect(page.locator("main")).toContainText("स्वतंत्रता");

  await page.goto("/acts/br-2016-20", { waitUntil: "networkidle" });
  await expect(page.getByRole("heading", { level: 1 })).toContainText("बिहार मद्यनिषेध");
  await shot(page, "hindi-bihar-act");
});

test("constitution revision selector and reconstructed coverage note", async ({ page }) => {
  await page.goto("/acts/constitution-1950", { waitUntil: "networkidle" });
  const note = page.getByTestId("coverage-note");
  await expect(note).toContainText("Reconstructed coverage");
  await expect(note).toContainText("21A, 39A");

  const options = page.locator("#revision-select option");
  await expect(options).toHaveCount(14); // "Current text" + 13 commits
  await expect(page.locator("#revision-select")).toContainText("First Amendment");
  await expect(page.locator("#revision-select")).toContainText("Forty-second Amendment");
  await expect(page.locator("#revision-select")).toContainText("One Hundred and Sixth Amendment");
  await expect(page.locator("#revision-select")).toContainText("18 Jun 1951");
});

test("shorthand aliases and legacy act-number slugs redirect", async ({ page }) => {
  for (const slug of ["bns", "2023-45"]) {
    await page.goto(`/acts/${slug}`, { waitUntil: "networkidle" });
    await expect(page).toHaveURL(/\/acts\/ind-central-20062$/);
    await expect(page.getByRole("heading", { level: 1 })).toContainText("Bharatiya Nyaya Sanhita");
  }
});

test("section history is per-section, not per-Act", async ({ page }) => {
  await page.goto("/acts/constitution-1950", { waitUntil: "networkidle" });
  await expect(page.getByRole("heading", { name: /Protection of certain rights regarding freedom of speech/ })).toBeVisible();

  await page.getByRole("button", { name: "History for section 19", exact: true }).click();
  const drawer = page.getByTestId("section-history");
  await expect(drawer).toContainText("Commits touching section 19");
  await expect(drawer).toContainText("Constitution (First Amendment) Act, 1951");
  await shot(page, "section-history-19");

  await page.getByRole("button", { name: "History for section 21", exact: true }).click();
  await expect(drawer).toContainText("Commits touching section 21");
  await expect(drawer).not.toContainText("Constitution (First Amendment) Act, 1951");
  await shot(page, "section-history-21");
});

test("theme toggle changes dark mode and survives reload", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  const toggle = page.getByRole("button", { name: /^Switch to (dark|light) mode$/ });
  const isDark = () => page.evaluate(() => document.documentElement.classList.contains("dark"));
  const before = await isDark();

  await toggle.click();
  await expect.poll(isDark).toBe(!before);
  const chosen = await isDark();

  await page.reload({ waitUntil: "networkidle" });
  await expect.poll(isDark).toBe(chosen);
});

test("statutory body text uses the Newsreader font", async ({ page }) => {
  await page.goto("/acts/constitution-1950", { waitUntil: "networkidle" });
  const body = page.locator(".statute-body").first();
  await expect(body).toBeVisible();
  const family = await body.evaluate((el) => getComputedStyle(el).fontFamily);
  expect(family, `font-family was ${family}`).toMatch(/Newsreader/i);
});

const latencyQueries = ["DPDP", "45 of 2023", "Indian Contract Act", "Section 66"];

test("client-side search returns hits within 1500 ms", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  for (const query of latencyQueries) {
    const result = await page.evaluate(async (q) => {
      const start = performance.now();
      const response = await fetch(
        `http://127.0.0.1:8181/api/search?q=${encodeURIComponent(q)}`,
      );
      const data = (await response.json()) as { results?: unknown[] };
      return {
        ok: response.ok,
        count: data.results?.length ?? 0,
        ms: performance.now() - start,
      };
    }, query);
    expect(result.ok, `${query}: search request failed`).toBeTruthy();
    expect(result.count, `${query}: no results`).toBeGreaterThan(0);
    expect(result.ms, `${query}: ${result.ms.toFixed(0)} ms`).toBeLessThan(1500);
  }
});

test("ingested Motor Vehicles Act is server-rendered", async ({ page }) => {
  const html = await page.request.get("/acts/ind-central-1798");
  expect(html.ok(), `act returned ${html.status()}`).toBeTruthy();
  expect(await html.text()).toMatch(/Motor Vehicles/i);

  const response = await page.goto("/acts/ind-central-1798", { waitUntil: "networkidle" });
  expect(response?.ok(), `act returned ${response?.status()}`).toBeTruthy();
  await expect(page.getByRole("heading", { level: 1 })).toContainText(/Motor Vehicles/i);
});
