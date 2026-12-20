import dotenv from "dotenv";
import { parseBool, parseList } from "../lib/env.js";
dotenv.config();

const config = {
  apiUrl: process.env.API_URL,
  kreteaAuthSecret: process.env.KRETEA_AUTH_SECRET,
  scheduleIntervalMs: parseInt(process.env.SCHEDULE_INTERVAL_MS) || 86400000,
  // Defaults documented in README; trailing slashes stripped so `${url}/v1/...` stays valid.
  aiModelUrl: (process.env.AI_MODEL_URL || "http://127.0.0.1:1234").replace(/\/+$/, ""),
  aiModelName: process.env.AI_MODEL_NAME,
  aiApiKey: process.env.AI_API_KEY || "no-key",
  dryRun: parseBool(process.env.DRY_RUN, false),
  // Exit after a single run instead of looping on SCHEDULE_INTERVAL_MS (cron, manual runs).
  runOnce: parseBool(process.env.RUN_ONCE, false),
  // Comma-separated RSS source names; empty = all (see src/sources/rss.js).
  rssSources: parseList(process.env.RSS_SOURCES),
  rssMaxItemsPerSource: parseInt(process.env.RSS_MAX_ITEMS_PER_SOURCE) || 15,
  // Legacy Puppeteer scrapers (bot-blocked by the sites, need Chromium). Off by default.
  enablePuppeteerScrapers: parseBool(process.env.ENABLE_PUPPETEER_SCRAPERS, false),
};

function isHttpUrl(value) {
  try {
    return ["http:", "https:"].includes(new URL(value).protocol);
  } catch {
    return false;
  }
}

export function validateConfig(cfg = config) {
  if (!isHttpUrl(cfg.aiModelUrl)) {
    throw new Error(`AI_MODEL_URL must be an http(s) URL, got "${cfg.aiModelUrl}".`);
  }
  if (cfg.dryRun) return;
  const missing = [];
  if (!cfg.apiUrl) missing.push("API_URL");
  if (!cfg.kreteaAuthSecret) missing.push("KRETEA_AUTH_SECRET");
  if (missing.length) {
    throw new Error(
      `Missing required environment variable(s): ${missing.join(", ")}. Set them in worker/.env or use DRY_RUN=true.`,
    );
  }
  if (!isHttpUrl(cfg.apiUrl) || !/\/ingest\/?$/.test(cfg.apiUrl)) {
    throw new Error(
      `API_URL must be the full http(s) ingest URL, e.g. https://api.example.com/v1/trends/ingest (got "${cfg.apiUrl}").`,
    );
  }
}

export default config;
