// Pick one image URL from a srcset ("url 1x, url 2x") or a plain URL and
// resolve it against baseUrl. Prefers the 1x candidate, else the first one.
export function pickImageUrl(value, baseUrl) {
  if (!value || typeof value !== 'string') return null;
  const trimmed = value.trim();
  if (!trimmed) return null;

  // Candidates are separated by a comma followed by whitespace (URLs may contain bare commas).
  const candidates = trimmed
    .split(/,\s+/)
    .map((c) => c.trim().split(/\s+/))
    .filter((parts) => parts[0] && !parts[0].startsWith('data:'))
    .map(([url, descriptor]) => ({ url: url.replace(/,$/, ''), descriptor }));
  if (!candidates.length) return null;

  const chosen = candidates.find((c) => c.descriptor === '1x') || candidates[0];
  try {
    return new URL(chosen.url, baseUrl).href;
  } catch {
    return null;
  }
}
