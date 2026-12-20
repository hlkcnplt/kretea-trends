// AWS Lambda entry point: one RUN_ONCE-style scrape per invocation (EventBridge
// Scheduler, weekly). Configuration comes from environment variables, as locally.
import { selectSources } from "./sources/rss.js";
import config, { validateConfig } from "./config/index.js";
import { initIntelligence, tagUsage } from "./services/intelligence.js";
import { runJob } from "./job.js";

// Stop starting new items when less than this is left before the Lambda timeout.
const SAFETY_MARGIN_MS = 60_000;

export async function handler(_event, context) {
  validateConfig();
  const rssSources = selectSources(config.rssSources);
  await initIntelligence();
  const stats = await runJob(rssSources, {
    rssMaxItemsPerSource: config.rssMaxItemsPerSource,
    maxNewItems: config.maxNewItemsPerRun,
    shouldStop: () => (context?.getRemainingTimeInMillis?.() ?? Infinity) < SAFETY_MARGIN_MS,
  });
  const usage = { ...tagUsage() };
  console.log(`[AI] Usage: ${JSON.stringify(usage)}`);
  return { ...stats, ai: usage };
}
