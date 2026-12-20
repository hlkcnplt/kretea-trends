import { selectSources } from "./sources/rss.js";
import config, { validateConfig } from "./config/index.js";
import { initIntelligence, tagUsage } from "./services/intelligence.js";
import { runJob } from "./job.js";

async function main() {
  validateConfig();
  const rssSources = selectSources(config.rssSources);
  console.log("KRETEA-TRENDS Worker initialized.");
  await initIntelligence();

  // Schedule the next run only after the previous one finished (no overlap).
  for (;;) {
    try {
      await runJob(rssSources, {
        rssMaxItemsPerSource: config.rssMaxItemsPerSource,
        maxNewItems: config.maxNewItemsPerRun,
        enablePuppeteerScrapers: config.enablePuppeteerScrapers,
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
