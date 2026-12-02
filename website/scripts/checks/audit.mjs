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

export function assertAuditClean(report) {
  const {counts, vulnerabilities} = report;
  const total = SEVERITIES.reduce((sum, severity) => sum + (counts[severity] ?? 0), 0);
  if (total > 0) {
    const lines = vulnerabilities.map(v => `- ${v.severity}: ${v.name} (${v.range})`).join('\n');
    throw new Error(`npm audit is not clean: ${counts.critical ?? 0} critical, ${counts.high ?? 0} high, ${counts.moderate ?? 0} moderate, ${counts.low ?? 0} low\n${lines}`);
  }
  return true;
}
