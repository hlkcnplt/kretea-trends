import Vibrant from 'node-vibrant';
import axios from 'axios';
import config from '../config/index.js';
import { createTagger } from './taggers.js';
import { USER_AGENT } from '../lib/http.js';

let tagger;

export async function initIntelligence() {
  tagger = createTagger(config);
  console.log(`[AI] Initialized: ${tagger.name}`);
}

// Token/call counters of the current tagger (for logs and cost estimates).
export function tagUsage() {
  return tagger?.usage;
}

function detectMimeType(url) {
  const lower = url.split('?')[0].toLowerCase();
  if (lower.endsWith('.png')) return 'image/png';
  if (lower.endsWith('.webp')) return 'image/webp';
  if (lower.endsWith('.gif')) return 'image/gif';
  return 'image/jpeg';
}

const MAX_IMAGE_BYTES = 15 * 1024 * 1024;

// Download an image once (with a timeout and size cap) so colour extraction and
// the AI step share it instead of each fetching the URL.
export async function fetchImage(url) {
  const response = await axios.get(url, {
    responseType: 'arraybuffer',
    timeout: 15000,
    maxContentLength: MAX_IMAGE_BYTES,
    headers: { 'User-Agent': USER_AGENT }
  });
  const contentType = response.headers['content-type'] || detectMimeType(url);
  const mimeType = contentType.split(';')[0].trim().toLowerCase();
  if (!mimeType.startsWith('image/')) {
    throw new Error(`Not an image (${mimeType}): ${url}`);
  }
  return { buffer: Buffer.from(response.data), mimeType };
}

export async function extractColors(image) {
  try {
    const palette = await Vibrant.from(image.buffer).getPalette();
    const colors = [];
    if (palette.Vibrant) colors.push(palette.Vibrant.hex);
    if (palette.DarkVibrant) colors.push(palette.DarkVibrant.hex);
    if (palette.Muted) colors.push(palette.Muted.hex);
    return colors.slice(0, 3);
  } catch (error) {
    console.warn('  - Colour extraction failed:', error.message);
    return [];
  }
}

export async function generateDesignTags(image) {
  return tagger.tag(image);
}
