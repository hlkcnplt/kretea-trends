import dotenv from "dotenv";
import { parseBool } from "../lib/env.js";
dotenv.config();

const config = {
  apiUrl: process.env.API_URL,
  kreteaAuthSecret: process.env.KRETEA_AUTH_SECRET,
  scheduleIntervalMs: parseInt(process.env.SCHEDULE_INTERVAL_MS) || 86400000,
  aiModelUrl: process.env.AI_MODEL_URL,
  aiModelName: process.env.AI_MODEL_NAME,
  aiApiKey: process.env.AI_API_KEY,
  dryRun: parseBool(process.env.DRY_RUN, false),
};

export function validateConfig(cfg = config) {
  if (cfg.dryRun) return;
  const missing = [];
  if (!cfg.apiUrl) missing.push("API_URL");
  if (!cfg.kreteaAuthSecret) missing.push("KRETEA_AUTH_SECRET");
  if (missing.length) {
    throw new Error(
      `Missing required environment variable(s): ${missing.join(", ")}. Set them in worker/.env or use DRY_RUN=true.`,
    );
  }
}

export default config;
