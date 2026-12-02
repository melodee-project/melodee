import React from 'react';
import Layout from '@theme/Layout';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import CodeBlock from '@theme/CodeBlock';
import state from '../generated/release-state.json';

export default function Legacy() {
  const archive = useBaseUrl('legacy/archive/');
  const archiveDocs = useBaseUrl('legacy/archive/docs/');
  const historical = useBaseUrl('legacy/archive/docs/historical-versions/');
  const archivedInstalling = useBaseUrl('legacy/archive/installing/');
  const archiveReady = Boolean(state.legacyArchiveReady);
  const meta = state.legacyArchive ?? {};
  return <Layout title="Legacy Melodee .NET" description="Archived documentation for the original C#/.NET Melodee and transition resources.">
    <main className="melodee-shell melodee-page">
      <div className="melodee-spectrum" aria-hidden="true"/>
      <h1>Legacy Melodee .NET</h1>
      <p className="melodee-lede">The original C# implementation is the separate <code>melodee-net</code> project. Its documentation, releases and source remain available, but they describe a different product line from the Rust-based distribution on this site.</p>
      <div className="melodee-callout"><strong>No direct in-place upgrade.</strong> Keep the original database, media and backups intact and isolated. Do not point the new distribution at a legacy database or Storage Volume; evaluate it with separate storage and a separate Compose namespace.</div>

      <h2>Original source and releases</h2>
      <ul>
        <li><a href="https://github.com/melodee-project/melodee-net">Original source repository</a></li>
        <li><a href="https://github.com/melodee-project/melodee-net/releases">Original GitHub releases</a> — historical tags include 1.7.6, 1.8.0, 2.0.0, 2.0.1, 2.1.0, 2.1.4 and 2.2.0.</li>
        <li><a href="https://github.com/melodee-project/melodee-net/tree/main/docs">Original Jekyll documentation source</a></li>
        <li><Link to="/docs/legacy-migration/">Transition guidance for existing deployments</Link></li>
      </ul>

      <h2>Archived documentation website</h2>
      {archiveReady ? <>
        <p>The reviewed static archive preserves the original Jekyll website from <code>melodee-net</code> commit <code>{meta.sourceCommit}</code>. It contains {meta.files} files and is served under <code>/legacy/archive/</code>. The archive keeps the original .NET branding and historical release notes; it is not a new Rust guide.</p>
        <ul>
          <li><a href={archive}>Archived legacy documentation home</a></li>
          <li><a href={archiveDocs}>Archived documentation index</a></li>
          <li><a href={historical}>Historical .NET versions and consolidated release information</a></li>
          <li><a href={archivedInstalling}>Archived .NET installation instructions</a> — clearly marked as legacy-only; they do not install the new distribution.</li>
        </ul>
        <p>{meta.redirects} historical HTML URLs redirect to the archive. Collisions with new routes, unreachable historical URLs and other exceptions are documented in the reviewed URL inventory. Old assets keep their original paths where they do not collide with the new site.</p>
      </> : <p>The legacy archive is not present in this build, so canonical publication is blocked. The original site must remain live until archive coverage and redirects are reviewed.</p>}

      <h2>Repository identity warning</h2>
      <p>The name <code>melodee-project/melodee</code> was reused for this distribution. An old checkout may therefore resolve to the new repository. Verify the remote before changing anything:</p>
      <CodeBlock language="bash">{`# Run ONLY inside an existing legacy C# checkout after verifying git remote -v.
git remote set-url origin https://github.com/melodee-project/melodee-net.git`}</CodeBlock>
      <p>Old GHCR packages under <code>ghcr.io/melodee-project/melodee</code> belong to the historical package namespace. This distribution does not publish a new application image there; do not overwrite or retag those packages.</p>
    </main>
  </Layout>;
}
