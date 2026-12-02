import React from 'react';
import Layout from '@theme/Layout';
import Link from '@docusaurus/Link';
import state from '../generated/release-state.json';
export default function Releases() {
 return <Layout title="Releases" description="Distribution version, component source versions and immutable image pin status."><main className="melodee-shell melodee-page"><div className="melodee-spectrum" aria-hidden="true"/><h1>Releases &amp; availability</h1>
 <div className="melodee-callout"><strong>Distribution {state.version}</strong><p>Manifest status: <code>{state.status}</code>. Source versions and image pins are not proof of a published, supported or production-qualified release. Read the installation guide and release evidence before using any candidate.</p></div>
 <h2>Component manifest</h2><p>Generated at build time from the distribution's committed <code>versions.lock.json</code> and <code>VERSION</code>.</p>
 <table><thead><tr><th>Component</th><th>Source version</th><th>Image pin</th></tr></thead><tbody>{state.components.map(c=><tr key={c.name}><td>{c.name}</td><td><code>{c.version}</code></td><td>{c.pinned?'Digest declared':'Not pinned'}</td></tr>)}</tbody></table>
 <p>Target platform declarations: {state.platforms.join(', ')}. These are not verified platform availability claims.</p>
 <div className="melodee-actions"><a className="button button--primary" href="https://github.com/melodee-project/melodee/releases">Distribution releases</a><Link className="button button--secondary button--outline" to="/docs/site/release-policy/">Release policy</Link></div>
 <p>Component repositories release independently. Install only combinations qualified by the distribution; do not substitute arbitrary component tags.</p></main></Layout>;
}
