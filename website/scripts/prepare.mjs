import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site,repo,readJson,requireFile,writeJson,releaseState,validateRedirects,apiState,sha256} from './lib.mjs';
const require=createRequire(import.meta.url);
const {siteSettings}=require('../site-settings.cjs');
const {mode}=siteSettings(process.env.MELODEE_WEBSITE_MODE);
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
const lock=readJson(path.join(repo,'versions.lock.json'));
const version=fs.readFileSync(path.join(repo,'VERSION'),'utf8').trim();
const state=releaseState(lock,version);
const redirects=readJson(path.join(site,'legacy/redirects.json'));
const legacyArchiveReady=validateRedirects(redirects);
if(legacyArchiveReady) requireFile(path.join(site,'static/legacy/archive/index.html'));
if(mode==='canonical'&&!legacyArchiveReady) throw Error('Canonical site blocked: legacy archive and URL map must be reviewed before domain cutover. See CUTOVER.md.');
const artifact=path.join(site,'static/reference/openapi.json');
const pin=readJson(path.join(site,'reference/api-pin.json'));
const apiReference=apiState(pin,fs.existsSync(artifact)?fs.readFileSync(artifact):null);
const social=fs.readFileSync(path.join(site,'static/img/social-preview.png'));
const repoSocial=fs.readFileSync(path.join(repo,'graphics/social/melodee-1280x640.png'));
if(social.length>=1_000_000||sha256(social)!==sha256(repoSocial)||social.readUInt32BE(16)!==1280||social.readUInt32BE(20)!==640) throw Error('Social preview size, dimensions or copy mismatch.');
const official=fs.readFileSync(path.join(site,'static/img/melodee-badge-original.webp'));
const branding=readJson(path.join(site,'branding.json'));
if(sha256(official)!==branding.originalSha256) throw Error('Official badge changed: owner-approved brand update and provenance required.');
writeJson(path.join(site,'src/generated/release-state.json'),{...state,legacyArchiveReady,apiReference});
console.log(`Website input check passed (${paths.length} docs; ${version}; ${mode}; legacy archive ${legacyArchiveReady?'reviewed':'pending'}; API ${apiReference.status}).`);
