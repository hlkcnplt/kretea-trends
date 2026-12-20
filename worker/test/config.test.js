import test from 'node:test';
import assert from 'node:assert/strict';
import { validateConfig } from '../src/config/index.js';

const base = {
  apiUrl: 'https://api.example.com/v1/trends/ingest',
  kreteaAuthSecret: 's',
  aiModelUrl: 'http://127.0.0.1:1234',
  dryRun: false,
};

test('validateConfig: accepts a complete config', () => {
  assert.doesNotThrow(() => validateConfig(base));
});

test('validateConfig: requires API_URL and secret unless DRY_RUN', () => {
  assert.throws(() => validateConfig({ ...base, apiUrl: '' }), /API_URL/);
  assert.throws(() => validateConfig({ ...base, kreteaAuthSecret: undefined }), /KRETEA_AUTH_SECRET/);
  assert.doesNotThrow(() => validateConfig({ ...base, apiUrl: '', kreteaAuthSecret: '', dryRun: true }));
});

test('validateConfig: rejects malformed URLs', () => {
  assert.throws(() => validateConfig({ ...base, apiUrl: 'localhost:8080/v1/trends/ingest' }), /API_URL/);
  assert.throws(() => validateConfig({ ...base, apiUrl: 'https://api.example.com/v1/trends' }), /ingest/);
  assert.throws(() => validateConfig({ ...base, aiModelUrl: 'not a url' }), /AI_MODEL_URL/);
});

test('validateConfig: bedrock provider needs a model id, not AI_MODEL_URL', () => {
  const bedrock = { ...base, aiProvider: 'bedrock', aiModelUrl: 'unused', bedrockModelId: 'eu.amazon.nova-lite-v1:0' };
  assert.doesNotThrow(() => validateConfig(bedrock));
  assert.throws(() => validateConfig({ ...bedrock, bedrockModelId: '' }), /BEDROCK_MODEL_ID/);
  assert.throws(() => validateConfig({ ...base, aiProvider: 'other' }), /AI_PROVIDER/);
});
