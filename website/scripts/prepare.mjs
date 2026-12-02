import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site,repo,readJson,requireFile,writeJson,releaseState,validateRedirects,apiState,sha256} from './lib.mjs';
import {validateComponents} from './checks/components.mjs';
import {validateLegacyInventory} from './checks/legacy-inventory.mjs';
import {buildOpenApiReference} from './checks/openapi.mjs';
const require=createRequire(import.meta.url);
const {siteSettings}=require('../site-settings.cjs');
const {mode}=siteSettings(process.env.MELODEE_WEBSITE_MODE);
const problems=[];

const content=readJson(path.join(site,'content-manifest.json'));
if(content.schema!==1) throw Error('Invalid content manifest');
const paths=[...content.distributionDocs,...content.siteDocs];
if(paths.length!==new Set(paths).size) throw Error('Duplicate published docs');
for(const doc of paths){
 if(!/^(?:site\/)?[a-z0-9-]+\.md$/.test(doc)) throw Error(`Unsafe or unsupported doc path: ${doc}`);
 requireFile(path.join(repo,'docs',doc));
}
// The sidebar and publication list must match. Explicitly reviewed list, no silent design publication.
const sidebar=require('../sidebars.js').productSidebar.flatMap(c=>c.items).map(x=>x+'.md');
if([...sidebar].sort().join('\n')!==[...paths].sort().join('\n')) throw Error('Sidebar and content manifest differ.');
// Require all current top-level guides and docs/site Markdown to be listed, so new public docs cannot vanish.
const actual=[...fs.readdirSync(path.join(repo,'docs')).filter(x=>x.endsWith('.md')),...fs.readdirSync(path.join(repo,'docs/site')).filter(x=>x.endsWith('.md')||x.endsWith('.mdx')).map(x=>'site/'+x)];
if(actual.sort().join('\n')!==paths.slice().sort().join('\n')) throw Error('Published docs inventory changed. Review content-manifest.json and sidebars.js.');

const components=validateComponents({siteDir:site});
problems.push(...components.problems);

const lock=readJson(path.join(repo,'versions.lock.json'));
const version=fs.readFileSync(path.join(repo,'VERSION'),'utf8').trim();
const state=releaseState(lock,version);
const redirects=readJson(path.join(site,'legacy/redirects.json'));
const legacyArchiveReady=validateRedirects(redirects);
const archiveExists=fs.existsSync(path.join(site,'static/legacy/archive'));
let legacyArchive={ready:false,sourceCommit:null,entries:0,redirects:0,exceptions:0,files:0};
if(legacyArchiveReady) requireFile(path.join(site,'static/legacy/archive/index.html'));
if(legacyArchiveReady){
 const inventory=validateLegacyInventory({siteDir:site});
 problems.push(...inventory.problems);
 legacyArchive={ready:true,sourceCommit:inventory.sourceCommit,entries:inventory.entries,redirects:inventory.redirects,exceptions:inventory.exceptions,files:inventory.files};
} else if(archiveExists){
 problems.push('legacy archive content exists while the URL map is not reviewed');
}
if(mode==='canonical'&&!legacyArchiveReady) throw Error('Canonical site blocked: legacy archive and URL map must be reviewed before domain cutover. See CUTOVER.md.');

const artifact=path.join(site,'static/reference/openapi.json');
const pin=readJson(path.join(site,'reference/api-pin.json'));
const apiReference=apiState(pin,fs.existsSync(artifact)?fs.readFileSync(artifact):null);
let openapiReference={schema:1,status:'not-imported',operations:[]};
if(apiReference.status==='imported'){
 openapiReference=buildOpenApiReference(pin,fs.readFileSync(artifact));
}

const social=fs.readFileSync(path.join(site,'static/img/social-preview.png'));
const repoSocial=fs.readFileSync(path.join(repo,'graphics/social/melodee-1280x640.png'));
if(social.length>=1_000_000||sha256(social)!==sha256(repoSocial)||social.readUInt32BE(16)!==1280||social.readUInt32BE(20)!==640) throw Error('Social preview size, dimensions or copy mismatch.');
const official=fs.readFileSync(path.join(site,'static/img/melodee-badge-original.webp'));
const branding=readJson(path.join(site,'branding.json'));
if(sha256(official)!==branding.originalSha256) throw Error('Official badge changed: owner-approved brand update and provenance required.');

function requireIdentical(relative,sourceRelative,label){
 const target=fs.readFileSync(path.join(site,relative));
 const source=fs.readFileSync(path.join(repo,sourceRelative));
 if(sha256(target)!==sha256(source)) problems.push(`${label} must be the exact official brand asset (${sourceRelative})`);
}
function pngSize(relative){
 const bytes=fs.readFileSync(path.join(site,relative));
 if(bytes.readUInt32BE(0)!==0x89504e47) throw Error(`${relative} is not a PNG`);
 return [bytes.readUInt32BE(16),bytes.readUInt32BE(20)];
}
requireIdentical('static/img/favicon.ico','graphics/icons/icon.ico','favicon.ico');
requireIdentical('static/img/favicon-32x32.png','graphics/icons/32x32.png','favicon-32x32.png');
requireIdentical('static/img/favicon-128x128.png','graphics/icons/128x128.png','favicon-128x128.png');
if(pngSize('static/img/apple-touch-icon-180x180.png').join('x')!=='180x180') problems.push('apple-touch-icon-180x180.png must be 180x180');

if(problems.length) throw Error(problems.join('\n'));

writeJson(path.join(site,'src/generated/openapi-reference.json'),openapiReference);
writeJson(path.join(site,'src/generated/release-state.json'),{...state,legacyArchiveReady,legacyArchive,apiReference,openapi:openapiReference.status==='imported'?{operationCount:openapiReference.operationCount,pathCount:openapiReference.pathCount}:null});
console.log(`Website input check passed (${paths.length} docs; ${components.docs} imported component docs; ${version}; ${mode}; legacy archive ${legacyArchiveReady?`reviewed (${legacyArchive.files} files, ${legacyArchive.redirects} redirects)`:'pending'}; API ${apiReference.status}${apiReference.status==='imported'?` ${apiReference.contractVersion} (${openapiReference.operationCount} operations)`:''}).`);
