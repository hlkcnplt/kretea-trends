import test from 'node:test';
import assert from 'node:assert/strict';
import { normalizeTags } from '../src/lib/tags.js';
import { pickImageUrl } from '../src/lib/srcset.js';
import { parseBool } from '../src/lib/env.js';
import { existsUrl } from '../src/services/api.js';

test('normalizeTags: non-array falls back', () => {
  assert.deepEqual(normalizeTags('x'), ['Uncategorized']);
  assert.deepEqual(normalizeTags(null), ['Uncategorized']);
  assert.deepEqual(normalizeTags({}), ['Uncategorized']);
  assert.deepEqual(normalizeTags([]), ['Uncategorized']);
  assert.deepEqual(normalizeTags([1, '', '   ', null]), ['Uncategorized']);
});

test('normalizeTags: trims, dedupes case-insensitively, caps at 3 and 40 chars', () => {
  assert.deepEqual(normalizeTags([' Bento ', 'bento', 'Dark', 'Minimal', 'Extra']), ['Bento', 'Dark', 'Minimal']);
  assert.deepEqual(normalizeTags(['a'.repeat(41), 'ok']), ['ok']);
  assert.deepEqual(normalizeTags([5, 'Fine']), ['Fine']);
});

test('pickImageUrl: plain, srcset, relative, invalid', () => {
  const base = 'https://www.awwwards.com/websites/';
  assert.equal(pickImageUrl('https://a.com/x.jpg', base), 'https://a.com/x.jpg');
  assert.equal(pickImageUrl('https://a.com/1.jpg 1x, https://a.com/2.jpg 2x', base), 'https://a.com/1.jpg');
  assert.equal(pickImageUrl('https://a.com/2.jpg 2x, https://a.com/1.jpg 1x', base), 'https://a.com/1.jpg');
  assert.equal(pickImageUrl('/img/a.jpg 2x', base), 'https://www.awwwards.com/img/a.jpg');
  assert.equal(pickImageUrl('https://a.com/w_1,h_2/x.jpg 1x, https://a.com/y.jpg 2x', base), 'https://a.com/w_1,h_2/x.jpg');
  assert.equal(pickImageUrl('', base), null);
  assert.equal(pickImageUrl(undefined, base), null);
});

test('parseBool', () => {
  assert.equal(parseBool('false'), false);
  assert.equal(parseBool('FALSE'), false);
  assert.equal(parseBool('0'), false);
  assert.equal(parseBool('true'), true);
  assert.equal(parseBool(' 1 '), true);
  assert.equal(parseBool(undefined), false);
  assert.equal(parseBool('', true), true);
  assert.equal(parseBool('garbage'), false);
});

test('existsUrl derives sibling of ingest URL', () => {
  assert.equal(existsUrl('http://h/v1/trends/ingest'), 'http://h/v1/trends/exists');
  assert.equal(existsUrl('http://h/v1/trends/ingest/'), 'http://h/v1/trends/exists');
});
