import axios from 'axios';
import config from '../config/index.js';
import { withRetry, isRetryableHttpError } from '../lib/retry.js';

const apiClient = axios.create({
  baseURL: config.apiUrl,
  timeout: 15000,
  headers: {
    'Content-Type': 'application/json',
    'X-KRETEA-AUTH': config.kreteaAuthSecret
  }
});

// API_URL points at the ingest endpoint; the exists endpoint is its sibling.
export function existsUrl(apiUrl = config.apiUrl) {
  return (apiUrl || '').replace(/\/ingest\/?$/, '/exists');
}

// True only if the API positively says the item is known. Any error (including
// 404 from an older API without the endpoint) -> false, i.e. old behaviour.
export async function trendExists(sourceUrl) {
  if (config.dryRun || !config.apiUrl) return false;
  try {
    const response = await axios.get(existsUrl(), {
      params: { sourceUrl },
      timeout: 10000,
      headers: { 'X-KRETEA-AUTH': config.kreteaAuthSecret }
    });
    return response.data?.exists === true;
  } catch {
    return false;
  }
}

// Resolves true when the item was stored (or in a dry run), false otherwise; never throws.
export async function sendTrendToApi(trendData) {
  if (config.dryRun) {
    console.log('[DRY RUN] Skipping API call. Data to be sent:', JSON.stringify(trendData, null, 2));
    return true;
  }

  try {
    await withRetry(() => apiClient.post('', trendData), {
      shouldRetry: isRetryableHttpError,
      onRetry: (error, attempt, delayMs) => console.warn(
        `  - Ingest attempt ${attempt} failed (${error.response?.status ?? error.code ?? error.message}), retrying in ${delayMs / 1000}s...`)
    });
    console.log(`Successfully sent trend to API: ${trendData.sourceUrl}`);
    return true;
  } catch (error) {
    if (error.response && error.response.status === 409) {
      console.info(`Already exists (409), skipped: ${trendData.sourceUrl}`);
    } else if (error.response) {
      console.error(`API Error when sending ${trendData.sourceUrl} - Status: ${error.response.status}`);
    } else if (error.request) {
      console.error(`No response received from API for ${trendData.sourceUrl}. Ensure backend is running.`);
    } else {
      console.error(`Error setting up API request for ${trendData.sourceUrl}:`, error.message);
    }
    return false;
  }
}
