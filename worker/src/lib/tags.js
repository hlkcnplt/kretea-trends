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
