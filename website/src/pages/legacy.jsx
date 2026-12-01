import React from 'react';
import Layout from '@theme/Layout';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import state from '../generated/release-state.json';
export default function Legacy() {
 const archive = useBaseUrl('legacy/archive/');
 return <Layout title="Legacy Melodee .NET" description="Original C# edition and transition resources."><main className="melodee-shell melodee-page"><div className="melodee-spectrum" aria-hidden="true"/><h1>Legacy Melodee .NET</h1><p className="melodee-lede">The original C# implementation has moved to the <code>melodee-net</code> repository. Existing deployments are separate from the Rust rewrite.</p>
 <div className="melodee-callout"><strong>No direct in-place upgrade.</strong> Keep your original database, media and backups safe. Evaluate the new distribution with isolated storage.</div>
 <ul><li><a href="https://github.com/melodee-project/melodee-net">Original source repository</a></li><li><a href="https://github.com/melodee-project/melodee-net/releases">Original releases</a></li><li><a href="https://github.com/melodee-project/melodee-net/tree/main/docs">Original documentation source</a></li><li><Link to="/docs/legacy-migration/">Transition and migration guidance</Link></li>{state.legacyArchiveReady&&<li><a href={archive}>Archived legacy documentation website</a></li>}</ul>
 {!state.legacyArchiveReady&&<p>The legacy website archive is not yet mirrored into this preview. The existing site must remain live until archive coverage and redirects have been verified.</p>}</main></Layout>;
}
