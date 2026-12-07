import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {validateComponents} from './checks/components.mjs';

const website = path.join(import.meta.dirname, '..');
const repository = path.dirname(website);
const manifest = JSON.parse(fs.readFileSync(path.join(website, 'components/manifest.json'), 'utf8'));
const contract = JSON.parse(fs.readFileSync(path.join(repository, 'api/openapi/v1/openapi.json'), 'utf8'));
const lock = JSON.parse(fs.readFileSync(path.join(repository, 'versions.lock.json'), 'utf8'));

test('reviewed component provenance validates offline', () => {
  const report = validateComponents();
  assert.deepEqual(report.problems, []);
  assert.equal(report.components, 6);
  assert.equal(report.docs, 42);
});

test('component sources and versions are exact and explicit', () => {
  const bundled = {
    'melodee-api': ['api', lock.components.api.source_version],
    'melodee-cli': ['cli', lock.components.cli.source_version],
    'melodee-admin-ui': ['admin-ui', lock.components['admin-ui'].source_version],
    'melodee-auth-ui': ['auth-ui', lock.components['auth-ui'].source_version],
  };
  const external = {
    'melodee-android-app': ['cb66e26b08441a8e80688f72b3720bb5e30ea6fc', '0.1.0-starter'],
    meloamp: ['0c3aed5f39ba73b48b9bb9ff00e3ede02c6f56eb', '1.5.0'],
  };
  assert.deepEqual(manifest.components.map(component => component.id), Object.keys({...bundled, ...external}));
  for (const component of manifest.components) {
    if (bundled[component.id]) {
      assert.equal(component.repository, 'melodee-project/melodee');
      assert.equal(component.sourcePath, bundled[component.id][0]);
      assert.equal(component.sourceCommit, null);
      assert.equal(component.version, bundled[component.id][1]);
    } else {
      assert.deepEqual([component.sourceCommit, component.version], external[component.id]);
      assert.equal(component.sourcePath, undefined);
    }
    assert.equal(component.license, 'MIT');
    assert.ok(component.status.length > 20);
    assert.ok(component.compatibility.length > 20);
  }
});

test('internal design and evidence material is not imported', () => {
  for (const component of manifest.components) {
    for (const doc of component.docs) {
      if (doc.source === null) continue;
      assert.doesNotMatch(doc.source, /^(?:design|evidence|fixtures)\//, `${component.id}: ${doc.source}`);
      assert.doesNotMatch(doc.source, /(?:^|\/)(?:design|evidence)\//, `${component.id}: ${doc.source}`);
    }
  }
});

test('generated guides carry front matter, provenance and working link targets', () => {
  const slugs = new Set();
  for (const component of manifest.components) for (const doc of component.docs) slugs.add(doc.slug === 'index' ? `/components/${component.id}/` : `/components/${component.id}/${doc.slug}/`);
  for (const component of manifest.components) {
    for (const doc of component.docs) {
      const file = path.join(website, doc.target);
      const markdown = fs.readFileSync(file, 'utf8');
      assert.match(markdown, /^---\n/, `${doc.target} lacks front matter`);
      const expectedSlug = doc.slug === 'index' ? `/${component.id}/` : `/${component.id}/${doc.slug}/`;
      assert.match(markdown, new RegExp(`slug: "${expectedSlug}"`), `${doc.target} has the wrong slug`);
      assert.match(markdown, /data-component=/, `${doc.target} lacks a provenance banner`);
      if (component.sourceCommit === null) {
        assert.doesNotMatch(markdown, /data-source-commit=/, `${doc.target} still claims a source commit`);
        assert.match(markdown, /data-source-path=/, `${doc.target} lacks its bundled source path`);
        assert.match(markdown, /SHA-256 in the component manifest/, `${doc.target} lacks offline hash provenance`);
        assert.doesNotMatch(markdown, /melodee-project\/melodee-(?:api|cli|admin-ui|auth-ui)\b/, `${doc.target} references a superseded repository`);
      } else {
        assert.match(markdown, /data-source-commit=/, `${doc.target} lacks its external source commit`);
      }
      assert.doesNotMatch(markdown, /\]\((?:\.\.\/|(?:contracts|design|docs)\/)/, `${doc.target} still has an unresolved relative link`);
      for (const match of markdown.matchAll(/\]\((\/components\/[^)#]+)/g)) {
        assert.ok(slugs.has(`${match[1].replace(/\/$/, '')}/`), `${doc.target} links to an unknown imported guide: ${match[1]}`);
      }
    }
  }
});

test('component sidebar is generated from the manifest', async () => {
  const sidebar = (await import(path.join(website, 'components/sidebar.js'))).default;
  const categories = Object.values(sidebar).flat();
  assert.equal(categories.flatMap(category => category.items).length, 42);
  assert.ok(categories.some(category => category.label.startsWith(`API · ${contract.info.version}`)));
});
