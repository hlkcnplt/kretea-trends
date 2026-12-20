import Vibrant from 'node-vibrant';
import axios from 'axios';
import config from '../config/index.js';
import { normalizeTags, FALLBACK_TAGS } from '../lib/tags.js';
import { USER_AGENT } from '../lib/http.js';

let aiModelUrl = config.aiModelUrl;
let aiModelName = config.aiModelName;

export async function initIntelligence() {
  aiModelUrl = config.aiModelUrl;
  aiModelName = config.aiModelName;
  console.log(`[AI] Initialized with model: ${aiModelName} at ${aiModelUrl}`);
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
  try {
    const base64 = image.buffer.toString('base64');
    const mimeType = image.mimeType;
    const prompt = 'Output strictly a raw JSON array of exactly 3 popular UI/UX web design style tags identifying the aesthetics in this image. No markdown, no introduction.';

    const headers = {
      'Content-Type': 'application/json'
    };
    
    if (config.aiApiKey && config.aiApiKey !== 'no-key') {
      headers['Authorization'] = `Bearer ${config.aiApiKey}`;
    }

    const response = await axios.post(`${aiModelUrl}/v1/chat/completions`, {
      model: aiModelName,
      messages: [
        {
          role: 'user',
          content: [
            { type: 'text', text: prompt },
            {
              type: 'image_url',
              image_url: {
                url: `data:${mimeType};base64,${base64}`
              }
            }
          ]
        }
      ],
      temperature: 0.7
    }, {
      timeout: 30000,
      headers: headers
    });

    let text = response.data.choices[0].message.content;
    // Robustly extract JSON array if model adds extra text
    const jsonMatch = text.match(/\[.*\]/s);
    if (jsonMatch) {
      text = jsonMatch[0];
    } else {
      text = text.replace(/```json/g, '').replace(/```/g, '').trim();
    }
    
    return normalizeTags(JSON.parse(text));
  } catch (error) {
    if (error.response) {
      console.error(`Local AI error [${error.response.status}]:`, error.response.data);
    } else {
      console.error('Local AI error:', error.message);
    }
    return [...FALLBACK_TAGS];
  }
}