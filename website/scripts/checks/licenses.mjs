import fs from 'node:fs';
import path from 'node:path';
import {site, readJson} from '../lib.mjs';

export function evaluateSpdx(expression, allowed) {
  if (typeof expression !== 'string' || !expression.trim()) return false;
  const cleaned = expression.replace(/[()]/g, ' ').replace(/\s+/g, ' ').trim();
  // OR has lower precedence than AND: any allowed OR branch satisfies the expression.
  return cleaned.split(/\s+OR\s+/i).some(branch =>
    branch.split(/\s+AND\s+/i).every(term => allowed.has(term.trim())));
}

function packageNameFromPath(packagePath) {
  return packagePath.split('node_modules/').pop();
}

export function checkLicenses({siteDir = site, policyPath = path.join(site, 'licensing.json'), noticesPath = path.join(site, 'THIRD-PARTY-NOTICES.md')} = {}) {
  const problems = [];
  const lock = readJson(path.join(siteDir, 'package-lock.json'));
  const policy = readJson(policyPath);
  const allowed = new Set(policy.allowedSpdx ?? []);
  const exceptions = policy.exceptions ?? {};
  const notices = policy.notices ?? {};
  const noticesText = fs.existsSync(noticesPath) ? fs.readFileSync(noticesPath, 'utf8') : '';
  if (!noticesText) problems.push('missing THIRD-PARTY-NOTICES.md');
  const counts = {};
  const weakCopyleft = [];
  const usedExceptions = [];
  const usedNotices = [];
  for (const [packagePath, entry] of Object.entries(lock.packages ?? {})) {
    if (!packagePath.startsWith('node_modules/')) continue;
    const name = packageNameFromPath(packagePath);
    let license = typeof entry.license === 'string' ? entry.license : null;
    let approved = license !== null && evaluateSpdx(license, allowed);
    if (!approved && exceptions[name]) {
      const exception = exceptions[name];
      const evidence = path.join(siteDir, exception.evidence ?? '');
      if (!exception.evidence || !fs.existsSync(evidence)) problems.push(`${name}: license exception evidence is missing (${exception.evidence})`);
      else if (exception.contains && !fs.readFileSync(evidence, 'utf8').includes(exception.contains)) problems.push(`${name}: license exception evidence does not contain "${exception.contains}"`);
      else {
        usedExceptions.push(name);
        license = exception.license;
        approved = true;
      }
    }
    if (!approved) problems.push(`${name}@${entry.version ?? '?'}: unreviewed license ${license ?? '(missing)'}`);
    counts[license ?? '(missing)'] = (counts[license ?? '(missing)'] ?? 0) + 1;
    if (license && /\b(?:MPL|EPL|GPL|AGPL|LGPL|CC-BY)\b/i.test(license)) weakCopyleft.push(`${name} (${license})`);
    if (notices[name]) {
      usedNotices.push(name);
      if (!noticesText.includes(name)) problems.push(`third-party notice is missing for ${name}`);
      if (notices[name].license && !(license ?? '').includes(notices[name].license)) problems.push(`notice license for ${name} does not match ${license}`);
    }
  }
  for (const [name, notice] of Object.entries(notices)) {
    if (!lock.packages?.[`node_modules/${name}`]) problems.push(`notice refers to a package that is not installed: ${name}`);
    if (!noticesText.includes(name)) problems.push(`third-party notice is missing for ${name}`);
  }
  return {problems, counts, weakCopyleft, usedExceptions, usedNotices};
}
