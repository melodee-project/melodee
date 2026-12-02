import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {site, readJson, validateRedirects} from '../lib.mjs';
import {validateLegacyInventory} from './legacy-inventory.mjs';

export function legacyGate({siteDir = site} = {}) {
  const data = readJson(path.join(siteDir, 'legacy/redirects.json'));
  const ready = validateRedirects(data);
  const archive = path.join(siteDir, 'static/legacy/archive');
  const archiveExists = fs.existsSync(archive);
  const archiveIndex = fs.existsSync(path.join(archive, 'index.html'));
  const problems = [];
  if (!ready) {
    if (archiveExists || archiveIndex) problems.push('legacy archive content exists while the URL map is not reviewed');
    if (data.status !== 'pending' || data.inventoryReviewed !== false || data.entries.length !== 0) problems.push('pending legacy manifest must have no inventory/entries');
  } else {
    if (!archiveIndex) problems.push('reviewed legacy manifest has no static/legacy/archive/index.html');
    const inventory = validateLegacyInventory({siteDir});
    problems.push(...inventory.problems);
  }
  return {ready, data, archiveEntries: archiveExists ? fs.readdirSync(archive) : [], problems};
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
 * Prove that canonical mode still refuses to build when the reviewed archive is
 * absent. The disposable copy gets a pending redirect map and no archive; this
 * exercises the safeguard without touching the committed reviewed state.
 */
export function canonicalMissingArchiveProbe({siteDir = site, node = process.execPath} = {}) {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'melodee-canonical-missing-'));
  const copy = path.join(temporary, 'website');
  try {
    const skip = new Set(['node_modules', '.docusaurus', '.prechecks', 'build']);
    fs.cpSync(siteDir, copy, {recursive: true, filter: source => !skip.has(path.basename(source))});
    fs.cpSync(path.join(path.dirname(siteDir), 'docs'), path.join(temporary, 'docs'), {recursive: true});
    fs.cpSync(path.join(path.dirname(siteDir), 'graphics/social'), path.join(temporary, 'graphics/social'), {recursive: true});
    for (const name of ['VERSION', 'versions.lock.json']) fs.copyFileSync(path.join(path.dirname(siteDir), name), path.join(temporary, name));
    fs.symlinkSync(path.join(siteDir, 'node_modules'), path.join(copy, 'node_modules'), 'dir');
    fs.rmSync(path.join(copy, 'static/legacy/archive'), {recursive: true, force: true});
    fs.writeFileSync(path.join(copy, 'legacy/redirects.json'), JSON.stringify({schema: 1, status: 'pending', legacySourceCommit: null, inventoryReviewed: false, entries: []}, null, 2) + '\n');
    const result = spawnSync(node, [path.join(copy, 'scripts/prepare.mjs')], {
      cwd: copy,
      encoding: 'utf8',
      env: {...process.env, MELODEE_WEBSITE_MODE: 'canonical', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'},
    });
    const output = `${result.stdout ?? ''}${result.stderr ?? ''}`;
    if (result.status === 0) throw new Error('canonical preparation succeeded without a reviewed archive');
    if (!output.includes('Canonical site blocked')) throw new Error(`canonical missing-archive probe failed for an unexpected reason:\n${output}`);
    return {status: result.status, refused: true};
  } finally {
    fs.rmSync(temporary, {recursive: true, force: true});
  }
}
