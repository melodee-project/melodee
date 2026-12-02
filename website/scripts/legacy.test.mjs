import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {validateRedirects, routeFile} from './lib.mjs';
import {legacyGate} from './checks/legacy.mjs';
import {validateLegacyInventory} from './checks/legacy-inventory.mjs';

const archive = path.join(import.meta.dirname, '..', 'static/legacy/archive');
const legacyDir = path.join(import.meta.dirname, '..', 'legacy');

test('reviewed legacy inventory, provenance and redirect map are coherent', () => {
  const inventory = validateLegacyInventory();
  assert.deepEqual(inventory.problems, []);
  assert.ok(inventory.files > 120);
  assert.ok(inventory.redirects > 50);
  assert.ok(inventory.exceptions >= 5);
  assert.match(inventory.sourceCommit, /^[a-f0-9]{40}$/);
  const gate = legacyGate();
  assert.equal(gate.ready, true);
  assert.deepEqual(gate.problems, []);
  assert.equal(validateRedirects(gate.data), true);
});

test('every recorded sitemap URL has an explicit reviewed decision', () => {
  const source = JSON.parse(fs.readFileSync(path.join(legacyDir, 'source.json'), 'utf8'));
  const inventory = JSON.parse(fs.readFileSync(path.join(legacyDir, 'url-inventory.json'), 'utf8'));
  const covered = new Set([...inventory.entries.map(entry => entry.from), ...inventory.exceptions.map(entry => entry.from)]);
  for (const url of source.sitemap.urls) assert.ok(covered.has(url.replace(source.publicOrigin, '')), `unmapped legacy URL ${url}`);
  assert.equal(source.sitemap.fetchedCount, source.sitemap.urls.length);
});

test('historical implementation documentation maps to the archive, never to new Rust docs', () => {
  const redirects = JSON.parse(fs.readFileSync(path.join(legacyDir, 'redirects.json'), 'utf8'));
  assert.equal(redirects.entries.some(entry => entry.from === '/'), false, 'the new home must not redirect to the archive');
  for (const entry of redirects.entries) {
    assert.ok(entry.to.startsWith('/legacy/archive/'), `${entry.from} maps to unrelated new documentation: ${entry.to}`);
    assert.ok(fs.existsSync(path.join(archive, entry.to.replace(/^\/legacy\/archive\//, ''), 'index.html')), `${entry.from} target missing`);
  }
  for (const version of ['1.7.0', '1.8.0', '2.0.0', '2.1.0', '2.2.0']) {
    const entry = redirects.entries.find(item => item.from === `/docs/Archive/${version}/`);
    assert.ok(entry, `historical version URL ${version} is not mapped`);
    assert.equal(entry.to, '/legacy/archive/docs/historical-versions/');
  }
});

test('archived pages keep the legacy identity and cannot be mistaken for new installation docs', () => {
  const htmlFiles = [];
  const walk = directory => {
    for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
      const absolute = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(absolute);
      else if (entry.name.endsWith('.html')) htmlFiles.push(absolute);
    }
  };
  walk(archive);
  assert.ok(htmlFiles.length > 50);
  for (const file of htmlFiles) {
    const html = fs.readFileSync(file, 'utf8');
    assert.match(html, /data-melodee-legacy-archive="1"/, `missing banner: ${file}`);
    assert.match(html, /original C#\/\.NET Melodee/i, `missing .NET identity: ${file}`);
    assert.match(html, /name="robots" content="noindex, follow"/i, `missing noindex: ${file}`);
    assert.doesNotMatch(html, /\b(?:href|src)="\/[^"]*"/, `root-absolute internal link: ${file}`);
    assert.doesNotMatch(html, /github\.com\/melodee-project\/melodee(?:["'/\s]|$)/, `obsolete repository reference: ${file}`);
    assert.doesNotMatch(html, /cdn\.jsdelivr|cdnjs\.cloudflare|stackpath\.bootstrapcdn/i, `external CDN script remains: ${file}`);
    assert.doesNotMatch(html, /fonts\.googleapis\.com|fonts\.gstatic\.com/i, `external font request remains: ${file}`);
    assert.doesNotMatch(html, /api\.github\.com/i, `external GitHub API request remains: ${file}`);
    assert.doesNotMatch(html, /melodee-net-net|melodee-net-player/i, `repository rewrite corrupted a reference: ${file}`);
  }
  for (const page of ['installing/index.html', 'quickstart/index.html', 'upgrade/index.html', 'homelab/index.html']) {
    assert.match(fs.readFileSync(path.join(archive, page), 'utf8'), /Archived \.NET installation instructions/);
  }
  assert.ok(fs.existsSync(path.join(archive, 'docs/historical-versions/index.html')));
  assert.ok(fs.existsSync(path.join(archive, 'assets/vendor/mermaid-10.9.8.min.js')));
  const mainCss = fs.readFileSync(path.join(archive, 'assets/css/main.css'), 'utf8');
  assert.match(mainCss, /@font-face\{font-family:'Open Sans'/);
  assert.doesNotMatch(mainCss, /fonts\.googleapis\.com/);
});

test('the reviewed redirect map still rejects collisions and chains', () => {
  const pending = {schema: 1, status: 'pending', inventoryReviewed: false, entries: []};
  assert.throws(() => validateRedirects({...pending, entries: [{from: '/old/', to: '/next/'}, {from: '/next/', to: '/final/'}]}));
  assert.throws(() => validateRedirects({...pending, entries: [{from: '/', to: '/legacy/'}]}));
  assert.throws(() => validateRedirects({...pending, entries: [{from: '/legacy/', to: '/legacy/archive/'}]}));
  assert.equal(routeFile('/about/'), 'about/index.html');
});
