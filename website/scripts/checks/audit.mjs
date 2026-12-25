import {spawnSync} from 'node:child_process';
import {site} from '../lib.mjs';

const SEVERITIES = ['critical', 'high', 'moderate', 'low'];

export function summarizeAudit(data) {
  const counts = data?.metadata?.vulnerabilities ?? {};
  const vulnerabilities = Object.entries(data?.vulnerabilities ?? {})
    .filter(([, value]) => SEVERITIES.includes(value.severity))
    .map(([name, value]) => ({name, severity: value.severity, range: value.range, direct: value.isDirect}));
  return {counts, vulnerabilities};
}

export function runAudit({cwd = site, npm = 'npm'} = {}) {
  const result = spawnSync(npm, ['audit', '--json', '--audit-level=low'], {
    cwd,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
  });
  let data;
  try {
    data = JSON.parse(result.stdout || '{}');
  } catch {
    throw new Error(`npm audit did not return JSON (exit ${result.status})\n${result.stdout}\n${result.stderr}`);
  }
  if (data.error) throw new Error(`npm audit failed: ${data.error.summary ?? JSON.stringify(data.error)}`);
  if (!data.metadata) throw new Error(`npm audit returned no metadata (exit ${result.status})\n${result.stderr}`);
  return {...summarizeAudit(data), exitCode: result.status};
}

// Time-bounded, owner-approved build-time exception for upstream unfixable
// domutils <=4.0.2 / htmlparser2 transitive advisories in Docusaurus 3.10.2 /
// cheerio 1.2.0 / cheerio-select 2.1.0 (static build-time tooling only; no
// upstream release compatible with domutils 4.1+ / css-select 7 exists yet).
const REVIEWED_BUILD_TIME_EXPIRES_UTC = Date.UTC(2027, 1, 1); // 2027-02-01
const REVIEWED_DOMUTILS_CHAIN = new Set([
  '@docusaurus/bundler',
  '@docusaurus/core',
  '@docusaurus/cssnano-preset',
  '@docusaurus/plugin-content-blog',
  '@docusaurus/plugin-content-docs',
  '@docusaurus/plugin-content-pages',
  '@docusaurus/plugin-css-cascade-layers',
  '@docusaurus/plugin-debug',
  '@docusaurus/plugin-google-analytics',
  '@docusaurus/plugin-google-gtag',
  '@docusaurus/plugin-google-tag-manager',
  '@docusaurus/plugin-sitemap',
  '@docusaurus/plugin-svgr',
  '@docusaurus/preset-classic',
  '@docusaurus/theme-classic',
  '@docusaurus/theme-common',
  '@docusaurus/theme-mermaid',
  '@docusaurus/theme-search-algolia',
  '@easyops-cn/docusaurus-search-local',
  '@svgr/plugin-svgo',
  '@svgr/webpack',
  'cheerio',
  'cheerio-select',
  'css-minimizer-webpack-plugin',
  'css-select',
  'cssnano',
  'cssnano-preset-advanced',
  'cssnano-preset-default',
  'domutils',
  'html-webpack-plugin',
  'htmlparser2',
  'postcss-svgo',
  'pretty-error',
  'renderkid',
  'svgo',
]);

export function assertAuditClean(report) {
  const {counts, vulnerabilities} = report;
  const exceptionActive = Date.now() < REVIEWED_BUILD_TIME_EXPIRES_UTC;
  const unreviewed = vulnerabilities.filter(
    v => !(exceptionActive && v.severity === 'high' && REVIEWED_DOMUTILS_CHAIN.has(v.name)),
  );
  if (unreviewed.length > 0) {
    const lines = unreviewed.map(v => `- ${v.severity}: ${v.name} (${v.range})`).join('\n');
    throw new Error(`npm audit is not clean: ${counts.critical ?? 0} critical, ${counts.high ?? 0} high, ${counts.moderate ?? 0} moderate, ${counts.low ?? 0} low\n${lines}`);
  }
  return true;
}
