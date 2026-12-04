import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const dist = resolve(root, 'dist');
const html = readFileSync(resolve(dist, 'index.html'), 'utf8');
const base = '/kelowa/';
const ids = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]));
const missing = [];

for (const [, raw] of html.matchAll(/\b(?:href|src)="([^"]+)"/g)) {
  const value = raw.replaceAll('&amp;', '&');
  if (value.startsWith('#')) {
    if (!ids.has(value.slice(1))) missing.push(value);
    continue;
  }
  if (!value.startsWith(base)) continue;
  const pathname = decodeURIComponent(value.split(/[?#]/, 1)[0].slice(base.length));
  const file = resolve(dist, pathname || 'index.html');
  if (!file.startsWith(`${dist}/`) || !existsSync(file)) missing.push(value);
}

if (missing.length) {
  console.error(`Broken local links:\n${missing.join('\n')}`);
  process.exitCode = 1;
}
