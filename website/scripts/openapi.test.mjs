import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {apiState, sha256} from './lib.mjs';
import {buildOpenApiReference} from './checks/openapi.mjs';

const website = path.join(import.meta.dirname, '..');
const repository = path.dirname(website);
const pin = JSON.parse(fs.readFileSync(path.join(website, 'reference/api-pin.json'), 'utf8'));
const artifact = fs.readFileSync(path.join(website, 'static/reference/openapi.json'));
// The authoritative artifact, not a frozen literal, is the version/count source.
const authoritative = JSON.parse(
  fs.readFileSync(path.join(repository, 'api/openapi/v1/openapi.json'), 'utf8'),
);
const authoritativeBytes = fs.readFileSync(path.join(repository, 'api/openapi/v1/openapi.json'));
const operationCount = Object.values(authoritative.paths).reduce(
  (total, item) => total + ['get', 'put', 'post', 'delete', 'patch'].filter((method) => item[method]).length,
  0,
);

test('the committed OpenAPI artifact matches its repository source path and digest', () => {
  assert.equal(pin.status, 'imported');
  assert.equal(pin.repository, 'melodee-project/melodee');
  assert.equal(pin.sourcePath, 'api/openapi/v1/openapi.json');
  assert.equal(pin.sourceCommit, undefined);
  assert.equal(pin.contractVersion, authoritative.info.version);
  assert.equal(pin.sha256, sha256(authoritativeBytes));
  assert.equal(sha256(artifact), pin.sha256);
  assert.equal(pin.operationCount, operationCount);
  assert.equal(pin.pathCount, Object.keys(authoritative.paths).length);
  assert.doesNotThrow(() => apiState(pin, artifact));
});

test('the rendered API reference is generated from the pinned artifact', () => {
  const reference = buildOpenApiReference(pin, artifact);
  assert.equal(reference.status, 'imported');
  assert.equal(reference.version, authoritative.info.version);
  assert.equal(reference.openapi, '3.1.0');
  assert.ok(reference.operationCount >= 150);
  assert.equal(reference.operationCount, pin.operationCount);
  assert.equal(reference.pathCount, pin.pathCount);
  assert.equal(reference.source.repository, 'melodee-project/melodee');
  assert.equal(reference.source.sourcePath, 'api/openapi/v1/openapi.json');
  assert.equal(reference.source.sourceCommit, undefined);
  assert.equal(reference.operations.length, reference.operationCount);
  assert.equal(new Set(reference.operations.map(operation => operation.anchor)).size, reference.operationCount);
  assert.ok(reference.tags.some(tag => tag.name === 'catalog'));
  assert.ok(reference.operations.some(operation => operation.path === '/api/v1/tracks' && operation.method === 'GET'));
  assert.ok(reference.securitySchemes.some(scheme => scheme.name === 'bearerAuth'));
  const generated = JSON.parse(fs.readFileSync(path.join(website, 'src/generated/openapi-reference.json'), 'utf8'));
  assert.equal(generated.operationCount, reference.operationCount);
});

test('the generated reference does not expose live-call or secret material', () => {
  const text = fs.readFileSync(path.join(website, 'src/generated/openapi-reference.json'), 'utf8');
  assert.doesNotMatch(text, /-----BEGIN [A-Z ]*PRIVATE KEY-----/);
  assert.doesNotMatch(text, /\b(?:gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16})\b/);
  assert.match(text, /no live request console|static|operation/i);
});
