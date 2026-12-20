import { parseFeed, cleanTitle } from '../lib/feed.js';
import { isPathAllowed } from '../lib/robots.js';
import { USER_AGENT, ROBOTS_TOKEN, mapLimit } from '../lib/http.js';

// Official RSS feeds of design galleries. Each adapter maps a feed item to
// {sourceUrl, imageUrl, title}; the generic parser already finds the image in
// media:content, enclosures or the item HTML, so adapters only add what differs.
export const RSS_SOURCES = [
  { name: 'awwwards', url: 'https://www.awwwards.com/feed/', fallbackTitle: 'Awwwards Design' },
  { name: 'behance', url: 'https://www.behance.net/feeds/projects', fallbackTitle: 'Behance Project' },
  { name: 'siteinspire', url: 'https://www.siteinspire.com/websites/feed', fallbackTitle: 'Siteinspire Website' },
  { name: 'minimalgallery', url: 'https://minimal.gallery/feed/', fallbackTitle: 'Minimal Gallery Website' },
  { name: 'lapaninja', url: 'https://www.lapa.ninja/rss.xml', fallbackTitle: 'Lapa Ninja Landing Page' },
  { name: 'abduzeedo', url: 'https://abduzeedo.com/rss.xml', fallbackTitle: 'Abduzeedo Feature' },
];

const TIMEOUT_MS = 15000;
const MAX_FEED_BYTES = 5 * 1024 * 1024;
const FEED_CONCURRENCY = 3;

// names: list of source names, or empty/undefined for all. Unknown names throw.
export function selectSources(names) {
  if (!names?.length) return RSS_SOURCES;
  const unknown = names.filter((n) => !RSS_SOURCES.some((s) => s.name === n));
  if (unknown.length) {
    throw new Error(`Unknown RSS_SOURCES: ${unknown.join(', ')}. Known: ${RSS_SOURCES.map((s) => s.name).join(', ')}.`);
  }
  return RSS_SOURCES.filter((s) => names.includes(s.name));
}

function httpUrl(value, base) {
  try {
    const url = new URL(value, base);
    return ['http:', 'https:'].includes(url.protocol) ? url.href : null;
  } catch {
    return null;
  }
}

export function toTrends(source, items, maxItems = Infinity) {
  const trends = [];
  const seen = new Set();
  for (const item of items) {
    if (trends.length >= maxItems) break;
    const sourceUrl = httpUrl(item.link);
    const imageUrl = item.images.map((src) => httpUrl(src, sourceUrl)).find(Boolean);
    if (!sourceUrl || !imageUrl || seen.has(sourceUrl)) continue;
    seen.add(sourceUrl);
    trends.push({
      sourceUrl,
      imageUrl,
      title: cleanTitle(item.title, source.fallbackTitle),
      styleTags: [],
      primaryColors: [],
    });
  }
  return trends;
}

const get = (fetchImpl, url, headers = {}) => fetchImpl(url, {
  headers: { 'User-Agent': USER_AGENT, ...headers },
  signal: AbortSignal.timeout(TIMEOUT_MS),
});

// RFC 9309: 4xx -> no restrictions; 5xx or unreachable -> assume fully disallowed.
async function robotsAllows(url, fetchImpl, robotsCache) {
  const { origin, pathname, search } = new URL(url);
  if (!robotsCache.has(origin)) {
    robotsCache.set(origin, get(fetchImpl, `${origin}/robots.txt`)
      .then((res) => (res.ok ? res.text() : res.status < 500 ? '' : null))
      .catch(() => null));
  }
  const robotsTxt = await robotsCache.get(origin);
  return robotsTxt !== null && isPathAllowed(robotsTxt, pathname + search, ROBOTS_TOKEN);
}

// Conditional GET state per feed URL: {etag, lastModified, items}. Kept in memory
// across scheduled runs; on 304 the cached items are reused (the API's exists
// check skips the ones already stored).
const feedCache = new Map();

export async function fetchSourceTrends(source, {
  fetchImpl = fetch, maxItems, robotsCache = new Map(), cache = feedCache,
} = {}) {
  if (!(await robotsAllows(source.url, fetchImpl, robotsCache))) {
    console.warn(`[rss:${source.name}] robots.txt disallows ${source.url}, skipping.`);
    return [];
  }
  const cached = cache.get(source.url);
  const headers = {
    Accept: 'application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.8, */*;q=0.1',
    ...(cached?.etag && { 'If-None-Match': cached.etag }),
    ...(cached?.lastModified && { 'If-Modified-Since': cached.lastModified }),
  };
  const res = await get(fetchImpl, source.url, headers);
  let items;
  if (res.status === 304 && cached) {
    items = cached.items;
  } else {
    if (!res.ok) throw new Error(`HTTP ${res.status} for ${source.url}`);
    const xml = await res.text();
    if (xml.length > MAX_FEED_BYTES) throw new Error(`Feed larger than ${MAX_FEED_BYTES} bytes: ${source.url}`);
    items = parseFeed(xml);
    const etag = res.headers.get('etag');
    const lastModified = res.headers.get('last-modified');
    if (etag || lastModified) cache.set(source.url, { etag, lastModified, items });
  }
  return toTrends(source, items, maxItems);
}

// Fetch all feeds with modest concurrency. Returns [{name, trends}] in source
// order; a failing feed yields an empty list instead of failing the run.
export async function collectRssTrends(sources, options = {}) {
  const shared = { robotsCache: new Map(), ...options }; // one robots.txt fetch per host per run
  return mapLimit(sources, FEED_CONCURRENCY, async (source) => {
    try {
      const trends = await fetchSourceTrends(source, shared);
      console.log(`[rss:${source.name}] ${trends.length} candidate(s).`);
      return { name: source.name, trends };
    } catch (error) {
      console.error(`[rss:${source.name}] feed failed: ${error.message}`);
      return { name: source.name, trends: [] };
    }
  });
}
