import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site, sha256, readJson} from '../lib.mjs';
const require = createRequire(import.meta.url);

const CONTENT = path.join(site, 'components/content');
const MANIFEST = path.join(site, 'components/manifest.json');

// Bundled components come from this repository; their source path is fixed.
const BUNDLED = {
  'melodee-api': 'api',
  'melodee-cli': 'cli',
  'melodee-admin-ui': 'admin-ui',
  'melodee-auth-ui': 'auth-ui',
};
const BUNDLED_REPOSITORY = 'melodee-project/melodee';

function walk(directory) {
  if (!fs.existsSync(directory)) return [];
  const files = [];
  for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
    const absolute = path.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...walk(absolute));
    else if (entry.isFile()) files.push(absolute);
  }
  return files.sort();
}

export function validateComponents({siteDir = site} = {}) {
  const problems = [];
  const repositoryRoot = path.dirname(siteDir);
  if (!fs.existsSync(MANIFEST)) return {problems: ['components/manifest.json is missing'], docs: 0, components: 0};
  const manifest = readJson(MANIFEST);
  if (manifest.schema !== 1) problems.push('component manifest schema must be 1');
  if (manifest.generatedBy !== 'website/scripts/import-components.mjs') problems.push('component manifest was not produced by the reviewed importer');
  if (!Array.isArray(manifest.components) || manifest.components.length !== 6) problems.push('component manifest must contain exactly six reviewed components');
  const listed = new Set();
  let docs = 0;
  for (const component of manifest.components ?? []) {
    docs += component.docs?.length ?? 0;
    if (!/^melodee-project\/[a-z0-9-]+$/.test(component.repository ?? '')) problems.push(`${component.id}: invalid repository`);
    if (Object.hasOwn(BUNDLED, component.id)) {
      if (component.repository !== BUNDLED_REPOSITORY) problems.push(`${component.id}: bundled component must come from ${BUNDLED_REPOSITORY}`);
      if (component.sourceCommit !== null) problems.push(`${component.id}: bundled component must not claim a source commit`);
      if (!['api', 'cli', 'admin-ui', 'auth-ui'].includes(component.sourcePath)) problems.push(`${component.id}: bundled component sourcePath must be api, cli, admin-ui or auth-ui`);
      else if (component.sourcePath !== BUNDLED[component.id]) problems.push(`${component.id}: sourcePath must be ${BUNDLED[component.id]}`);
    } else if (!/^[a-f0-9]{40}$/.test(component.sourceCommit ?? '')) {
      problems.push(`${component.id}: external component source commit is not an exact 40-character revision`);
    }
    for (const field of ['version', 'license', 'status', 'compatibility']) {
      if (typeof component[field] !== 'string' || !component[field].trim()) problems.push(`${component.id}: missing ${field}`);
    }
    if (!component.docs?.length) problems.push(`${component.id}: no imported documents`);
    for (const doc of component.docs ?? []) {
      if (!doc.target?.startsWith(`components/content/${component.id}/`) || !doc.target.endsWith('.md')) problems.push(`${component.id}: unsafe target ${doc.target}`);
      const absolute = path.join(site, doc.target);
      if (!fs.existsSync(absolute)) {
        problems.push(`${component.id}: missing generated document ${doc.target}`);
        continue;
      }
      listed.add(path.resolve(absolute));
      const outputDigest = sha256(fs.readFileSync(absolute));
      if (outputDigest !== doc.outputSha256) problems.push(`${component.id}: generated document hash mismatch for ${doc.target}`);
      if (doc.source !== null) {
        if (!/^[a-f0-9]{64}$/.test(doc.sourceSha256 ?? '')) problems.push(`${component.id}: source hash missing for ${doc.source}`);
        if (/^(?:design|evidence|fixtures)\//.test(doc.source ?? '') || /(?:^|\/)(?:design|evidence)\//.test(doc.source ?? '')) problems.push(`${component.id}: internal engineering material cannot be imported (${doc.source})`);
        // Re-hash the current source, not just the manifest record. A manifest
        // regenerated from stale content must fail here so the published copy
        // cannot drift from the authoritative component document.
        if (Object.hasOwn(BUNDLED, component.id)) {
          const sourceRelative = path.posix.normalize(doc.source);
          if (sourceRelative.startsWith('..') || path.posix.isAbsolute(sourceRelative)) {
            problems.push(`${component.id}: unsafe source path ${doc.source}`);
          } else {
            const sourceAbsolute = path.join(repositoryRoot, BUNDLED[component.id], sourceRelative);
            if (!fs.existsSync(sourceAbsolute)) problems.push(`${component.id}: missing source document ${BUNDLED[component.id]}/${doc.source}`);
            else if (sha256(fs.readFileSync(sourceAbsolute)) !== doc.sourceSha256) problems.push(`${component.id}: source hash mismatch for ${doc.source}; rerun npm run import:components`);
          }
        }
      }
      for (const asset of doc.assets ?? []) {
        if (!asset.target?.startsWith('assets/')) problems.push(`${component.id}: unsafe asset target ${asset.target}`);
        const assetPath = path.join(site, 'components/content', component.id, asset.target ?? '');
        if (!fs.existsSync(assetPath)) problems.push(`${component.id}: missing imported asset ${asset.target}`);
        else if (sha256(fs.readFileSync(assetPath)) !== asset.sha256) problems.push(`${component.id}: imported asset hash mismatch for ${asset.target}`);
        listed.add(path.resolve(assetPath));
      }
    }
  }
  for (const file of walk(CONTENT)) {
    if (file.endsWith('.md') && !listed.has(path.resolve(file))) problems.push(`unmanifested generated document: ${path.relative(site, file)}`);
    if (!file.endsWith('.md') && !listed.has(path.resolve(file))) problems.push(`unmanifested generated asset: ${path.relative(site, file)}`);
  }
  const sidebarPath = path.join(site, 'components/sidebar.js');
  if (!fs.existsSync(sidebarPath)) problems.push('components/sidebar.js is missing');
  else {
    try {
      const sidebar = require(sidebarPath);
      const ids = Object.values(sidebar).flat().flatMap(category => category.items ?? []);
      if (ids.length !== docs) problems.push(`component sidebar has ${ids.length} items but the manifest has ${docs} documents`);
      for (const component of manifest.components ?? []) {
        const indexId = `${component.id}/index`;
        if (!ids.includes(indexId)) problems.push(`component sidebar is missing ${indexId}`);
      }
    } catch (error) {
      problems.push(`component sidebar cannot be loaded: ${error.message}`);
    }
  }
  return {problems, docs, components: manifest.components?.length ?? 0};
}
