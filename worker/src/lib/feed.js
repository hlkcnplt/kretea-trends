import { XMLParser } from 'fast-xml-parser';

const parser = new XMLParser({
  ignoreAttributes: false,
  attributeNamePrefix: '@_',
  htmlEntities: true,
  isArray: (name) => ['item', 'entry', 'link', 'media:content', 'media:thumbnail', 'enclosure'].includes(name),
});

const asArray = (v) => (v === undefined || v === null ? [] : Array.isArray(v) ? v : [v]);
const text = (v) => (typeof v === 'object' && v !== null ? text(v['#text'] ?? '') : String(v ?? '')).trim();
const isImage = (node) => {
  const type = String(node?.['@_type'] || node?.['@_medium'] || '');
  return !type || type === 'image' || type.startsWith('image/');
};

// First <img src> in an HTML string, or in markup the XML parser turned into nodes
// (feeds that embed raw, unescaped HTML in <description>).
export function findImageSrc(value) {
  if (typeof value === 'string') {
    return value.match(/<img\b[^>]*?\bsrc\s*=\s*["']([^"']+)["']/i)?.[1] ?? null;
  }
  if (value && typeof value === 'object') {
    for (const [key, child] of Object.entries(value)) {
      if (key === 'img') {
        const src = asArray(child).map((n) => n?.['@_src']).find(Boolean);
        if (src) return src;
      }
      if (key.startsWith('@_')) continue;
      const found = findImageSrc(child);
      if (found) return found;
    }
  }
  return null;
}

function linkOf(node) {
  for (const l of asArray(node.link)) {
    if (typeof l !== 'object') return text(l);
    if (l['@_href'] && (!l['@_rel'] || l['@_rel'] === 'alternate')) return l['@_href'];
    if (l['#text']) return text(l);
  }
  return text(node.guid);
}

// Normalise RSS 2.0 <item>s and Atom <entry>s to {title, link, images[]}.
// images is ordered by preference: media:content/thumbnail, image enclosures,
// then the first <img> in the item's HTML.
export function parseFeed(xml) {
  const doc = parser.parse(xml);
  const nodes = doc.rss ? asArray(doc.rss.channel?.item) : asArray(doc.feed?.entry);
  return nodes.map((node) => {
    const images = [
      ...asArray(node['media:content']).filter(isImage).map((m) => m['@_url']),
      ...asArray(node['media:thumbnail']).map((m) => m['@_url']),
      ...asArray(node.enclosure).filter(isImage).map((e) => e['@_url']),
      ...['content:encoded', 'description', 'content', 'summary'].map((k) => findImageSrc(node[k])),
    ].filter(Boolean);
    return { title: text(node.title), link: linkOf(node), images };
  });
}

// Behance sends characters outside Latin-1 as "?" (e.g. "?????? Branding").
// Drop those runs and fall back when nothing readable is left.
export function cleanTitle(raw, fallback) {
  const title = String(raw ?? '')
    .replace(/\?{2,}/g, ' ')
    .replace(/(^|\s)\?(?=\s|$)/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/^[\s\-–—|:·,]+|[\s\-–—|:·,]+$/g, '');
  return (title.match(/[\p{L}\p{N}]/gu) || []).length >= 2 ? title : fallback;
}
