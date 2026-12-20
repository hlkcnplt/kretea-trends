import test from 'node:test';
import assert from 'node:assert/strict';
import { assertBrowserAvailable, findBrowser } from '../src/scrapers/browser.js';

test('findBrowser: returns an existing executable path', () => {
  assert.equal(findBrowser(() => process.execPath), process.execPath);
});

test('findBrowser: null when the path is missing or lookup throws', () => {
  assert.equal(findBrowser(() => '/nonexistent/chrome'), null);
  assert.equal(findBrowser(() => ''), null);
  assert.equal(findBrowser(() => { throw new Error('no cache'); }), null);
});

test('assertBrowserAvailable: clear message pointing at the chrome image target', () => {
  assert.throws(() => assertBrowserAvailable(() => '/nonexistent/chrome'), /ENABLE_PUPPETEER_SCRAPERS.*--target chrome/);
});
