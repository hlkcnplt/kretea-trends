import axios from 'axios';
import { TAG_PROMPT, parseTagText, FALLBACK_TAGS } from '../lib/tags.js';

// A tagger turns an image ({buffer, mimeType}) into normalized style tags.
// Every failure resolves to FALLBACK_TAGS so one bad item never stops a run.
// AI_PROVIDER picks the implementation: the local OpenAI-compatible server
// (default) or Amazon Bedrock (Lambda).

export const AI_PROVIDERS = ['openai-compatible', 'bedrock'];

export function createTagger(config, deps = {}) {
  switch (config.aiProvider) {
    case 'bedrock':
      return createBedrockTagger(config, deps);
    case 'openai-compatible':
    case undefined:
      return createOpenAiCompatibleTagger(config, deps);
    default:
      throw new Error(`Unknown AI_PROVIDER "${config.aiProvider}". Known: ${AI_PROVIDERS.join(', ')}.`);
  }
}

function newUsage() {
  return { calls: 0, failures: 0, inputTokens: 0, outputTokens: 0 };
}

export function createOpenAiCompatibleTagger(config, { http = axios } = {}) {
  const usage = newUsage();
  const headers = { 'Content-Type': 'application/json' };
  if (config.aiApiKey && config.aiApiKey !== 'no-key') {
    headers.Authorization = `Bearer ${config.aiApiKey}`;
  }
  return {
    name: `openai-compatible ${config.aiModelName} at ${config.aiModelUrl}`,
    usage,
    async tag(image) {
      usage.calls++;
      try {
        const response = await http.post(`${config.aiModelUrl}/v1/chat/completions`, {
          model: config.aiModelName,
          messages: [{
            role: 'user',
            content: [
              { type: 'text', text: TAG_PROMPT },
              { type: 'image_url', image_url: { url: `data:${image.mimeType};base64,${image.buffer.toString('base64')}` } },
            ],
          }],
          temperature: 0.7,
        }, { timeout: 30000, headers });
        usage.inputTokens += response.data.usage?.prompt_tokens ?? 0;
        usage.outputTokens += response.data.usage?.completion_tokens ?? 0;
        const text = response.data.choices?.[0]?.message?.content;
        return countFallback(usage, parseTagText(text), text);
      } catch (error) {
        usage.failures++;
        if (error.response) {
          console.error(`Local AI error [${error.response.status}]:`, error.response.data);
        } else {
          console.error('Local AI error:', error.message);
        }
        return [...FALLBACK_TAGS];
      }
    },
  };
}

// Converse accepts these formats; anything else (avif, svg, ...) is not sent.
const CONVERSE_FORMATS = { 'image/jpeg': 'jpeg', 'image/jpg': 'jpeg', 'image/png': 'png', 'image/gif': 'gif', 'image/webp': 'webp' };
// Converse limit per image is 3.75 MB; bigger images are skipped, not resized.
export const MAX_CONVERSE_IMAGE_BYTES = 3.75 * 1024 * 1024;

// Spaces calls so at most maxRpm start per minute (Bedrock on-demand quotas are
// per minute and low on new accounts, e.g. 20 for Nova Lite cross-region).
export function createRateLimiter(maxRpm, { now = Date.now, sleep = (ms) => new Promise((r) => setTimeout(r, ms)) } = {}) {
  const intervalMs = maxRpm > 0 ? 60000 / maxRpm : 0;
  let nextAt = 0;
  return async () => {
    const wait = nextAt - now();
    nextAt = Math.max(nextAt, now()) + intervalMs;
    if (wait > 0) await sleep(wait);
  };
}

export function createBedrockTagger(config, { client, throttle = createRateLimiter(config.bedrockMaxRpm ?? 0) } = {}) {
  if (!config.bedrockModelId) throw new Error('BEDROCK_MODEL_ID is required when AI_PROVIDER=bedrock.');
  const usage = newUsage();
  let clientPromise = client ? Promise.resolve(client) : null;
  // Loaded lazily so local runs with the default provider never load the AWS SDK.
  const getClient = () => (clientPromise ??= import('@aws-sdk/client-bedrock-runtime')
    .then(({ BedrockRuntimeClient }) => new BedrockRuntimeClient({ region: config.bedrockRegion, maxAttempts: 5, retryMode: 'adaptive' })));

  return {
    name: `bedrock ${config.bedrockModelId} (${config.bedrockRegion})`,
    usage,
    async tag(image) {
      const format = CONVERSE_FORMATS[image.mimeType];
      if (!format || image.buffer.length > MAX_CONVERSE_IMAGE_BYTES) {
        console.warn(`  - Image not sent to Bedrock (${image.mimeType}, ${image.buffer.length} bytes).`);
        usage.failures++;
        return [...FALLBACK_TAGS];
      }
      usage.calls++;
      try {
        const { ConverseCommand } = await import('@aws-sdk/client-bedrock-runtime');
        const bedrock = await getClient();
        await throttle();
        const response = await bedrock.send(new ConverseCommand({
          modelId: config.bedrockModelId,
          messages: [{
            role: 'user',
            content: [
              { image: { format, source: { bytes: image.buffer } } },
              { text: TAG_PROMPT },
            ],
          }],
          // Three short tags fit easily; a low cap bounds the cost of a runaway answer.
          inferenceConfig: { maxTokens: 100, temperature: 0.3 },
        }), { abortSignal: AbortSignal.timeout(30000) });
        usage.inputTokens += response.usage?.inputTokens ?? 0;
        usage.outputTokens += response.usage?.outputTokens ?? 0;
        const text = response.output?.message?.content?.find((c) => typeof c.text === 'string')?.text;
        return countFallback(usage, parseTagText(text), text);
      } catch (error) {
        usage.failures++;
        console.error(`Bedrock error [${error.name}]:`, error.message);
        return [...FALLBACK_TAGS];
      }
    },
  };
}

function countFallback(usage, tags, text) {
  if (tags.length === 1 && tags[0] === FALLBACK_TAGS[0]) {
    usage.failures++;
    console.warn(`  - Unusable AI answer: ${String(text).slice(0, 200)}`);
  }
  return tags;
}
