#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site} from './lib.mjs';

const require = createRequire(import.meta.url);
const {siteSettings} = require('../site-settings.cjs');
const LINK_RE = /\b(href|src)\s*=\s*["']([^"']*)["']/gi;
const SRCSET_RE = /\bsrcset\s*=\s*["']([^"']*)["']/gi;
const EXTERNAL = /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i;

export function pageUrlForFile(file, buildDir, baseUrl) {
  const relative = path.relative(buildDir, file).split(path.sep).join('/').replace(/index\.html$/, '');
  return `${baseUrl}${relative}`.replace(/\/{2,}/g, '/');
}

export function targetFileForUrl(urlPath) {
  let decoded;
  try { decoded = decodeURIComponent(urlPath); } catch { decoded = urlPath; }
  let relative = decoded.replace(/^\/+/, '');
  if (!relative || relative.endsWith('/')) relative += 'index.html';
  else if (!path.posix.extname(relative)) relative += '/index.html';
  const normalized = path.posix.normalize(relative);
  if (normalized.startsWith('..') || normalized.includes('/../')) return null;
  return normalized;
}

export function resolveInternal(raw, pageUrl, baseUrl) {
  const value = raw.trim();
  if (!value || EXTERNAL.test(value)) return null;
  if (value.startsWith('#')) {
    if (value.length <= 1) return null;
    let pagePath = pageUrl;
    if (baseUrl !== '/') {
      const base = baseUrl.replace(/\/$/, '');
      if (pagePath === base || pagePath.startsWith(`${base}/`)) pagePath = pagePath.slice(base.length) || '/';
    }
    return {urlPath: pagePath, fragment: value.slice(1), missingBase: false};
  }
  const hashIndex = value.indexOf('#');
  const fragment = hashIndex >= 0 ? value.slice(hashIndex + 1) : '';
  const withoutHash = hashIndex >= 0 ? value.slice(0, hashIndex) : value;
  const queryIndex = withoutHash.indexOf('?');
  const rawPath = queryIndex >= 0 ? withoutHash.slice(0, queryIndex) : withoutHash;
  if (!rawPath) return null;
  let resolved;
  if (rawPath.startsWith('/')) {
    resolved = rawPath;
  } else {
    const baseDir = pageUrl.endsWith('/') ? pageUrl : path.posix.dirname(pageUrl);
    resolved = path.posix.resolve(baseDir, rawPath);
  }
  resolved = path.posix.normalize(resolved);
  let missingBase = false;
  if (baseUrl !== '/') {
    const base = baseUrl.replace(/\/$/, '');
    if (resolved === base || resolved.startsWith(`${base}/`)) {
      resolved = resolved.slice(base.length) || '/';
    } else {
      missingBase = true;
    }
  }
  return {urlPath: resolved, fragment, missingBase};
}

export function checkHtml(file, buildDir, baseUrl) {
  // SVG <use href="#..."> references are sprite IDs, not page anchors.
  const html = fs.readFileSync(file, 'utf8').replace(/<use\b[^>]*>/gi, '');
  const pageUrl = pageUrlForFile(file, buildDir, baseUrl);
  const targets = [];
  for (const regex of [LINK_RE]) {
    let match;
    while ((match = regex.exec(html))) targets.push(match[2]);
  }
  let match;
  while ((match = SRCSET_RE.exec(html))) {
    for (const candidate of match[1].split(',')) targets.push(candidate.trim().split(/\s+/)[0]);
  }
  const broken = [];
  let checked = 0;
  for (const raw of targets) {
    const resolved = resolveInternal(raw, pageUrl, baseUrl);
    if (!resolved) continue;
    checked += 1;
    if (resolved.missingBase) {
      broken.push({page: pageUrl, link: raw, reason: 'internal link is missing the deployment base path'});
      continue;
    }
    const target = targetFileForUrl(resolved.urlPath);
    const targetPath = target ? path.join(buildDir, target) : null;
    if (!targetPath || !fs.existsSync(targetPath)) {
      broken.push({page: pageUrl, link: raw, reason: target ? 'missing target file' : 'unsafe path'});
      continue;
    }
    if (resolved.fragment) {
      let id;
      try { id = decodeURIComponent(resolved.fragment); } catch { id = resolved.fragment; }
      const escaped = id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const targetHtml = fs.readFileSync(targetPath, 'utf8');
      if (!new RegExp(`\\b(?:id|name)=["']${escaped}["']`).test(targetHtml)) {
        broken.push({page: pageUrl, link: raw, reason: `missing anchor #${id}`});
      }
    }
  }
  return {checked, broken};
}

export function checkLinks({buildDir = path.join(site, 'build'), baseUrl = '/'} = {}) {
  if (!fs.existsSync(buildDir)) throw new Error(`build directory not found: ${buildDir}`);
  const files = [];
  const walk = directory => {
    for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
      const absolute = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(absolute);
      else if (entry.name.endsWith('.html')) files.push(absolute);
    }
  };
  walk(buildDir);
  const broken = [];
  let checked = 0;
  for (const file of files) {
    const result = checkHtml(file, buildDir, baseUrl);
    checked += result.checked;
    broken.push(...result.broken);
  }
  return {files: files.length, checked, broken};
}

function main() {
  const args = process.argv.slice(2);
  let buildDir = path.join(site, 'build');
  let mode = process.env.MELODEE_WEBSITE_MODE || 'local';
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === '--build') buildDir = path.resolve(args[++i]);
    else if (args[i] === '--mode') mode = args[++i];
  }
  const {baseUrl} = siteSettings(mode);
  const result = checkLinks({buildDir, baseUrl});
  for (const item of result.broken) console.error(`BROKEN ${item.page} -> ${item.link} (${item.reason})`);
  if (result.broken.length) {
    console.error(`FAIL: ${result.broken.length} broken internal link/anchor target(s) in ${result.files} HTML files.`);
    process.exit(1);
  }
  console.log(`PASS: ${result.checked} internal link/anchor targets across ${result.files} HTML files (${mode}, base ${baseUrl}).`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname)) main();
