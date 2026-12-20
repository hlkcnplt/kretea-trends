import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parseFeed, cleanTitle } from '../src/lib/feed.js';
import { isPathAllowed } from '../src/lib/robots.js';
import { mapLimit } from '../src/lib/http.js';
import { parseList } from '../src/lib/env.js';
import { RSS_SOURCES, selectSources, toTrends, fetchSourceTrends, collectRssTrends } from '../src/sources/rss.js';

const fixture = (name) => readFileSync(new URL(`./fixtures/${name}.xml`, import.meta.url), 'utf8');
const source = (name) => RSS_SOURCES.find((s) => s.name === name);
const trendsOf = (name) => toTrends(source(name), parseFeed(fixture(name)));
const pick = (trends) => trends.map(({ sourceUrl, imageUrl, title }) => ({ sourceUrl, imageUrl, title }));

test('adapter awwwards: image from description, entities decoded, items without image dropped', () => {
  assert.deepEqual(pick(trendsOf('awwwards')), [
    { sourceUrl: 'https://www.awwwards.com/sites/example-studio', imageUrl: 'https://www.awwwards.com/awards/submissions/2026/10/example.png', title: 'Example Studio' },
    { sourceUrl: 'https://www.awwwards.com/sites/rock-roll', imageUrl: 'https://www.awwwards.com/awards/submissions/2026/10/rock.jpg', title: 'Rock & Roll | Home' },
  ]);
});

test('adapter behance: mangled "?" titles cleaned or replaced by the fallback', () => {
  assert.deepEqual(pick(trendsOf('behance')), [
    { sourceUrl: 'https://www.behance.net/gallery/100000001/_', imageUrl: 'https://mir-s3-cdn-cf.behance.net/projects/404/one.jpg', title: 'Behance Project' },
    { sourceUrl: 'https://www.behance.net/gallery/100000002/Brand-Identity', imageUrl: 'https://mir-s3-cdn-cf.behance.net/projects/404/two.jpg', title: 'Brand Identity 2026' },
  ]);
});

test('adapter siteinspire: first media:content wins', () => {
  assert.deepEqual(pick(trendsOf('siteinspire')), [
    { sourceUrl: 'https://www.siteinspire.com/website/1-pale-hall', imageUrl: 'https://r2.siteinspire.com/cdn-cgi/image/width=1600,height=1000/abc.jpg', title: 'Palé Hall' },
  ]);
});

test('parseFeed: raw (unescaped) HTML inside <description>', () => {
  assert.deepEqual(pick(toTrends({ fallbackTitle: 'X' }, parseFeed(fixture('raw-html-description')))), [
    { sourceUrl: 'https://land-book.com/websites/1-example', imageUrl: 'https://cdn.land-book.com/image/0x0:2880x4320/600x0/filters:format(jpeg)/website/1/shot?signature=abc&v=2', title: 'Example | Collaborative AI' },
  ]);
});

test('adapter minimalgallery: img src (not srcset) from CDATA description', () => {
  assert.deepEqual(pick(trendsOf('minimalgallery')), [
    { sourceUrl: 'https://minimal.gallery/mathi/', imageUrl: 'https://minimal.gallery/wp-content/uploads/2026/11/mathi.jpg', title: 'mathi Inc.' },
  ]);
});

test('adapter lapaninja: entity-escaped HTML description', () => {
  assert.deepEqual(pick(trendsOf('lapaninja')), [
    { sourceUrl: 'https://www.lapa.ninja/post/furies/', imageUrl: 'https://cdn.lapa.ninja/assets/videos-poster/furies-poster.jpg', title: 'Furies' },
  ]);
});

test('adapter abduzeedo: image enclosure preferred over inline image', () => {
  assert.deepEqual(pick(trendsOf('abduzeedo')), [
    { sourceUrl: 'https://abduzeedo.com/kotos-new-identity/', imageUrl: 'https://cms.abduzeedo.com/sites/default/files/originals/hero.jpg', title: "Koto's New Identity" },
  ]);
});

test('parseFeed: Atom entries, alternate link, relative image resolved', () => {
  const trends = toTrends({ fallbackTitle: 'X' }, parseFeed(fixture('atom')));
  assert.deepEqual(pick(trends), [{ sourceUrl: 'https://example.com/entry/1', imageUrl: 'https://example.com/images/one.png', title: 'Atom Entry' }]);
});

test('toTrends: dedupes by sourceUrl, honours maxItems, sets empty tags/colors', () => {
  const items = [
    { title: 'A', link: 'https://a.test/1', images: ['https://a.test/1.jpg'] },
    { title: 'A again', link: 'https://a.test/1', images: ['https://a.test/1.jpg'] },
    { title: 'Bad', link: 'javascript:alert(1)', images: ['https://a.test/x.jpg'] },
    { title: 'B', link: 'https://a.test/2', images: ['data:image/png;base64,xx', 'https://a.test/2.jpg'] },
    { title: 'C', link: 'https://a.test/3', images: ['https://a.test/3.jpg'] },
  ];
  const trends = toTrends({ fallbackTitle: 'X' }, items, 2);
  assert.deepEqual(trends.map((t) => t.sourceUrl), ['https://a.test/1', 'https://a.test/2']);
  assert.equal(trends[1].imageUrl, 'https://a.test/2.jpg');
  assert.deepEqual(trends[0].styleTags, []);
  assert.deepEqual(trends[0].primaryColors, []);
});

test('cleanTitle', () => {
  assert.equal(cleanTitle('  Studio ??? Site  ', 'F'), 'Studio Site');
  assert.equal(cleanTitle('?? | ???', 'F'), 'F');
  assert.equal(cleanTitle('Why?', 'F'), 'Why?');
  assert.equal(cleanTitle('', 'F'), 'F');
  assert.equal(cleanTitle(undefined, 'F'), 'F');
});

test('isPathAllowed', () => {
  const robots = [
    'User-agent: badbot', 'Disallow: /',
    '', 'User-agent: *', 'Disallow: /feed', 'Disallow: /*/feed', 'Allow: /feed/public$', 'Disallow: /private/ # comment',
  ].join('\n');
  assert.equal(isPathAllowed(robots, '/feed/'), false);
  assert.equal(isPathAllowed(robots, '/blog/feed'), false);
  assert.equal(isPathAllowed(robots, '/feed/public'), true);
  assert.equal(isPathAllowed(robots, '/websites'), true);
  assert.equal(isPathAllowed(robots, '/private/x'), false);
  assert.equal(isPathAllowed(robots, '/anything', 'badbot'), false);
  assert.equal(isPathAllowed('', '/feed'), true);
  assert.equal(isPathAllowed('User-agent: *\nDisallow:', '/feed'), true);
});

test('selectSources / parseList', () => {
  assert.equal(selectSources([]).length, RSS_SOURCES.length);
  assert.deepEqual(selectSources(parseList(' Behance, lapaninja ,')).map((s) => s.name), ['behance', 'lapaninja']);
  assert.throws(() => selectSources(['nope']), /Unknown RSS_SOURCES: nope/);
});

test('mapLimit keeps order and limits concurrency', async () => {
  let active = 0; let peak = 0;
  const out = await mapLimit([30, 10, 20, 5], 2, async (ms, i) => {
    active++; peak = Math.max(peak, active);
    await new Promise((r) => setTimeout(r, ms));
    active--;
    return i;
  });
  assert.deepEqual(out, [0, 1, 2, 3]);
  assert.equal(peak, 2);
});

// Fake fetch: routes by URL, records request headers.
function fakeFetch(routes) {
  const calls = [];
  const impl = async (url, init) => {
    calls.push({ url, headers: init.headers });
    const r = typeof routes[url] === 'function' ? routes[url]() : routes[url];
    if (!r) throw new Error(`unexpected fetch ${url}`);
    return new Response(r.status === 304 ? null : r.body ?? '', { status: r.status ?? 200, headers: r.headers });
  };
  return { impl, calls };
}

test('fetchSourceTrends: polite UA, conditional GET, 304 reuses cached items', async () => {
  const src = source('lapaninja');
  let feedHits = 0;
  const { impl, calls } = fakeFetch({
    'https://www.lapa.ninja/robots.txt': { body: 'User-agent: *\nDisallow: /api/' },
    [src.url]: () => (feedHits++ === 0
      ? { body: fixture('lapaninja'), headers: { etag: '"v1"', 'last-modified': 'Sun, 20 Dec 2026 09:19:05 GMT' } }
      : { status: 304 }),
  });
  const cache = new Map();
  const robotsCache = new Map();
  const first = await fetchSourceTrends(src, { fetchImpl: impl, cache, robotsCache });
  const second = await fetchSourceTrends(src, { fetchImpl: impl, cache, robotsCache });
  assert.equal(first.length, 1);
  assert.deepEqual(second, first);
  assert.match(calls[0].headers['User-Agent'], /^kretea-trends-worker\//);
  const feedCalls = calls.filter((c) => c.url === src.url);
  assert.equal(feedCalls[0].headers['If-None-Match'], undefined);
  assert.equal(feedCalls[1].headers['If-None-Match'], '"v1"');
  assert.equal(feedCalls[1].headers['If-Modified-Since'], 'Sun, 20 Dec 2026 09:19:05 GMT');
  assert.equal(calls.filter((c) => c.url.endsWith('/robots.txt')).length, 1);
});

test('fetchSourceTrends: skips feeds disallowed by robots.txt or when robots.txt errors', async () => {
  const src = source('awwwards');
  const disallow = fakeFetch({ 'https://www.awwwards.com/robots.txt': { body: 'User-agent: *\nDisallow: /feed' } });
  assert.deepEqual(await fetchSourceTrends(src, { fetchImpl: disallow.impl, cache: new Map() }), []);
  assert.equal(disallow.calls.length, 1);
  const unavailable = fakeFetch({ 'https://www.awwwards.com/robots.txt': { status: 503 } });
  assert.deepEqual(await fetchSourceTrends(src, { fetchImpl: unavailable.impl, cache: new Map() }), []);
  const missing = fakeFetch({ 'https://www.awwwards.com/robots.txt': { status: 404 }, [src.url]: { body: fixture('awwwards') } });
  assert.equal((await fetchSourceTrends(src, { fetchImpl: missing.impl, cache: new Map() })).length, 2);
});

test('collectRssTrends: a failing feed yields an empty list, others still load', async () => {
  const { impl } = fakeFetch({
    'https://www.behance.net/robots.txt': { status: 404 },
    'https://minimal.gallery/robots.txt': { status: 404 },
    [source('behance').url]: { status: 429 },
    [source('minimalgallery').url]: { body: fixture('minimalgallery') },
  });
  const result = await collectRssTrends(selectSources(['behance', 'minimalgallery']), { fetchImpl: impl, cache: new Map() });
  assert.deepEqual(result.map((r) => [r.name, r.trends.length]), [['behance', 0], ['minimalgallery', 1]]);
});
