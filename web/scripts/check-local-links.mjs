import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { relative, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const dist = resolve(root, 'dist');
const base = '/kelowa/';
const pages = [];

function collectHtml(dir) {
  for (const entry of readdirSync(dir)) {
    const path = resolve(dir, entry);
    if (statSync(path).isDirectory()) collectHtml(path);
    else if (entry.endsWith('.html')) pages.push(path);
  }
}

collectHtml(dist);

const missing = [];

for (const page of pages.sort()) {
  const html = readFileSync(page, 'utf8');
  const ids = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]));
  for (const [, raw] of html.matchAll(/\b(?:href|src)="([^"]+)"/g)) {
    const value = raw.replaceAll('&amp;', '&');
    if (value.startsWith('#')) {
      if (!ids.has(value.slice(1))) missing.push(`${relative(dist, page)}: ${value}`);
      continue;
    }
    if (!value.startsWith(base)) continue;
    const pathname = decodeURIComponent(value.split(/[?#]/, 1)[0].slice(base.length));
    let file = resolve(dist, pathname || 'index.html');
    if (existsSync(file) && statSync(file).isDirectory()) {
      file = resolve(file, 'index.html');
    }
    if (!file.startsWith(`${dist}/`) || !existsSync(file)) {
      missing.push(`${relative(dist, page)}: ${value}`);
    }
  }
}

if (missing.length) {
  console.error(`Broken local links:\n${missing.join('\n')}`);
  process.exitCode = 1;
}
