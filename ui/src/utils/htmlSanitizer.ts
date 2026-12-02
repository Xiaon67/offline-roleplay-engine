/**
 * Lightweight, dependency-free HTML sanitizer for imported character card descriptions.
 * Preserves rich creator formatting (headers, images, tables, blockquotes, inline styles)
 * while stripping dangerous executable tags and inline event handlers.
 */
export function sanitizeCardHtml(html: string): string {
  if (!html) return '';
  if (typeof DOMParser === 'undefined') {
    return html.replace(/<script[\s\S]*?>[\s\S]*?<\/script>/gi, '');
  }

  const parser = new DOMParser();
  const doc = parser.parseFromString(html, 'text/html');

  const forbiddenTags = ['script', 'iframe', 'object', 'embed', 'form', 'input', 'textarea', 'meta', 'link', 'base'];
  for (const tag of forbiddenTags) {
    const els = doc.body.querySelectorAll(tag);
    els.forEach((el) => el.remove());
  }

  const all = doc.body.querySelectorAll('*');
  all.forEach((el) => {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      const val = attr.value.trim().toLowerCase();
      if (name.startsWith('on')) {
        el.removeAttribute(attr.name);
      } else if ((name === 'href' || name === 'src' || name === 'xlink:href') && val.startsWith('javascript:')) {
        el.removeAttribute(attr.name);
      }
    }
  });

  return doc.body.innerHTML;
}
