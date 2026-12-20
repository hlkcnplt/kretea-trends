import { collectRssTrends } from "./sources/rss.js";
import { sendTrendToApi, trendExists } from "./services/api.js";
import { fetchImage, extractColors, generateDesignTags } from "./services/intelligence.js";

const defaultDeps = { collectRssTrends, trendExists, fetchImage, extractColors, generateDesignTags, sendTrendToApi };

// Opt-in only: loaded lazily so a default (RSS-only) run needs no Chromium.
async function puppeteerScrapers() {
  const [{ scrapeAwwwards }, { scrapeDribbble }, { scrapeBehance }] = await Promise.all([
    import("./scrapers/awwwards.js"),
    import("./scrapers/dribbble.js"),
    import("./scrapers/behance.js"),
  ]);
  return [scrapeAwwwards, scrapeDribbble, scrapeBehance];
}

// One scrape run: every feed, each new item through image -> colours -> tags -> ingest.
// maxNewItems (0 = unlimited) caps the items that reach the costly AI step;
// shouldStop() lets the caller end the run early (e.g. Lambda time running out).
// Resolves to counters for logs; never throws for a single bad item or feed.
export async function runJob(rssSources, {
  rssMaxItemsPerSource, maxNewItems = 0, enablePuppeteerScrapers = false,
  shouldStop = () => false, deps = defaultDeps,
} = {}) {
  const stats = { candidates: 0, known: 0, processed: 0, ingested: 0, failed: 0, stoppedEarly: false, capped: false };

  const canContinue = () => {
    if (maxNewItems && stats.processed >= maxNewItems) {
      stats.capped = true;
      return false;
    }
    if (shouldStop()) {
      stats.stoppedEarly = true;
      return false;
    }
    return true;
  };

  async function processTrend(trend, label) {
    console.log(`${label} Processing: ${trend.sourceUrl}`);
    if (await deps.trendExists(trend.sourceUrl)) {
      stats.known++;
      console.log("  - Already known, skipping AI work.");
      return;
    }
    stats.processed++;
    if (trend.imageUrl) {
      const image = await deps.fetchImage(trend.imageUrl);
      trend.primaryColors = await deps.extractColors(image);
      trend.styleTags = await deps.generateDesignTags(image);
      console.log(`  - Tags: ${trend.styleTags.join(", ")}`);
    }
    if (await deps.sendTrendToApi(trend)) stats.ingested++;
    else stats.failed++;
  }

  async function processSource(scraperFunction) {
    let trends;
    try {
      trends = await scraperFunction();
    } catch (error) {
      console.error("Error scraping source:", error);
      return;
    }
    stats.candidates += trends.length;
    for (let i = 0; i < trends.length; i++) {
      if (!canContinue()) return;
      try {
        await processTrend(trends[i], `[${i + 1}/${trends.length}]`);
      } catch (error) {
        // One failing item must not stop the rest of its source
        stats.failed++;
        console.error(`Error processing ${trends[i].sourceUrl}:`, error.message);
      }
    }
  }

  console.log(`[${new Date().toISOString()}] Starting scraper job...`);
  const feeds = await deps.collectRssTrends(rssSources, { maxItems: rssMaxItemsPerSource });
  for (const { trends } of feeds) {
    if (!canContinue()) break;
    await processSource(async () => trends);
  }
  if (enablePuppeteerScrapers) {
    for (const scraper of await puppeteerScrapers()) {
      if (!canContinue()) break;
      await processSource(scraper);
    }
  }
  console.log(`[${new Date().toISOString()}] Scraper job completed: ${JSON.stringify(stats)}`);
  return stats;
}
