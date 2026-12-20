import test from 'node:test';
import assert from 'node:assert/strict';
import { withRetry, isRetryableHttpError } from '../src/lib/retry.js';

const noSleep = { sleep: async () => {} };

test('withRetry: returns the first success', async () => {
  let calls = 0;
  const result = await withRetry(async () => { calls++; if (calls < 3) throw new Error('x'); return 'ok'; }, noSleep);
  assert.equal(result, 'ok');
  assert.equal(calls, 3);
});

test('withRetry: backs off exponentially and rethrows after the last attempt', async () => {
  const delays = [];
  let calls = 0;
  await assert.rejects(
    withRetry(async () => { calls++; throw new Error('down'); },
      { retries: 3, baseDelayMs: 100, sleep: async (ms) => { delays.push(ms); } }),
    /down/);
  assert.equal(calls, 4);
  assert.deepEqual(delays, [100, 200, 400]);
});

test('withRetry: does not retry when shouldRetry says no', async () => {
  let calls = 0;
  await assert.rejects(withRetry(async () => { calls++; throw new Error('bad'); },
    { ...noSleep, shouldRetry: () => false }));
  assert.equal(calls, 1);
});

test('isRetryableHttpError: network, 429 and 5xx only', () => {
  assert.equal(isRetryableHttpError({ request: {} }), true);
  assert.equal(isRetryableHttpError({ request: {}, response: { status: 503 } }), true);
  assert.equal(isRetryableHttpError({ request: {}, response: { status: 429 } }), true);
  for (const status of [400, 401, 404, 409]) {
    assert.equal(isRetryableHttpError({ request: {}, response: { status } }), false);
  }
  assert.equal(isRetryableHttpError(new Error('setup')), false);
});

test('withRetry: delayFor overrides the backoff; retryAfterMs reads the header', async () => {
  const { withRetry: wr, retryAfterMs } = await import('../src/lib/retry.js');
  const waits = [];
  let n = 0;
  const err = { response: { status: 429, headers: { 'retry-after': '7' } } };
  const result = await wr(async () => { if (n++ < 2) throw err; return 'ok'; }, {
    delayFor: (e) => retryAfterMs(e),
    sleep: async (ms) => waits.push(ms),
  });
  assert.equal(result, 'ok');
  assert.deepEqual(waits, [7000, 7000]);
  assert.equal(retryAfterMs({ response: { headers: {} } }), undefined);
  assert.equal(retryAfterMs({ response: { headers: { 'retry-after': '600' } } }), 65000);
});
