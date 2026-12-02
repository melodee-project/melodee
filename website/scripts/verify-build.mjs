import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {site,readJson,requireFile,routeFile,routePath,validateRedirects} from './lib.mjs';
const require=createRequire(import.meta.url);
const {mode,url,baseUrl}=require('../site-settings.cjs').siteSettings(process.env.MELODEE_WEBSITE_MODE);
const build=path.join(site,'build');
const manifest=readJson(path.join(site,'content-manifest.json'));
const routes=['/','/legacy/','/releases/','/api-reference/','/blog/','/components/melodee-api/',...manifest.distributionDocs.concat(manifest.siteDocs).map(x=>'/docs/'+x.replace(/\.mdx?$/,'')+'/')];
for(const route of routes) requireFile(path.join(build,routeFile(route)));
for(const asset of ['img/melodee-badge.webp','img/social-preview.png','img/favicon.ico','img/favicon-32x32.png','img/favicon-128x128.png','img/apple-touch-icon-180x180.png','reference/openapi.json'])requireFile(path.join(build,asset));

function buildFileForRoute(route){
 routePath(route);
 if(route.endsWith('/')||!path.posix.extname(route)) return path.join(build,routeFile(route));
 return path.join(build,route.replace(/^\//,''));
}

const home=fs.readFileSync(path.join(build,'index.html'),'utf8');
if(!home.includes(`${baseUrl}img/melodee-badge.webp`)) throw Error('Homepage logo does not use correct deployment base path.');
for(const icon of ['favicon-32x32.png','favicon-128x128.png','apple-touch-icon-180x180.png']) if(!home.includes(`${baseUrl}img/${icon}`)) throw Error(`Homepage is missing the official ${icon} head link.`);
const expectedOg=`${url}${baseUrl}img/social-preview.png`;
if(!home.includes(`property="og:image" content="${expectedOg}"`)) throw Error(`Homepage social preview metadata does not use ${expectedOg}`);
if(!/property="og:title"/.test(home)||!/property="og:description"/.test(home)||!/name="twitter:card"/.test(home)) throw Error('Homepage is missing required social preview metadata.');
const noindex=/name="robots" content="noindex/i.test(home);
if(mode==='canonical'&&noindex) throw Error('Canonical build is marked noindex.');
if(mode!=='canonical'&&!noindex) throw Error('Non-canonical build must be marked noindex.');

const data=readJson(path.join(site,'legacy/redirects.json'));
const inventory=readJson(path.join(site,'legacy/url-inventory.json'));
const ready=validateRedirects(data);
if(ready){
 requireFile(path.join(build,'legacy/archive/index.html'));
 const archiveIndex=fs.readFileSync(path.join(build,'legacy/archive/index.html'),'utf8');
 if(!archiveIndex.includes('data-melodee-legacy-archive="1"')||!archiveIndex.includes('Archived documentation')) throw Error('Legacy archive index is missing the reviewed legacy notice.');
 const installing=fs.readFileSync(path.join(build,'legacy/archive/installing/index.html'),'utf8');
 if(!installing.includes('Archived .NET installation instructions')) throw Error('Archived installation page is missing the legacy-only warning.');
 for(const {from,to} of data.entries){
  if(!to.startsWith('/legacy/archive/')) throw Error(`Historical implementation documentation must map to the legacy archive: ${from} -> ${to}`);
  const source=buildFileForRoute(from);const dest=buildFileForRoute(to);
  requireFile(dest);
  if(fs.existsSync(source)) throw Error(`Redirect would overwrite existing site content: ${from}`);
  const target=baseUrl+to.slice(1);
  fs.mkdirSync(path.dirname(source),{recursive:true});
  fs.writeFileSync(source,`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="robots" content="noindex"><link rel="canonical" href="${target}"><meta http-equiv="refresh" content="0; url=${target}"><title>Documentation moved</title></head><body><p>This documentation has moved to <a href="${target}">${target}</a>.</p></body></html>\n`);
 }
 for(const entry of inventory.entries.filter(item=>item.action==='copy')){
  if(!entry.to.startsWith('/legacy/archive/')) throw Error(`Copied historical asset must come from the legacy archive: ${entry.from}`);
  const source=buildFileForRoute(entry.from);const dest=buildFileForRoute(entry.to);
  requireFile(dest);
  if(fs.existsSync(source)) throw Error(`Copy would overwrite existing site content: ${entry.from}`);
  fs.mkdirSync(path.dirname(source),{recursive:true});
  fs.copyFileSync(dest,source);
 }
}
if(mode==='canonical'&&!ready) throw Error('Refusing canonical build without reviewed legacy archive.');

if(mode==='canonical'){
 requireFile(path.join(build,'sitemap.xml'));
 const sitemap=fs.readFileSync(path.join(build,'sitemap.xml'),'utf8');
 const locations=[...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map(match=>match[1]);
 if(!locations.length) throw Error('Canonical sitemap has no URLs.');
 if(!locations.some(location=>location.startsWith(`${url}${baseUrl}docs/`))) throw Error('Canonical sitemap does not include documentation routes.');
 if(locations.some(location=>location.includes('/legacy/archive/'))) throw Error('Canonical sitemap must not index the legacy archive.');
 if(locations.some(location=>/localhost|127\.0\.0\.1|github\.io/.test(location))) throw Error('Canonical sitemap contains a non-canonical host.');
 fs.writeFileSync(path.join(build,'robots.txt'),'User-agent: *\nAllow: /\nDisallow: /legacy/archive/\nSitemap: https://melodee.org/sitemap.xml\n');
}else{
 fs.writeFileSync(path.join(build,'robots.txt'),'User-agent: *\nDisallow: /\n');
}
fs.writeFileSync(path.join(build,'.nojekyll'),'');
console.log(`Website output check passed: ${routes.length} required routes, brand assets, social/favicon metadata, reviewed redirects (${mode}; ${ready?`${data.entries.length} redirects, ${inventory.entries.filter(item=>item.action==='copy').length} preserved assets`:'legacy archive pending'}).`);
