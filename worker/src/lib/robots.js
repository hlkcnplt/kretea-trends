// Minimal robots.txt check (RFC 9309): uses the group for our product token,
// else the "*" group; the longest matching Allow/Disallow rule wins, Allow on ties.
export function isPathAllowed(robotsTxt, path, productToken = '*') {
  const groups = [];
  let current = null;
  let lastWasAgent = false;
  for (const line of String(robotsTxt || '').split(/\r?\n/)) {
    const match = line.replace(/#.*/, '').match(/^\s*([a-z-]+)\s*:\s*(.*?)\s*$/i);
    if (!match) continue;
    const [, rawKey, value] = match;
    const key = rawKey.toLowerCase();
    if (key === 'user-agent') {
      if (!lastWasAgent) groups.push((current = { agents: [], rules: [] }));
      current.agents.push(value.toLowerCase());
      lastWasAgent = true;
    } else {
      lastWasAgent = false;
      if (current && (key === 'allow' || key === 'disallow') && value) {
        current.rules.push({ allow: key === 'allow', pattern: value });
      }
    }
  }

  const token = productToken.toLowerCase();
  const agent = groups.some((g) => g.agents.includes(token)) ? token : '*';
  const rules = groups.filter((g) => g.agents.includes(agent)).flatMap((g) => g.rules);

  let best = null;
  for (const rule of rules) {
    if (!toRegExp(rule.pattern).test(path)) continue;
    if (!best || rule.pattern.length > best.pattern.length
      || (rule.pattern.length === best.pattern.length && rule.allow)) best = rule;
  }
  return best ? best.allow : true;
}

function toRegExp(pattern) {
  const anchored = pattern.endsWith('$');
  const body = (anchored ? pattern.slice(0, -1) : pattern)
    .split('*')
    .map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&'))
    .join('.*');
  return new RegExp(`^${body}${anchored ? '$' : ''}`);
}
