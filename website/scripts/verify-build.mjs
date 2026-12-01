import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site,readJson,requireFile,routeFile,validateRedirects} from './lib.mjs';
const require=createRequire(import.meta.url);
const {mode,baseUrl}=require('../site-settings.cjs').siteSettings(process.env.MELODEE_WEBSITE_MODE);
const build=path.join(site,'build');
const manifest=readJson(path.join(site,'content-manifest.json'));
const routes=['/','/legacy/','/releases/','/api-reference/','/blog/',...manifest.distributionDocs.concat(manifest.siteDocs).map(x=>'/docs/'+x.replace(/\.mdx?$/,'')+'/')];
for(const route of routes) requireFile(path.join(build,routeFile(route)));
for(const asset of ['img/melodee-badge.webp','img/social-preview.png','img/favicon.ico'])requireFile(path.join(build,asset));
const home=fs.readFileSync(path.join(build,'index.html'),'utf8');
if(!home.includes(`${baseUrl}img/melodee-badge.webp`)) throw Error('Homepage logo does not use correct deployment base path.');
const data=readJson(path.join(site,'legacy/redirects.json'));
if(validateRedirects(data)){
 requireFile(path.join(build,'legacy/archive/index.html'));
 for(const {from,to} of data.entries){
  const source=path.join(build,routeFile(from));const dest=path.join(build,routeFile(to));
  requireFile(dest);
  if(fs.existsSync(source)) throw Error(`Redirect would overwrite existing site content: ${from}`);
  const target=baseUrl+to.slice(1);
  fs.mkdirSync(path.dirname(source),{recursive:true});
  fs.writeFileSync(source,`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="robots" content="noindex"><meta http-equiv="refresh" content="0; url=${target}"><title>Documentation moved</title></head><body><p>This documentation has moved to <a href="${target}">${target}</a>.</p></body></html>\n`);
 }
}
if(mode==='canonical'&&!validateRedirects(data)) throw Error('Refusing canonical build without reviewed legacy archive.');
fs.writeFileSync(path.join(build,'.nojekyll'),'');
console.log(`Website output check passed: ${routes.length} required routes, brand assets and reviewed redirects (${mode}).`);
