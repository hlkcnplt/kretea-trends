// Generic, identifiable User-Agent for every outgoing request (no personal data).
export const USER_AGENT = 'kretea-trends-worker/1.0 (+https://github.com/hlkcnplt/kretea-trends)';
// Product token matched against robots.txt groups.
export const ROBOTS_TOKEN = 'kretea-trends-worker';

// Run fn over items with at most `limit` calls in flight; results keep input order.
export async function mapLimit(items, limit, fn) {
  const results = new Array(items.length);
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const i = next++;
      results[i] = await fn(items[i], i);
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
  return results;
}
