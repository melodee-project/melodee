#!/usr/bin/env node
// Resumable, fail-closed GitHub Pages cutover for https://melodee.org.
//
// This automates `website/CUTOVER.md` sections C (transfer) and D (rollback)
// using the documented `gh` interfaces. It never touches DNS, credentials,
// protection rules, packages or unrelated content.
//
// Commands
//   preflight            read-only; captures the current legacy/new configuration
//                        into .prechecks/cutover-state.json and refuses to
//                        continue unless the domain-verification gate is open.
//   cutover [--dry-run]  performs the transfer (`--confirm` required); rolls back
//                        automatically if the assignment is not a verified domain
//                        or if the canonical deployment fails to verify.
//   verify               verifies the live canonical site (HTTP + Chromium).
//   rollback --confirm   restores the captured legacy configuration.
//   status               prints the persisted state.
//
// The new repository's automatic deployment is paused first, and any in-flight
// run is allowed to finish, so no queued preview deployment can overwrite the
// canonical deployment.
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const siteDir = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const statePath = path.join(siteDir, '.prechecks/cutover-state.json');
const NEW_REPO = 'melodee-project/melodee';
const LEGACY_REPO = 'melodee-project/melodee-net';
const DOMAIN = 'melodee.org';
const LEGACY_MARKER = 'content="Jekyll';
const HEALTH_TIMEOUT_MS = 30 * 60 * 1000;
const DRAIN_TIMEOUT_MS = 15 * 60 * 1000;
const POLL_MS = 30 * 1000;
const ENV = {...process.env, GH_PAGER: 'cat', NO_COLOR: '1'};

const args = process.argv.slice(2);
const command = args[0] ?? 'status';
const confirmed = args.includes('--confirm');
const dryRun = args.includes('--dry-run');

function log(message) { process.stdout.write(`[${new Date().toISOString()}] ${message}\n`); }
function fail(message) { throw new Error(message); }

function ghCli(argv, options = {}) {
  return execFileSync('gh', argv, {encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, env: ENV, ...options}).trim();
}
function ghApi(argv, {input} = {}) {
  try {
    return ghCli(['api', ...argv], {input});
  } catch (error) {
    throw new Error(`gh api ${argv.join(' ')} failed: ${String(error.stderr ?? '').trim() || error.message}`);
  }
}
function ghJson(argv, options) { const output = ghApi(argv, options); return output ? JSON.parse(output) : null; }

function readState() {
  if (!fs.existsSync(statePath)) return null;
  return JSON.parse(fs.readFileSync(statePath, 'utf8'));
}
function writeState(patch) {
  const state = {...(readState() ?? {}), ...patch, updatedAt: new Date().toISOString()};
  fs.mkdirSync(path.dirname(statePath), {recursive: true});
  fs.writeFileSync(statePath, `${JSON.stringify(state, null, 2)}\n`);
  return state;
}
function step(name) { writeState({phase: name, [`at:${name}`]: new Date().toISOString()}); }

const pages = repo => ghJson([`repos/${repo}/pages`]);
function variables(repo) {
  const list = ghJson([`repos/${repo}/actions/variables?per_page=100`])?.variables ?? [];
  return Object.fromEntries(list.map(variable => [variable.name, variable.value]));
}
function fileContent(repo, filePath, ref = 'main') {
  const encoded = ghJson([`repos/${repo}/contents/${filePath}?ref=${ref}`]);
  return {sha: encoded.sha, content: Buffer.from(encoded.content ?? '', 'base64').toString('utf8')};
}
function tryFileContent(repo, filePath) { try { return fileContent(repo, filePath); } catch { return null; } }

function dns(name, type) {
  try { return execFileSync('dig', ['+short', name, type], {encoding: 'utf8'}).trim().split('\n').filter(Boolean); } catch { return []; }
}
// A negative answer can be cached locally long after the owner adds the record,
// so fall back to DNS-over-HTTPS answers from the authoritative zone.
async function dohTxt(name) {
  for (const endpoint of [
    `https://cloudflare-dns.com/dns-query?name=${name}&type=TXT`,
    `https://dns.google/resolve?name=${name}&type=TXT`,
  ]) {
    try {
      const response = await fetch(endpoint, {headers: {accept: 'application/dns-json'}});
      const body = await response.json();
      const answers = (body.Answer ?? []).filter(entry => entry.type === 16)
        .map(entry => String(entry.data).replace(/^"|"$/g, ''));
      if (answers.length) return answers;
    } catch { /* try the next resolver */ }
  }
  return [];
}
async function fetchStatus(url, init = {}) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 30000);
  try {
    const response = await fetch(url, {...init, signal: controller.signal, redirect: init.redirect ?? 'follow'});
    return {status: response.status, body: await response.text(), headers: response.headers};
  } finally { clearTimeout(timer); }
}
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

// ---------------------------------------------------------------------------
// Capture and preflight
// ---------------------------------------------------------------------------
function capture() {
  const state = {
    domain: DOMAIN, newRepo: NEW_REPO, legacyRepo: LEGACY_REPO, capturedAt: new Date().toISOString(),
    newPages: pages(NEW_REPO), legacyPages: pages(LEGACY_REPO),
    newVariables: variables(NEW_REPO), legacyVariables: variables(LEGACY_REPO),
    newHead: ghJson([`repos/${NEW_REPO}/commits/main`]).sha,
    legacyHead: ghJson([`repos/${LEGACY_REPO}/commits/main`]).sha,
    legacyCnameFile: tryFileContent(LEGACY_REPO, 'docs/CNAME'),
    dns: {
      apexA: dns(DOMAIN, 'A'), apexAAAA: dns(DOMAIN, 'AAAA'), wwwCname: dns(`www.${DOMAIN}`, 'CNAME'),
      caa: dns(DOMAIN, 'CAA'), challengeTxt: dns(`_github-pages-challenge-melodee-project.${DOMAIN}`, 'TXT'),
    },
  };
  return state;
}

async function preflight() {
  log('Checking GitHub authentication and repository administration rights');
  execFileSync('gh', ['auth', 'status'], {encoding: 'utf8', env: ENV});
  for (const repo of [NEW_REPO, LEGACY_REPO]) {
    const permissions = ghJson([`repos/${repo}`]).permissions ?? {};
    if (!permissions.admin) fail(`Authenticated account is not an administrator of ${repo}`);
  }

  const state = writeState(capture());
  log(`Captured state in ${path.relative(process.cwd(), statePath)}`);
  log(`Legacy Pages: cname=${state.legacyPages?.cname ?? '(none)'} build_type=${state.legacyPages?.build_type} source=${state.legacyPages?.source?.branch}${state.legacyPages?.source?.path}`);
  log(`New Pages: cname=${state.newPages?.cname ?? '(none)'} build_type=${state.newPages?.build_type} url=${state.newPages?.html_url}`);
  log(`New variables: ${JSON.stringify(state.newVariables)}`);
  log(`DNS: A=${state.dns.apexA.join(',') || 'none'} AAAA=${state.dns.apexAAAA.join(',') || 'none'} www=${state.dns.wwwCname.join(',') || 'none'} challengeTXT=${state.dns.challengeTxt.join(',') || 'none'}`);

  const problems = [];
  if (state.legacyPages?.cname !== DOMAIN) problems.push(`legacy repository no longer owns ${DOMAIN} (cname=${state.legacyPages?.cname ?? 'null'})`);
  if (state.newPages?.build_type !== 'workflow') problems.push(`new repository is not Actions-based (build_type=${state.newPages?.build_type})`);
  if (state.newPages?.cname === DOMAIN) problems.push('new repository already owns the domain; use `verify` instead of `cutover`');
  if (state.newVariables.MELODEE_WEBSITE_MODE !== 'preview') problems.push(`MELODEE_WEBSITE_MODE is ${state.newVariables.MELODEE_WEBSITE_MODE}, expected preview before cutover`);
  if (state.legacyPages?.https_certificate?.state !== 'approved') problems.push(`legacy certificate is ${state.legacyPages?.https_certificate?.state ?? 'missing'}`);
  if ((state.newPages?.protected_domain_state ?? null) === 'unverified') problems.push('new repository reports an unverified protected domain');

  // Gate: GitHub must treat melodee.org as a verified domain for the
  // organization. `protected_domain_state: verified` on the site that currently
  // holds the domain is the authoritative signal; the challenge TXT corroborates
  // it. The post-assignment check proves the new site inherits the verification.
  const challengeTxt = state.dns.challengeTxt.length ? state.dns.challengeTxt : await dohTxt(`_github-pages-challenge-melodee-project.${DOMAIN}`);
  const challengePresent = challengeTxt.some(value => value.length > 8);
  const legacyVerified = state.legacyPages?.protected_domain_state === 'verified';
  log(`Domain gate: legacy protected_domain_state=${state.legacyPages?.protected_domain_state ?? 'null'} challengeTXT=${challengePresent ? 'present' : 'missing'}`);
  if (!legacyVerified && !challengePresent) {
    problems.push(`domain ownership is not verified (protected_domain_state=${state.legacyPages?.protected_domain_state ?? 'null'}, challenge TXT missing); complete Organization settings → Pages → Add a domain and re-run`);
  }

  const legacyLive = await fetchStatus(`https://${DOMAIN}/`);
  if (legacyLive.status !== 200) problems.push(`https://${DOMAIN}/ returned ${legacyLive.status} before cutover`);
  if (!legacyLive.body.includes(LEGACY_MARKER)) problems.push(`https://${DOMAIN}/ does not contain the legacy ${LEGACY_MARKER} marker`);

  const preview = await fetchStatus('https://melodee-project.github.io/melodee/');
  if (preview.status !== 200 || !/noindex/i.test(preview.body)) problems.push(`preview is not live/noindex (HTTP ${preview.status})`);

  if (problems.length) {
    for (const problem of problems) process.stdout.write(`BLOCKED ${problem}\n`);
    process.stdout.write(`\nPreflight failed closed with ${problems.length} blocking condition(s). No production change was made.\n`);
    process.exit(2);
  }
  log('Preflight passed: domain verification, legacy baseline and preview are in the expected state');
}

// ---------------------------------------------------------------------------
// Mutating helpers
// ---------------------------------------------------------------------------
function setDeploy(repo, value) {
  log(`Setting MELODEE_WEBSITE_DEPLOY=${value} on ${repo}`);
  ghCli(['variable', 'set', 'MELODEE_WEBSITE_DEPLOY', '--body', String(value), '-R', repo]);
}
function setVariable(repo, name, value) {
  log(`Setting ${name}=${value} on ${repo}`);
  ghCli(['variable', 'set', name, '--body', String(value), '-R', repo]);
}
function activeRuns(repo) {
  const runs = ghJson([`repos/${repo}/actions/runs?per_page=30`])?.workflow_runs ?? [];
  return runs.filter(run => ['in_progress', 'queued', 'waiting', 'requested', 'pending'].includes(run.status));
}
async function drainRuns(repo) {
  const deadline = Date.now() + DRAIN_TIMEOUT_MS;
  while (Date.now() < deadline) {
    const active = activeRuns(repo);
    if (active.length === 0) return;
    log(`Waiting for ${active.length} active run(s): ${active.map(run => `${run.id}(${run.status})`).join(', ')}`);
    await sleep(20000);
  }
  fail('workflow runs were still active after the drain window; refusing to cut over');
}
function detachLegacyDomain() {
  log(`Removing the custom domain from ${LEGACY_REPO}`);
  ghApi(['--method', 'PUT', `repos/${LEGACY_REPO}/pages`, '--input', '-'], {input: '{"cname":null}\n'});
  const after = pages(LEGACY_REPO);
  if (after?.cname) fail(`legacy repository still reports cname=${after.cname} after detach`);
}
function assignNewDomain() {
  log(`Assigning ${DOMAIN} to ${NEW_REPO}`);
  ghApi(['--method', 'PUT', `repos/${NEW_REPO}/pages`, '-f', `cname=${DOMAIN}`]);
  const after = pages(NEW_REPO);
  if (after?.cname !== DOMAIN) fail(`new repository reports cname=${after?.cname ?? 'null'} after assignment`);
  log(`protected_domain_state=${after.protected_domain_state ?? 'null'} https_enforced=${after.https_enforced}`);
  if (after.protected_domain_state !== 'verified') {
    fail(`domain assigned but protected_domain_state=${after.protected_domain_state ?? 'null'} (expected verified)`);
  }
  return after;
}
async function removeLegacyCnameFile() {
  if (pages(LEGACY_REPO)?.cname === DOMAIN) fail('legacy Pages still owns the custom domain; refusing to edit docs/CNAME');
  const current = tryFileContent(LEGACY_REPO, 'docs/CNAME');
  if (!current) { log('docs/CNAME is already absent from the legacy branch'); return false; }
  log('Removing docs/CNAME from the legacy branch with a dedicated commit');
  ghApi(['--method', 'DELETE', `repos/${LEGACY_REPO}/contents/docs/CNAME`,
    '-f', `message=chore(pages): remove CNAME after ${DOMAIN} moved to ${NEW_REPO}`,
    '-f', `sha=${current.sha}`, '-f', 'branch=main']);
  return true;
}
function dispatchCanonical() {
  const head = ghJson([`repos/${NEW_REPO}/commits/main`]).sha;
  const before = new Set((ghJson([`repos/${NEW_REPO}/actions/workflows/website.yml/runs?per_page=30`])?.workflow_runs ?? []).map(run => run.id));
  log(`Dispatching website.yml on main at ${head}`);
  ghCli(['workflow', 'run', 'website.yml', '--ref', 'main', '-R', NEW_REPO]);
  return {head, before};
}
async function findDispatchedRun({head, before}) {
  const deadline = Date.now() + 5 * 60 * 1000;
  while (Date.now() < deadline) {
    const runs = ghJson([`repos/${NEW_REPO}/actions/workflows/website.yml/runs?per_page=30&event=workflow_dispatch`])?.workflow_runs ?? [];
    const candidates = runs.filter(run => !before.has(run.id) && run.head_sha === head);
    if (candidates.length) return candidates.sort((a, b) => b.id - a.id)[0];
    await sleep(5000);
  }
  fail('The dispatched workflow run did not appear within five minutes');
}
function watchRun(runId) {
  log(`Watching run ${runId}`);
  execFileSync('gh', ['run', 'watch', String(runId), '--exit-status', '-R', NEW_REPO, '--interval', '20'],
    {stdio: 'inherit', env: ENV});
}
async function waitForCertificate() {
  const deadline = Date.now() + HEALTH_TIMEOUT_MS;
  while (Date.now() < deadline) {
    const current = pages(NEW_REPO);
    const certificate = current?.https_certificate;
    log(`certificate=${certificate?.state ?? 'none'} https_enforced=${current?.https_enforced} cname=${current?.cname ?? 'null'}`);
    if (certificate?.state === 'approved' && Array.isArray(certificate.domains) && certificate.domains.some(d => d === DOMAIN)) return current;
    await sleep(POLL_MS);
  }
  fail(`certificate was not approved within ${HEALTH_TIMEOUT_MS / 60000} minutes`);
}
async function enforceHttps() {
  const current = pages(NEW_REPO);
  if (current?.https_enforced) { log('HTTPS enforcement already enabled'); return; }
  if (current?.https_certificate?.state !== 'approved') fail('cannot enforce HTTPS before the certificate is approved');
  log('Enabling HTTPS enforcement');
  const updated = ghJson(['--method', 'PUT', `repos/${NEW_REPO}/pages`, '-F', 'https_enforced=true']);
  if (!updated?.https_enforced) fail('HTTPS enforcement did not stick');
}
// Immediately after the domain moves, GitHub's edge can still serve the previous
// site (or an incomplete asset set) for a short period. Wait until the hostname
// serves the canonical Docusaurus document *and* its app bundle before the full
// verification runs, otherwise a healthy deployment looks like a failure.
async function waitForDomainServing() {
  const deadline = Date.now() + 15 * 60 * 1000;
  let last = 'no attempt';
  while (Date.now() < deadline) {
    try {
      const home = await fetchStatus(`https://${DOMAIN}/`);
      const isDocusaurus = /Docusaurus v3\./.test(home.body);
      const canonicalHref = (home.body.match(/<link[^>]+rel="canonical"[^>]+href="([^"]+)"/) ?? [])[1] ?? '';
      let canonical = false;
      try {
        const parsedCanonical = new URL(canonicalHref);
        canonical = parsedCanonical.protocol === 'https:' && parsedCanonical.hostname === DOMAIN;
      } catch {
        canonical = false;
      }
      const asset = (home.body.match(/(?:src|href)="(\/assets\/js\/[^"]+\.js)"/) ?? [])[1] ?? null;
      const assetStatus = asset ? (await fetchStatus(`https://${DOMAIN}${asset}`)).status : 0;
      last = `HTTP ${home.status} docusaurus=${isDocusaurus} canonical=${canonical} asset=${asset ?? 'none'} (${assetStatus})`;
      if (home.status === 200 && isDocusaurus && canonical && assetStatus === 200) {
        log('The domain now serves the canonical Docusaurus site and its app bundle');
        return;
      }
    } catch (error) { last = error.message; }
    log(`Waiting for the edge to serve the canonical site — ${last}`);
    await sleep(15000);
  }
  fail(`https://${DOMAIN}/ did not serve the canonical site within 15 minutes (${last})`);
}

async function verifyLive() {
  for (let attempt = 1; attempt <= 2; attempt += 1) {
    log(`Running the reusable hosted verification against https://${DOMAIN} (attempt ${attempt})`);
    try {
      execFileSync('node', [path.join(siteDir, 'scripts/hosted-check.mjs'), '--mode', 'canonical', '--url', `https://${DOMAIN}`,
        '--json', path.join(siteDir, '.prechecks/hosted-canonical.json')], {stdio: 'inherit', env: ENV});
      return;
    } catch (error) {
      if (attempt === 2) throw error;
      log('Hosted verification failed; retrying once in 60 seconds');
      await sleep(60000);
    }
  }
}

// Moving the domain makes GitHub rewrite the legacy `docs/CNAME`, which can race
// its own Jekyll build. The repository must stay publishable for rollback, so
// make sure the legacy Pages site ends in a `built` state.
async function ensureLegacyPagesBuilt() {
  let current = pages(LEGACY_REPO);
  if (current?.status === 'built') return;
  log(`Legacy Pages status is ${current?.status ?? 'unknown'}; triggering a rebuild`);
  try { ghApi(['--method', 'POST', `repos/${LEGACY_REPO}/pages/builds`]); } catch (error) { log(`rebuild request failed: ${error.message}`); }
  const deadline = Date.now() + 10 * 60 * 1000;
  while (Date.now() < deadline) {
    await sleep(15000);
    current = pages(LEGACY_REPO);
    log(`legacy Pages status=${current?.status ?? 'unknown'}`);
    if (current?.status === 'built') return;
  }
  fail('legacy Pages site did not return to a built state');
}

async function restorePreviewDeployment() {
  const head = ghJson([`repos/${NEW_REPO}/commits/main`]).sha;
  const before = new Set((ghJson([`repos/${NEW_REPO}/actions/workflows/website.yml/runs?per_page=30`])?.workflow_runs ?? []).map(run => run.id));
  log(`Dispatching a preview deployment to restore the project Pages URL for ${head}`);
  ghCli(['workflow', 'run', 'website.yml', '--ref', 'main', '-R', NEW_REPO]);
  try {
    const run = await findDispatchedRun({head, before});
    watchRun(run.id);
    log(`Preview deployment restored by run ${run.id}`);
  } catch (error) {
    log(`preview redeploy did not complete: ${error.message}`);
  }
}

// ---------------------------------------------------------------------------
// Cutover
// ---------------------------------------------------------------------------
async function cutover() {
  if (!confirmed) fail('cutover is destructive; re-run with --confirm');
  await preflight();
  const state = readState();
  if (state.phase && !['preflight', 'verified'].includes(state.phase)) log(`Resuming from persisted phase "${state.phase}"`);
  const errors = [];
  let domainMoved = false;
  try {
    // Build and publish the canonical artifact *before* the domain moves, so the
    // apex never serves the preview build with /melodee/ base paths.
    step('pausing');
    setDeploy(NEW_REPO, false);
    await drainRuns(NEW_REPO);

    step('canonicalizing');
    setVariable(NEW_REPO, 'MELODEE_WEBSITE_MODE', 'canonical');
    setDeploy(NEW_REPO, true);
    step('dispatching');
    const run = await findDispatchedRun(dispatchCanonical());
    writeState({runId: run.id, runUrl: run.html_url, runHead: run.head_sha});
    watchRun(run.id);
    const jobs = ghJson([`repos/${NEW_REPO}/actions/runs/${run.id}/jobs`])?.jobs ?? [];
    const missing = ['verify', 'deploy'].filter(name => !jobs.some(job => job.name === name && job.conclusion === 'success'));
    if (missing.length) fail(`run ${run.id} did not report successful ${missing.join(' and ')} job(s)`);
    const deployment = (ghJson([`repos/${NEW_REPO}/deployments?per_page=5`]) ?? [])
      .find(entry => entry.sha === run.head_sha && entry.environment === 'github-pages');
    if (!deployment) fail(`no github-pages deployment recorded for ${run.head_sha}; refusing to move the domain onto an unverified artifact`);
    writeState({deploymentId: deployment.id});

    step('detaching');
    detachLegacyDomain();
    step('assigning');
    assignNewDomain();
    domainMoved = true;

    step('cleaning_legacy');
    await removeLegacyCnameFile();

    step('certificate');
    await waitForCertificate();
    await enforceHttps();
    step('readiness');
    await waitForDomainServing();
    step('verifying');
    await verifyLive();
    step('healing_legacy');
    await ensureLegacyPagesBuilt();
    step('verified');
    log('Cutover verified');
  } catch (error) {
    errors.push(error.message);
    log(`CUTOVER FAILED: ${error.message}`);
    if (!domainMoved) {
      log('The domain never moved, so only the deployment variables are restored; production is untouched');
      for (const [name, value] of Object.entries(state?.newVariables ?? {})) {
        try { setVariable(NEW_REPO, name, value); } catch (restoreError) { log(`variable restore ${name} failed: ${restoreError.message}`); }
      }
      writeState({phase: 'aborted', failure: errors.join(' | ')});
      process.exit(1);
    }
    log('Starting the bounded rollback');
    try { await rollback(); } catch (rollbackError) {
      errors.push(`rollback failed: ${rollbackError.message}`);
      log(`ROLLBACK FAILED: ${rollbackError.message}`);
    }
    writeState({failure: errors.join(' | ')});
    process.exit(1);
  }
}

async function rollback() {
  const state = readState();
  if (!state?.legacyPages) fail('no captured legacy configuration; cannot roll back safely');
  log('Rolling back to the captured legacy configuration');
  try { setDeploy(NEW_REPO, false); } catch (error) { log(`pause failed: ${error.message}`); }

  for (const run of activeRuns(NEW_REPO)) {
    log(`Cancelling run ${run.id}`);
    try { ghCli(['run', 'cancel', String(run.id), '-R', NEW_REPO]); } catch (error) { log(`cancel failed: ${error.message}`); }
  }

  if (pages(NEW_REPO)?.cname === DOMAIN) {
    log(`Removing ${DOMAIN} from ${NEW_REPO}`);
    ghApi(['--method', 'PUT', `repos/${NEW_REPO}/pages`, '--input', '-'], {input: '{"cname":null}\n'});
  }

  log(`Restoring ${DOMAIN} on ${LEGACY_REPO}`);
  ghApi(['--method', 'PUT', `repos/${LEGACY_REPO}/pages`, '-f', `cname=${DOMAIN}`]);
  if (state.legacyPages?.source) {
    const payload = JSON.stringify({source: {branch: state.legacyPages.source.branch, path: state.legacyPages.source.path}});
    try { ghApi(['--method', 'PUT', `repos/${LEGACY_REPO}/pages`, '--input', '-'], {input: `${payload}\n`}); }
    catch (error) { log(`legacy source restore reported: ${error.message}`); }
  }

  if (state.legacyCnameFile?.content?.trim() && !tryFileContent(LEGACY_REPO, 'docs/CNAME')?.content?.trim()) {
    log('Restoring docs/CNAME on the legacy branch');
    ghApi(['--method', 'PUT', `repos/${LEGACY_REPO}/contents/docs/CNAME`,
      '-f', 'message=chore(pages): restore docs/CNAME for the legacy deployment',
      '-f', `content=${Buffer.from(state.legacyCnameFile.content).toString('base64')}`, '-f', 'branch=main']);
  }

  for (const [name, value] of Object.entries(state.newVariables ?? {})) {
    try { setVariable(NEW_REPO, name, value); } catch (error) { log(`variable restore ${name} failed: ${error.message}`); }
  }

  try { await restorePreviewDeployment(); } catch (error) { log(`preview restore reported: ${error.message}`); }

  const deadline = Date.now() + HEALTH_TIMEOUT_MS;
  let healthy = false;
  while (Date.now() < deadline) {
    const live = await fetchStatus(`https://${DOMAIN}/`);
    if (live.status === 200 && live.body.includes(LEGACY_MARKER)) { healthy = true; break; }
    log(`legacy site not restored yet (HTTP ${live.status}); waiting`);
    await sleep(POLL_MS);
  }
  if (!healthy) fail('legacy site did not return within the rollback window; keep deployments paused and inspect manually');
  try { await ensureLegacyPagesBuilt(); } catch (error) { log(`legacy rebuild after rollback reported: ${error.message}`); }
  writeState({phase: 'rolled_back'});
  log(`Rollback verified: https://${DOMAIN}/ serves the legacy site again`);
}

// ---------------------------------------------------------------------------
async function main() {
  switch (command) {
    case 'preflight': await preflight(); break;
    case 'cutover':
      if (dryRun) { await preflight(); log('DRY RUN: eligibility confirmed; no production change made'); break; }
      await cutover(); break;
    case 'verify': verifyLive(); break;
    case 'rollback':
      if (!confirmed) fail('rollback changes production; re-run with --confirm');
      await rollback(); break;
    case 'status': {
      const state = readState();
      if (!state) { process.stdout.write('No cutover state recorded. Run `preflight` first.\n'); break; }
      process.stdout.write(`${JSON.stringify({phase: state.phase, capturedAt: state.capturedAt, updatedAt: state.updatedAt,
        runUrl: state.runUrl, failure: state.failure, newCname: state.newPages?.cname ?? null,
        legacyCname: state.legacyPages?.cname ?? null}, null, 2)}\n`);
      break;
    }
    default: fail(`Unknown command: ${command} (use preflight|cutover|verify|rollback|status)`);
  }
}

await main();
