import { existsSync } from "node:fs";
import puppeteer from "puppeteer";

// Shared Chromium launch for the opt-in scrapers. The default Docker image ships without a browser
// (PUPPETEER_SKIP_DOWNLOAD), so check up front instead of failing deep inside each scraper.
export const MISSING_BROWSER_MESSAGE =
  "ENABLE_PUPPETEER_SCRAPERS=true but no Chrome/Chromium was found. Build the worker image with " +
  "`docker build --target chrome`, point PUPPETEER_EXECUTABLE_PATH at an installed browser, or run " +
  "`npx puppeteer browsers install chrome` for a local install.";

export function findBrowser(executablePath = () => puppeteer.executablePath()) {
  let path;
  try {
    path = executablePath();
  } catch {
    return null;
  }
  return path && existsSync(path) ? path : null;
}

export function assertBrowserAvailable(executablePath) {
  const path = findBrowser(executablePath);
  if (!path) throw new Error(MISSING_BROWSER_MESSAGE);
  return path;
}

export function launchBrowser() {
  return puppeteer.launch({
    args: ["--no-sandbox", "--disable-setuid-sandbox"],
    headless: true,
  });
}
