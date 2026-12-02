import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
export const site = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const repo = path.dirname(site);
export const readJson = p => JSON.parse(fs.readFileSync(p,'utf8'));
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
export function requireFile(p) {if(!fs.statSync(p,{throwIfNoEntry:false})?.isFile()) throw Error(`Missing required file: ${p}`);}
export function writeJson(p,value) {fs.mkdirSync(path.dirname(p),{recursive:true});fs.writeFileSync(p,JSON.stringify(value,null,2)+'\n');}
export function releaseState(lock,version){
 if(lock.schema!==1||lock.distribution_version!==version||!version||typeof lock.status!=='string'||!Array.isArray(lock.platforms)||!lock.components) throw Error('VERSION / versions.lock.json schema or version mismatch; update generator deliberately if manifest changes.');
 const names=['api','admin-ui','auth-ui','cli','postgres','proxy'];
 if(Object.keys(lock.components).length!==names.length) throw Error('Component inventory changed; update website and tests explicitly.');
 const components=names.map(name=>{
  const c=lock.components[name];
  if(!c||typeof c.source_version!=='string'||!c.source_version||!(c.image===null||typeof c.image==='string')) throw Error(`Invalid component: ${name}`);
  const pinned=c.image!==null&&/@sha256:[0-9a-f]{64}$/.test(c.image);
  if(c.image!==null&&!pinned) throw Error(`Non-immutable image reference: ${name}`);
  return {name,version:c.source_version,pinned};
 });
 return {version,status:lock.status,platforms:lock.platforms,components};
}
// Only safe, literal site paths; do not permit external, protocol-relative, encoded or traversal targets.
export function routePath(s){
 if(typeof s!=='string'||!/^\/(?:[A-Za-z0-9._~-]+\/)*[A-Za-z0-9._~-]*$/.test(s)||s.split('/').some(x=>x==='.'||x==='..')||s.includes('//')) throw Error(`Unsafe route: ${s}`);
 return s;
}
export function routeFile(p){
 routePath(p);
 return p.endsWith('.html') ? p.slice(1) : p.replace(/^\/|\/$/g,'')+(p==='/'?'':'/')+'index.html';
}
export function validateRedirects(data){
 if(data.schema!==1||!['pending','reviewed'].includes(data.status)||!Array.isArray(data.entries)||typeof data.inventoryReviewed!=='boolean') throw Error('Invalid legacy redirects manifest.');
 const seen=new Set();
 for(const e of data.entries){
  routePath(e.from);routePath(e.to);
  const from=routeFile(e.from),to=routeFile(e.to);
  if(e.from==='/'||from===to||seen.has(from)||e.from.startsWith('/legacy/')) throw Error(`Invalid/duplicate redirect source: ${e.from}`);
  seen.add(from);
 }
 for(const e of data.entries) if(seen.has(routeFile(e.to))) throw Error(`Redirect chain is forbidden: ${e.from}`);
 const ready=data.status==='reviewed'&&data.inventoryReviewed===true&&/^[a-f0-9]{40}$/.test(data.legacySourceCommit??'')&&data.entries.length>0;
 if(data.status==='reviewed'&&!ready) throw Error('Reviewed legacy manifest requires exact commit, reviewed inventory and nonempty map.');
 return ready;
}
export function apiState(pin,artifact){
 if(pin.schema!==1||pin.repository!=='melodee-project/melodee'||pin.sourcePath!=='api/openapi/v1/openapi.json'||pin.artifactPath!=='openapi/v1/openapi.json'||!['not-imported','imported'].includes(pin.status)) throw Error('Invalid API provenance record.');
 if(pin.status==='not-imported'){
  if(artifact!==null||[pin.sha256,pin.contractVersion,pin.operationCount,pin.pathCount].some(x=>x!==null)) throw Error('Unpinned API artifact/provenance is not permitted.');
  return pin;
 }
 if(!artifact||! /^[0-9a-f]{64}$/.test(pin.sha256??'')||sha256(artifact)!==pin.sha256) throw Error('API artifact provenance/digest mismatch.');
 const parsed=JSON.parse(artifact.toString('utf8'));
 if(!parsed.openapi?.startsWith('3.')||!parsed.paths||parsed.info?.version!==pin.contractVersion) throw Error('Imported OpenAPI version/schema mismatch.');
 const methods=['get','post','put','patch','delete','options','head','trace'];
 const operations=Object.values(parsed.paths).reduce((count,item)=>count+methods.filter(method=>item&&typeof item[method]==='object').length,0);
 if(!Number.isInteger(pin.operationCount)||pin.operationCount<1||pin.operationCount!==operations||pin.pathCount!==Object.keys(parsed.paths).length) throw Error('Imported OpenAPI operation/path count mismatch.');
 return pin;
}
