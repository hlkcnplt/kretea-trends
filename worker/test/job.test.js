import test from 'node:test';
import assert from 'node:assert/strict';
import { runJob } from '../src/job.js';

const trend = (n) => ({ sourceUrl: `https://ex.com/${n}`, imageUrl: `https://ex.com/${n}.jpg`, styleTags: [], primaryColors: [] });

function deps({ known = new Set(), failSend = new Set() } = {}) {
  const sent = [];
  return {
    sent,
    collectRssTrends: async () => [
      { name: 'a', trends: [trend(1), trend(2), trend(3)] },
      { name: 'b', trends: [trend(4), trend(5)] },
    ],
    trendExists: async (url) => known.has(url),
    fetchImage: async () => ({ buffer: Buffer.alloc(1), mimeType: 'image/jpeg' }),
    extractColors: async () => ['#000000'],
    generateDesignTags: async () => ['A', 'B', 'C'],
    sendTrendToApi: async (t) => {
      sent.push(t.sourceUrl);
      return !failSend.has(t.sourceUrl);
    },
  };
}

test('runJob: skips known items and counts results', async () => {
  const d = deps({ known: new Set(['https://ex.com/2']), failSend: new Set(['https://ex.com/5']) });
  const stats = await runJob([], { deps: d });
  assert.deepEqual(d.sent, ['https://ex.com/1', 'https://ex.com/3', 'https://ex.com/4', 'https://ex.com/5']);
  assert.equal(stats.candidates, 5);
  assert.equal(stats.known, 1);
  assert.equal(stats.processed, 4);
  assert.equal(stats.ingested, 3);
  assert.equal(stats.failed, 1);
  assert.equal(stats.capped, false);
});

test('runJob: maxNewItems caps new items across sources; known ones do not count', async () => {
  const d = deps({ known: new Set(['https://ex.com/1']) });
  const stats = await runJob([], { deps: d, maxNewItems: 3 });
  assert.deepEqual(d.sent, ['https://ex.com/2', 'https://ex.com/3', 'https://ex.com/4']);
  assert.equal(stats.capped, true);
});

test('runJob: shouldStop ends the run before the next item', async () => {
  const d = deps();
  const stats = await runJob([], { deps: d, shouldStop: () => d.sent.length >= 2 });
  assert.deepEqual(d.sent, ['https://ex.com/1', 'https://ex.com/2']);
  assert.equal(stats.stoppedEarly, true);
});

test('runJob: an item that throws does not stop the source', async () => {
  const d = deps();
  d.fetchImage = async (url) => {
    if (url.endsWith('/1.jpg')) throw new Error('timeout');
    return { buffer: Buffer.alloc(1), mimeType: 'image/jpeg' };
  };
  const stats = await runJob([], { deps: d });
  assert.equal(stats.failed, 1);
  assert.equal(stats.ingested, 4);
});
