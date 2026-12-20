import { collectRssTrends, selectSources } from "./sources/rss.js";
import { sendTrendToApi, trendExists } from "./services/api.js";
import config, { validateConfig } from "./config/index.js";

import {
  initIntelligence,
  fetchImage,
  extractColors,
  generateDesignTags,
} from "./services/intelligence.js";

async function processTrend(trend, label) {
  console.log(`${label} Processing: ${trend.sourceUrl}`);
  if (await trendExists(trend.sourceUrl)) {
    console.log("  - Already known, skipping AI work.");
    return;
  }
  if (trend.imageUrl) {
    console.log("  - Extracting colors and AI tags (this may take a while)...");
    const image = await fetchImage(trend.imageUrl);
    trend.primaryColors = await extractColors(image);
    trend.styleTags = await generateDesignTags(image);
  }
  await sendTrendToApi(trend);
}

async function processSource(scraperFunction) {
  let trends;
  try {
    trends = await scraperFunction();
  } catch (error) {
    console.error("Error scraping source:", error);
    return;
  }
  for (let i = 0; i < trends.length; i++) {
    try {
      await processTrend(trends[i], `[${i + 1}/${trends.length}]`);
    } catch (error) {
      // One failing item must not stop the rest of its source
      console.error(`Error processing ${trends[i].sourceUrl}:`, error.message);
    }
  }
}

// Opt-in only: loaded lazily so a default (RSS-only) run needs no Chromium.
async function puppeteerScrapers() {
  const [{ scrapeAwwwards }, { scrapeDribbble }, { scrapeBehance }] = await Promise.all([
    import("./scrapers/awwwards.js"),
    import("./scrapers/dribbble.js"),
    import("./scrapers/behance.js"),
  ]);
  return [scrapeAwwwards, scrapeDribbble, scrapeBehance];
}

async function runAllScrapers(rssSources) {
  console.log(`[${new Date().toISOString()}] Starting daily scraper job...`);
  const feeds = await collectRssTrends(rssSources, { maxItems: config.rssMaxItemsPerSource });
  for (const { trends } of feeds) {
    await processSource(async () => trends);
  }
  if (config.enablePuppeteerScrapers) {
    for (const scraper of await puppeteerScrapers()) {
      await processSource(scraper);
    }
  }
  console.log(`[${new Date().toISOString()}] Scraper job completed.`);
}

async function main() {
  validateConfig();
  const rssSources = selectSources(config.rssSources);
  console.log("KRETEA-TRENDS Worker initialized.");
  await initIntelligence();

  // Schedule the next run only after the previous one finished (no overlap).
  for (;;) {
    try {
      await runAllScrapers(rssSources);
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
