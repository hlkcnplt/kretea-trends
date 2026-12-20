import { selectSources } from "./sources/rss.js";
import config, { validateConfig } from "./config/index.js";
import { initIntelligence, tagUsage } from "./services/intelligence.js";
import { runJob } from "./job.js";

// Opt-in only: loaded lazily so a default (RSS-only) run needs no Chromium.
async function puppeteerScrapers() {
  const { assertBrowserAvailable } = await import("./scrapers/browser.js");
  console.log(`Puppeteer scrapers enabled, browser: ${assertBrowserAvailable()}`);
  const [{ scrapeAwwwards }, { scrapeDribbble }, { scrapeBehance }] = await Promise.all([
    import("./scrapers/awwwards.js"),
    import("./scrapers/dribbble.js"),
    import("./scrapers/behance.js"),
  ]);
  return [scrapeAwwwards, scrapeDribbble, scrapeBehance];
}

async function main() {
  validateConfig();
  const rssSources = selectSources(config.rssSources);
  console.log("KRETEA-TRENDS Worker initialized.");
  await initIntelligence();
  const extraScrapers = config.enablePuppeteerScrapers ? await puppeteerScrapers() : [];

  // Schedule the next run only after the previous one finished (no overlap).
  for (;;) {
    try {
      await runJob(rssSources, {
        rssMaxItemsPerSource: config.rssMaxItemsPerSource,
        maxNewItems: config.maxNewItemsPerRun,
        extraScrapers,
      });
      console.log(`[AI] Usage so far: ${JSON.stringify(tagUsage())}`);
    } catch (err) {
      console.error("Scraper job failed:", err);
    }
    if (config.runOnce) return;
    console.log(`Scheduling next run in ${config.scheduleIntervalMs}ms...`);
    await new Promise((resolve) => setTimeout(resolve, config.scheduleIntervalMs));
  }
}

main().catch((err) => {
  console.error("Fatal error during startup:", err.message);
  process.exit(1);
});
