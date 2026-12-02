import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {versionAtLeast, satisfiesEngines} from './checks/dependencies.mjs';
import {evaluateSpdx} from './checks/licenses.mjs';
import {scanText, inScope} from './checks/secrets.mjs';
import {resolveInternal, targetFileForUrl, checkLinks} from './check-links.mjs';

test('version and engine checks are strict', () => {
  assert.equal(versionAtLeast('2.1.2', '2.1.2'), true);
  assert.equal(versionAtLeast('2.1.1', '2.1.2'), false);
  assert.equal(versionAtLeast('7.1.4', '7.1.3'), true);
  assert.equal(satisfiesEngines('24.1.0', '>=22 <27'), true);
  assert.equal(satisfiesEngines('21.9.0', '>=22 <27'), false);
  assert.equal(satisfiesEngines('24.0.0', 'not-a-range'), false);
});

test('SPDX expressions accept allowed branches and refuse copyleft-only terms', () => {
  const allowed = new Set(['MIT', 'Apache-2.0', 'EPL-2.0', 'CC0-1.0']);
  assert.equal(evaluateSpdx('MIT', allowed), true);
  assert.equal(evaluateSpdx('(MIT OR CC0-1.0)', allowed), true);
  assert.equal(evaluateSpdx('EPL-2.0 OR GPL-3.0-or-later', allowed), true);
  assert.equal(evaluateSpdx('GPL-3.0-only', allowed), false);
  assert.equal(evaluateSpdx('MIT AND GPL-3.0-only', allowed), false);
  assert.equal(evaluateSpdx('', allowed), false);
});

test('secret scanner catches high-confidence tokens but not placeholders', () => {
  const token = ['ghp_', 'a'.repeat(30)].join('');
  const password = ['correct', 'horse', 'battery', 'staple'].join('-');
  const findings = scanText(`token: ${token}\npassword = "${password}"\npassword = "example-placeholder-value"`);
  assert.equal(findings.length, 2);
  assert.deepEqual(findings.map(f => f.pattern), ['github-token', 'assigned-secret']);
});

test('link resolution strips the deployment base and maps routes to files', () => {
  assert.deepEqual(resolveInternal('/melodee/docs/a/', '/melodee/docs/x/', '/melodee/'), {urlPath: '/docs/a/', fragment: '', missingBase: false});
  assert.equal(resolveInternal('/docs/a/', '/melodee/docs/x/', '/melodee/').missingBase, true);
  assert.deepEqual(resolveInternal('#section', '/docs/x/', '/melodee/'), {urlPath: '/docs/x/', fragment: 'section', missingBase: false});
  assert.equal(targetFileForUrl('/docs/a/'), 'docs/a/index.html');
  assert.equal(targetFileForUrl('/assets/app.js'), 'assets/app.js');
  assert.equal(targetFileForUrl('/../../etc/passwd'), null);
});

test('output link checker finds missing files, bad anchors and base-path mistakes', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'melodee-links-'));
  try {
    fs.mkdirSync(path.join(dir, 'docs/a'), {recursive: true});
    fs.writeFileSync(path.join(dir, 'index.html'), '<h1 id="top">top</h1><a href="/docs/a/#ok">ok</a><a href="/missing/">bad</a><a href="https://example.com">external</a><a href="#top">top</a>');
    fs.writeFileSync(path.join(dir, 'docs/a/index.html'), '<h1 id="ok">ok</h1><h1 id="top">top</h1>');
    const report = checkLinks({buildDir: dir, baseUrl: '/'});
    assert.equal(report.broken.length, 1);
    assert.match(report.broken[0].link, /missing/);
    fs.writeFileSync(path.join(dir, 'index.html'), '<a href="/docs/a/">missing base</a>');
    const preview = checkLinks({buildDir: dir, baseUrl: '/melodee/'});
    assert.equal(preview.broken.length, 1);
    assert.match(preview.broken[0].reason, /base path/);
  } finally {
    fs.rmSync(dir, {recursive: true, force: true});
  }
});

test('secret scan is scoped to published website inputs and component docs', () => {
  assert.equal(inScope('website/scripts/prechecks.mjs'), true);
  assert.equal(inScope('docs/site/api.md'), true);
  assert.equal(inScope('graphics/README.md'), true);
  assert.equal(inScope('api/docs/deployment.md'), true);
  assert.equal(inScope('api/README.md'), true);
  assert.equal(inScope('admin-ui/tests/fixtures/mock-api.mjs'), false);
  assert.equal(inScope('cli/src/device.rs'), false);
  assert.equal(inScope('auth-ui/design/evidence/A4.json'), false);
});
