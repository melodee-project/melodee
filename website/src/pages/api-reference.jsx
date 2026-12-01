import React from 'react';
import Layout from '@theme/Layout';
import useBaseUrl from '@docusaurus/useBaseUrl';
import state from '../generated/release-state.json';
export default function ApiReference(){
 const href=useBaseUrl('reference/openapi.json'); const api=state.apiReference;
 return <Layout title="API artifact inventory"><main className="melodee-shell melodee-page"><h1>Native API reference</h1><p>The API contract belongs to the API repository. This site publishes a static, pinned copy only after provenance is verified.</p>
 {api.status==='imported'?<><dl><dt>Contract version</dt><dd>{api.contractVersion}</dd><dt>Source commit</dt><dd><code>{api.sourceCommit}</code></dd><dt>SHA-256</dt><dd style={{overflowWrap:'anywhere'}}><code>{api.sha256}</code></dd></dl><a className="button button--primary" href={href} download>OpenAPI JSON</a></>:<div className="melodee-callout">A pinned OpenAPI artifact has not yet been imported. Consult the <a href="https://github.com/melodee-project/melodee-api">authoritative API repository</a>. Development branch files are not release pins.</div>}
 <p>No live request console or external API service is connected to this documentation.</p></main></Layout>;
}
