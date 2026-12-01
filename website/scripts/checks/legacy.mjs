import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {site, readJson, validateRedirects} from '../lib.mjs';
import {checkLinks} from '../check-links.mjs';

export function legacyGate({siteDir = site} = {}) {
  const data = readJson(path.join(siteDir, 'legacy/redirects.json'));
  const ready = validateRedirects(data);
  const archive = path.join(siteDir, 'static/legacy/archive');
  const archiveExists = fs.existsSync(archive);
  const archiveEntries = archiveExists ? fs.readdirSync(archive) : [];
  const archiveIndex = fs.existsSync(path.join(archive, 'index.html'));
  const problems = [];
  if (!ready) {
    if (archiveExists || archiveIndex) problems.push('legacy archive content exists while the URL map is not reviewed');
    if (data.status !== 'pending' || data.inventoryReviewed !== false || data.entries.length !== 0) problems.push('pending legacy manifest must have no inventory/entries');
  } else if (!archiveIndex) {
    problems.push('reviewed legacy manifest has no static/legacy/archive/index.html');
  }
  return {ready, data, archiveEntries, problems};
}

export function canonicalProbe({siteDir = site, node = process.execPath} = {}) {
  const result = spawnSync(node, [path.join(siteDir, 'scripts/prepare.mjs')], {
    cwd: siteDir,
    encoding: 'utf8',
    env: {...process.env, MELODEE_WEBSITE_MODE: 'canonical', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'},
  });
  const output = `${result.stdout ?? ''}${result.stderr ?? ''}`;
  return {status: result.status, output};
}

/**
 * Build the canonical mode in a disposable copy with a synthetic, explicitly
 * labelled reviewed archive. This tests the custom-domain code path without
 * changing the real legacy manifest, adding an archive or implying cutover
 * readiness.
 */
export function canonicalFixtureBuild({siteDir = site, repoDir = path.dirname(site)} = {}) {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'melodee-canonical-'));
  const copy = path.join(temporary, 'website');
  try {
    const skip = new Set(['node_modules', 'build', '.docusaurus', '.prechecks']);
    fs.cpSync(siteDir, copy, {recursive: true, filter: source => !skip.has(path.basename(source))});
    fs.cpSync(path.join(repoDir, 'docs'), path.join(temporary, 'docs'), {recursive: true});
    fs.cpSync(path.join(repoDir, 'graphics/social'), path.join(temporary, 'graphics/social'), {recursive: true});
    for (const name of ['VERSION', 'versions.lock.json']) {
      fs.copyFileSync(path.join(repoDir, name), path.join(temporary, name));
    }
    fs.symlinkSync(path.join(siteDir, 'node_modules'), path.join(copy, 'node_modules'), 'dir');
    fs.writeFileSync(path.join(copy, 'legacy/redirects.json'), JSON.stringify({
      schema: 1,
      status: 'reviewed',
      legacySourceCommit: 'a'.repeat(40),
      inventoryReviewed: true,
      entries: [{from: '/old-guide/', to: '/legacy/archive/old-guide/'}],
    }, null, 2) + '\n');
    fs.mkdirSync(path.join(copy, 'static/legacy/archive/old-guide'), {recursive: true});
    fs.writeFileSync(path.join(copy, 'static/legacy/archive/index.html'), '<!doctype html><html lang="en"><body><h1>Synthetic legacy archive</h1></body></html>\n');
    fs.writeFileSync(path.join(copy, 'static/legacy/archive/old-guide/index.html'), '<!doctype html><html lang="en"><body><h1>Synthetic old guide</h1></body></html>\n');
    const result = spawnSync('npm', ['run', 'build'], {
      cwd: copy,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
      env: {...process.env, MELODEE_WEBSITE_MODE: 'canonical', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'},
    });
    if (result.status !== 0) {
      throw new Error(`canonical fixture build failed (${result.status})\n${`${result.stdout}\n${result.stderr}`.split('\n').slice(-40).join('\n')}`);
    }
    for (const required of ['build/index.html', 'build/old-guide/index.html', 'build/legacy/archive/index.html']) {
      if (!fs.existsSync(path.join(copy, required))) throw new Error(`canonical fixture output missing ${required}`);
    }
    const home = fs.readFileSync(path.join(copy, 'build/index.html'), 'utf8');
    if (!home.includes('img/melodee-badge.webp')) throw new Error('canonical fixture home does not use the root base path');
    const links = checkLinks({buildDir: path.join(copy, 'build'), baseUrl: '/'});
    if (links.broken.length) throw new Error(`canonical fixture links failed: ${links.broken.map(x => x.link).join(', ')}`);
    return {entries: 1, routes: ['/', '/old-guide/'], archive: '/legacy/archive/', links: links.checked};
  } finally {
    fs.rmSync(temporary, {recursive: true, force: true});
  }
}
