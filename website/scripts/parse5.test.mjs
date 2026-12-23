// Regression coverage for the reviewed `parse5` override.
//
// The Docusaurus blog plugin still pins `cheerio@1.0.0-rc.12`, the local search
// plugin resolves `cheerio@1.2.0`, and both declare `parse5@^7`. The reviewed
// override forces parse5 8.1.1, which fixes GHSA-wp8c-jm64-5g84. Exercise the
// exact HTML parsing chains the site uses, including malformed lone-surrogate
// input, and assert every consumer resolves the fixed parser.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';

const require = createRequire(import.meta.url);

function consumerRequire(packageName) {
  return createRequire(require.resolve(packageName));
}

function packageVersion(cr, packageName) {
  let directory = path.dirname(cr.resolve(packageName));
  while (directory !== path.dirname(directory)) {
    const candidate = path.join(directory, 'package.json');
    if (fs.existsSync(candidate)) {
      const metadata = JSON.parse(fs.readFileSync(candidate, 'utf8'));
      if (metadata.name === packageName) return metadata.version;
    }
    directory = path.dirname(directory);
  }
  throw new Error(`cannot locate package.json for ${packageName}`);
}

function cheerioFromPackage(packageName) {
  const packageRequire = consumerRequire(packageName);
  return createRequire(packageRequire.resolve('cheerio'))('cheerio');
}

test('overridden parse5 is what every website consumer resolves', () => {
  assert.equal(require('parse5').parseFragment.length > 0, true);
  assert.equal(packageVersion(require, 'parse5'), '8.1.1');
  assert.equal(
    packageVersion(consumerRequire('hast-util-raw'), 'parse5'),
    '8.1.1',
  );
  for (const consumer of [
    '@docusaurus/plugin-content-blog',
    '@easyops-cn/docusaurus-search-local',
  ]) {
    const packageRequire = consumerRequire(consumer);
    const cheerioRequire = createRequire(packageRequire.resolve('cheerio'));
    assert.equal(
      packageVersion(cheerioRequire, 'parse5'),
      '8.1.1',
      `${consumer} -> cheerio must resolve the reviewed parse5 override`,
    );
  }
});

test('overridden parse5 parses Docusaurus blog and search-plugin HTML', () => {
  const malformed = '<main><h1>Override check</h1>' +
    '<p>\ud800\udfff\udc00</p><a href="/docs/override/">Docs</a></main>';

  for (const consumer of [
    '@docusaurus/plugin-content-blog',
    '@easyops-cn/docusaurus-search-local',
  ]) {
    const cheerio = cheerioFromPackage(consumer);
    const $ = cheerio.load(malformed);
    assert.equal($('h1').text(), 'Override check', consumer);
    assert.equal($('a').attr('href'), '/docs/override/', consumer);
    assert.match($.html(), /Override check/, consumer);
  }
});
