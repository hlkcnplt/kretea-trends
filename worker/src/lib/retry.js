// Retry an async call with exponential backoff (baseDelayMs, 2x, 4x, ...).
// Only errors for which shouldRetry(error) is true are retried; the last error is rethrown.
export async function withRetry(fn, {
  retries = 3,
  baseDelayMs = 2000,
  shouldRetry = () => true,
  onRetry = () => {},
  delayFor = () => undefined, // optional override in ms (e.g. from Retry-After)
  sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
} = {}) {
  for (let attempt = 0; ; attempt++) {
    try {
      return await fn();
    } catch (error) {
      if (attempt >= retries || !shouldRetry(error)) throw error;
      const delayMs = delayFor(error, attempt) ?? baseDelayMs * 2 ** attempt;
      onRetry(error, attempt + 1, delayMs);
      await sleep(delayMs);
    }
  }
}

// Axios errors worth retrying: no response (network error, timeout), 429 or 5xx.
// 4xx such as 400/401/409 will not change on a retry.
export function isRetryableHttpError(error) {
  const status = error?.response?.status;
  if (status !== undefined) return status === 429 || status >= 500;
  return Boolean(error?.request);
}

// Retry-After (seconds) of an axios error response, in ms, capped; undefined if absent.
export function retryAfterMs(error, maxMs = 65000) {
  const seconds = Number(error?.response?.headers?.['retry-after']);
  return Number.isFinite(seconds) && seconds >= 0 ? Math.min(seconds * 1000, maxMs) : undefined;
}
