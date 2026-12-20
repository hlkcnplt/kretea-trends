import test from 'node:test';
import assert from 'node:assert/strict';
import { parseTagText } from '../src/lib/tags.js';
import { createTagger, createBedrockTagger, MAX_CONVERSE_IMAGE_BYTES } from '../src/services/taggers.js';

const image = { buffer: Buffer.from([0xff, 0xd8, 0xff]), mimeType: 'image/jpeg' };

test('parseTagText: plain, fenced and wrapped arrays', () => {
  assert.deepEqual(parseTagText('["Bento Grid","Dark Mode","Minimal"]'), ['Bento Grid', 'Dark Mode', 'Minimal']);
  assert.deepEqual(parseTagText('```json\n["A","B","C"]\n```'), ['A', 'B', 'C']);
  assert.deepEqual(parseTagText('Sure! ["A", "B", "C", "D"] hope it helps'), ['A', 'B', 'C']);
});

test('parseTagText: garbage falls back', () => {
  assert.deepEqual(parseTagText('no json here'), ['Uncategorized']);
  assert.deepEqual(parseTagText('[broken'), ['Uncategorized']);
  assert.deepEqual(parseTagText(undefined), ['Uncategorized']);
});

test('createTagger: picks provider, rejects unknown', () => {
  assert.match(createTagger({ aiModelUrl: 'http://x', aiModelName: 'm' }).name, /^openai-compatible/);
  assert.match(createTagger({ aiProvider: 'bedrock', bedrockModelId: 'm', bedrockRegion: 'r' }).name, /^bedrock m/);
  assert.throws(() => createTagger({ aiProvider: 'nope' }), /AI_PROVIDER/);
  assert.throws(() => createTagger({ aiProvider: 'bedrock' }), /BEDROCK_MODEL_ID/);
});

function fakeClient(response) {
  const calls = [];
  return {
    calls,
    async send(command) {
      calls.push(command.input);
      if (response instanceof Error) throw response;
      return response;
    },
  };
}

const config = { aiProvider: 'bedrock', bedrockModelId: 'eu.test-model', bedrockRegion: 'eu-north-1' };

test('bedrock tagger: sends image bytes + prompt, normalizes tags, counts tokens', async () => {
  const client = fakeClient({
    output: { message: { content: [{ text: '["Bold Typography","bold typography","Grid","Dark Mode"]' }] } },
    usage: { inputTokens: 1200, outputTokens: 15 },
  });
  const tagger = createBedrockTagger(config, { client });
  assert.deepEqual(await tagger.tag(image), ['Bold Typography', 'Grid', 'Dark Mode']);
  const input = client.calls[0];
  assert.equal(input.modelId, 'eu.test-model');
  assert.equal(input.messages[0].content[0].image.format, 'jpeg');
  assert.equal(input.messages[0].content[0].image.source.bytes, image.buffer);
  assert.match(input.messages[0].content[1].text, /JSON array of exactly 3/);
  assert.deepEqual(tagger.usage, { calls: 1, failures: 0, inputTokens: 1200, outputTokens: 15 });
});

test('bedrock tagger: errors and unusable answers fall back to Uncategorized', async () => {
  const failing = createBedrockTagger(config, { client: fakeClient(Object.assign(new Error('denied'), { name: 'AccessDeniedException' })) });
  assert.deepEqual(await failing.tag(image), ['Uncategorized']);
  assert.equal(failing.usage.failures, 1);

  const prose = createBedrockTagger(config, { client: fakeClient({ output: { message: { content: [{ text: 'I cannot' }] } } }) });
  assert.deepEqual(await prose.tag(image), ['Uncategorized']);
  assert.equal(prose.usage.failures, 1);
});

test('bedrock tagger: unsupported or oversized images are not sent', async () => {
  const client = fakeClient({});
  const tagger = createBedrockTagger(config, { client });
  assert.deepEqual(await tagger.tag({ buffer: Buffer.alloc(1), mimeType: 'image/avif' }), ['Uncategorized']);
  assert.deepEqual(await tagger.tag({ buffer: Buffer.alloc(MAX_CONVERSE_IMAGE_BYTES + 1), mimeType: 'image/png' }), ['Uncategorized']);
  assert.equal(client.calls.length, 0);
});

test('openai-compatible tagger: same prompt, parses chat completion', async () => {
  const posts = [];
  const http = {
    async post(url, body) {
      posts.push({ url, body });
      return { data: { choices: [{ message: { content: '["A","B","C"]' } }], usage: { prompt_tokens: 10, completion_tokens: 5 } } };
    },
  };
  const tagger = createTagger({ aiModelUrl: 'http://llm', aiModelName: 'm', aiApiKey: 'no-key' }, { http });
  assert.deepEqual(await tagger.tag(image), ['A', 'B', 'C']);
  assert.equal(posts[0].url, 'http://llm/v1/chat/completions');
  assert.match(posts[0].body.messages[0].content[0].text, /Title Case/);
  assert.equal(tagger.usage.inputTokens, 10);
});

test('createRateLimiter: spaces calls by 60s / maxRpm', async () => {
  let t = 0;
  const waits = [];
  const limit = (await import('../src/services/taggers.js')).createRateLimiter(20, {
    now: () => t,
    sleep: async (ms) => { waits.push(ms); t += ms; },
  });
  await limit(); await limit(); await limit();
  assert.deepEqual(waits, [3000, 3000]);
  t += 10000; // idle longer than the interval: no wait
  await limit();
  assert.deepEqual(waits, [3000, 3000]);
});
