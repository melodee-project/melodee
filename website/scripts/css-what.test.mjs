// Regression coverage for the reviewed `css-what` override.
//
// Every installed consumer parses selectors without a second options argument:
//   @docusaurus/plugin-content-blog -> cheerio -> cheerio-select -> css-select@5
//   @docusaurus/plugin-svgr -> svgo -> css-select@5 (svgo also calls css-what)
//   @docusaurus/core -> html-webpack-plugin -> pretty-error -> renderkid -> css-select@4
// The consumers still declare `css-what@^6`, so the reviewed override forces the
// ESM-only css-what 8 parser under CommonJS `require()`. Drive each chain with
// the selector features it relies on so an incompatible parser major fails here
// instead of in the production build or the development server.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';

const require = createRequire(import.meta.url);

function resolvedFrom(packageName, specifier) {
  // Resolve from the consumer's own entry point so a nested copy would win.
  return createRequire(require.resolve(packageName))(specifier);
}

test('overridden css-what is what every consumer resolves', () => {
  assert.equal(require('css-what/package.json').version, '8.1.0');
  for (const consumer of ['cheerio', 'pretty-error', 'svgo']) {
    assert.equal(
      resolvedFrom(consumer, 'css-what/package.json').version,
      '8.1.0',
      `${consumer} must resolve the reviewed css-what override`,
    );
  }
});

test('overridden css-what serves cheerio and css-select matching', () => {
  const cheerio = require('cheerio');
  const $ = cheerio.load(
    '<main><a href="/docs/x" class="link">x</a>' +
      '<a href="https://example.com" data-kind="ext">y</a>' +
      '<p id="p">z</p></main>',
  );
  const cases = [
    ['a[href^="/"]', 1],
    ['a[href*="example"]', 1],
    ['main > a.link', 1],
    ['#p', 1],
    ['a:not(.link)', 1],
    ['a[data-kind="EXT" i]', 1],
    ['main a:first-child', 1],
  ];
  for (const [selector, expected] of cases) {
    assert.equal($(selector).length, expected, `cheerio selector ${selector}`);
  }
});

test('overridden css-what serves the renderkid error writer', () => {
  const PrettyError = require('pretty-error');
  const rendered = String(new PrettyError().render(new Error('override-check')));
  assert.match(rendered, /override-check/);
});

test('overridden css-what serves svgo stylesheet parsing', () => {
  const {optimize} = require('svgo');
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg">' +
    '<style>.cls-1[data-x="y"]>path{fill:red}path:first-child{stroke:blue}</style>' +
    '<path class="cls-1" data-x="y" d="M0 0h10v10z"/></svg>';
  const result = optimize(svg, {path: 'override-check.svg'});
  assert.match(result.data, /<svg/);
});
