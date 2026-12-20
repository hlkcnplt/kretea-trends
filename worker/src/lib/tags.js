export const FALLBACK_TAGS = ['Uncategorized'];

// Validate/clean AI-produced tags: array of non-empty strings, trimmed,
// case-insensitively deduped, max 3 tags, each max 40 chars.
export function normalizeTags(raw, { max = 3, maxLength = 40 } = {}) {
  if (!Array.isArray(raw)) return [...FALLBACK_TAGS];
  const seen = new Set();
  const out = [];
  for (const item of raw) {
    if (typeof item !== 'string') continue;
    const tag = item.trim();
    if (!tag || tag.length > maxLength) continue;
    const key = tag.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(tag);
    if (out.length === max) break;
  }
  return out.length ? out : [...FALLBACK_TAGS];
}

// One prompt for every AI provider, so local and Lambda runs tag alike.
export const TAG_PROMPT = 'Output strictly a raw JSON array of exactly 3 popular UI/UX web design style tags in Title Case identifying the aesthetics in this image, as plain strings, e.g. ["Bento Grid", "Dark Mode", "Bold Typography"]. No objects, no markdown, no introduction.';

// Model text -> normalized tags. Tolerates code fences or prose around the
// array; anything unparseable yields FALLBACK_TAGS.
export function parseTagText(text) {
  if (typeof text !== 'string') return [...FALLBACK_TAGS];
  const match = text.match(/\[.*\]/s);
  const json = match ? match[0] : text.replace(/```json/g, '').replace(/```/g, '').trim();
  try {
    return normalizeTags(JSON.parse(json));
  } catch {
    return [...FALLBACK_TAGS];
  }
}
