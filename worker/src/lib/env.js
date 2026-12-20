// Parse a boolean-ish environment value. "false", "0", "no", "off", "" -> false.
export function parseBool(value, defaultValue = false) {
  if (value === undefined || value === null) return defaultValue;
  const v = String(value).trim().toLowerCase();
  if (v === '') return defaultValue;
  if (['true', '1', 'yes', 'on'].includes(v)) return true;
  if (['false', '0', 'no', 'off'].includes(v)) return false;
  return defaultValue;
}

// Parse a comma-separated environment value into trimmed, lower-cased, non-empty items.
export function parseList(value) {
  return String(value ?? '').split(',').map((v) => v.trim().toLowerCase()).filter(Boolean);
}
