import React from 'react';
import Layout from '@theme/Layout';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import state from '../generated/release-state.json';

const cards = [
  ['Install & operate','Understand the single-host deployment, storage and recovery workflow.','/docs/installation/','Installation guide'],
  ['A canonical catalog','Artists, Releases and Tracks with identity and listener state managed by the server.','/docs/site/concepts/','Core concepts'],
  ['Listen your way','Native and compatible clients, with real-device qualification tracked separately.','/docs/site/clients/','Client ecosystem'],
  ['Automate with the CLI','A bundled on-demand command line, scoped credentials and server-owned MQL.','/docs/cli/','CLI guide'],
  ['Build with Melodee','Native API contracts, component boundaries and interoperability.','/docs/site/api/','Developer resources'],
  ['Coming from .NET?','Keep the original installation intact while evaluating the Rust distribution.','/legacy/','Legacy edition'],
];
export default function Home() {
  const logo = useBaseUrl('img/melodee-badge.webp');
  return <Layout title="Self-hosted music management" description="Melodee is an open-source self-hosted music management and streaming system.">
    <main>
      <section className="melodee-hero"><div className="melodee-shell melodee-hero-grid">
        <div><p className="melodee-kicker">Open source · Self-hosted · Rust architecture</p>
          <h1>Your music.<br/>Your library.<br/>Your rules.</h1>
          <p className="melodee-lede">Melodee brings music management, curation and streaming together in a self-hosted system built around a canonical music catalog.</p>
          <div className="melodee-actions"><Link className="button button--primary button--lg" to="/docs/site/intro/">Explore the documentation</Link><Link className="button button--secondary button--outline button--lg" to="/releases/">Release status</Link></div>
          <p className="melodee-status">Distribution {state.version} · Manifest status: {state.status}. See release status before installing.</p>
        </div><img className="melodee-mark" src={logo} alt="Official Melodee Spectrum circular badge" width="512" height="512"/>
      </div></section>
      <section className="melodee-section"><div className="melodee-shell"><div className="melodee-spectrum" aria-hidden="true"/><h2>Explore Melodee</h2><div className="melodee-grid">
        {cards.map(([title,description,to,label])=><article className="melodee-card" key={to}><h3>{title}</h3><p>{description}</p><Link to={to}>{label} →</Link></article>)}
      </div><div className="melodee-callout"><strong>A new architecture, not an in-place upgrade.</strong> The original C# project remains available as <a href="https://github.com/melodee-project/melodee-net">melodee-net</a>. Read the <Link to="/docs/legacy-migration/">transition guidance</Link> before making changes to an existing library.</div></div></section>
    </main>
  </Layout>;
}
