// Retry an async call with exponential backoff (baseDelayMs, 2x, 4x, ...).
// Only errors for which shouldRetry(error) is true are retried; the last error is rethrown.
export async function withRetry(fn, {
  retries = 3,
  baseDelayMs = 2000,
  shouldRetry = () => true,
  onRetry = () => {},
  sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
} = {}) {
  for (let attempt = 0; ; attempt++) {
    try {
      return await fn();
    } catch (error) {
      if (attempt >= retries || !shouldRetry(error)) throw error;
      const delayMs = baseDelayMs * 2 ** attempt;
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
