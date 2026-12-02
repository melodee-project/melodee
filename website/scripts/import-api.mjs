// Offline import of the repository-local authoritative OpenAPI artifact.
//
// The API contract lives at api/openapi/v1/openapi.json in this consolidated
// repository. The importer validates the JSON document, records SHA-256
// provenance and copies the exact bytes; it never fetches a remote revision.
import fs from 'node:fs';
import path from 'node:path';
import {site, repo, sha256, writeJson, apiState} from './lib.mjs';
import {buildOpenApiReference} from './checks/openapi.mjs';

const SOURCE_PATH = 'api/openapi/v1/openapi.json';
const ARTIFACT_PATH = 'openapi/v1/openapi.json';
const SOURCE_FILE = path.join(repo, SOURCE_PATH);

if (process.argv.length > 2) throw Error('Usage: npm run import:api (no arguments)');
if (!fs.statSync(SOURCE_FILE, {throwIfNoEntry: false})?.isFile()) throw Error(`Missing authoritative API artifact: ${SOURCE_PATH}`);
const bytes = fs.readFileSync(SOURCE_FILE);
let spec;
try {
  spec = JSON.parse(bytes.toString('utf8'));
} catch (error) {
  throw Error(`Authoritative API artifact is not valid JSON: ${error.message}`);
}
if (!spec.openapi?.startsWith('3.') || !spec.paths || typeof spec.info?.version !== 'string' || !spec.info.version) throw Error('Authoritative API artifact is not a versioned OpenAPI 3.x document with paths.');
const basePin = {
  schema: 1,
  status: 'imported',
  repository: 'melodee-project/melodee',
  sourcePath: SOURCE_PATH,
  artifactPath: ARTIFACT_PATH,
  sha256: sha256(bytes),
  contractVersion: spec.info.version,
};
const reference = buildOpenApiReference(basePin, bytes);
const pin = {...basePin, operationCount: reference.operationCount, pathCount: reference.pathCount};
apiState(pin, bytes);
const dest = path.join(site, 'static/reference/openapi.json');
fs.mkdirSync(path.dirname(dest), {recursive: true});
fs.writeFileSync(dest, bytes);
writeJson(path.join(site, 'reference/api-pin.json'), pin);
writeJson(path.join(site, 'src/generated/openapi-reference.json'), reference);
console.log(`Imported ${SOURCE_PATH} (contract ${pin.contractVersion}, ${pin.operationCount} operations across ${pin.pathCount} paths, SHA-256 ${pin.sha256}). Review the diff and run check/build.`);
