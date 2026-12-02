import React, {useMemo, useState} from 'react';
import Layout from '@theme/Layout';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import reference from '../generated/openapi-reference.json';

function Method({method}) {
  return <span className={`api-method api-method--${method.toLowerCase()}`}>{method}</span>;
}

function Schema({value}) {
  return value ? <code>{value}</code> : <span className="api-muted">unspecified</span>;
}

function Operation({operation}) {
  return <article className="api-operation" id={operation.anchor} data-openapi-operation={operation.operationId}>
    <header className="api-operation__header">
      <Method method={operation.method}/>
      <code className="api-operation__path">{operation.path}</code>
      {operation.deprecated && <span className="api-badge api-badge--warning">deprecated</span>}
    </header>
    <h4 className="api-operation__id"><code>{operation.operationId}</code></h4>
    {operation.summary && <p className="api-operation__summary">{operation.summary}</p>}
    {operation.description && <p className="api-operation__description">{operation.description}</p>}
    {operation.security && <p className="api-meta"><strong>Security:</strong> <code>{operation.security}</code></p>}
    {operation.parameters.length > 0 && <>
      <h5>Parameters</h5>
      <div className="api-table-wrap"><table className="api-table">
        <thead><tr><th>Name</th><th>In</th><th>Required</th><th>Type</th><th>Description</th></tr></thead>
        <tbody>{operation.parameters.map(parameter => <tr key={`${parameter.in}:${parameter.name}`}>
          <td><code>{parameter.name}</code></td><td>{parameter.in}</td><td>{parameter.required ? 'yes' : 'no'}</td>
          <td><Schema value={`${parameter.type}${parameter.format ? ` (${parameter.format})` : ''}`}/></td>
          <td>{parameter.description ?? ''}</td>
        </tr>)}</tbody>
      </table></div>
    </>}
    {operation.requestBody && <>
      <h5>Request body {operation.requestBody.required ? '(required)' : '(optional)'}</h5>
      {operation.requestBody.description && <p>{operation.requestBody.description}</p>}
      <p className="api-meta"><strong>Content types:</strong> {operation.requestBody.contentTypes.length ? operation.requestBody.contentTypes.map(type => <code key={type}>{type}</code>) : <span className="api-muted">none declared</span>}</p>
      <p className="api-meta"><strong>Schema:</strong> {operation.requestBody.schemas.length ? operation.requestBody.schemas.map(schema => <span key={schema.contentType}><code>{schema.schema}</code> </span>) : <span className="api-muted">none declared</span>}</p>
    </>}
    <h5>Responses</h5>
    <div className="api-table-wrap"><table className="api-table">
      <thead><tr><th>Status</th><th>Description</th><th>Content types</th></tr></thead>
      <tbody>{operation.responses.map(response => <tr key={response.status}>
        <td><code>{response.status}</code></td><td>{response.description ?? ''}</td>
        <td>{response.contentTypes.length ? response.contentTypes.map(type => <code key={type}>{type}</code>) : <span className="api-muted">none</span>}</td>
      </tr>)}</tbody>
    </table></div>
  </article>;
}

export default function ApiReference() {
  const href = useBaseUrl('reference/openapi.json');
  const [query, setQuery] = useState('');
  const operations = reference.operations ?? [];
  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return operations;
    return operations.filter(operation => [operation.method, operation.path, operation.operationId, operation.tag, operation.summary ?? '']
      .some(value => String(value).toLowerCase().includes(needle)));
  }, [operations, query]);
  const grouped = useMemo(() => {
    const groups = new Map();
    for (const operation of filtered) {
      if (!groups.has(operation.tag)) groups.set(operation.tag, []);
      groups.get(operation.tag).push(operation);
    }
    return [...groups.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [filtered]);

  return <Layout title="Native API reference" description="Pinned static OpenAPI reference for the Melodee native API.">
    <main className="melodee-shell melodee-page api-reference">
      <div className="melodee-spectrum" aria-hidden="true"/>
      <h1>Native API reference</h1>
      {reference.status === 'imported' ? <>
        <p className="melodee-lede">A static operation reference generated from the verified, pinned OpenAPI artifact. It makes no live API calls and requires no credentials.</p>
        <div className="melodee-callout"><strong>Contract {reference.version}</strong> · OpenAPI {reference.openapi} · {reference.operationCount} operations across {reference.pathCount} paths. Source <a href={`https://github.com/${reference.source.repository}/tree/main/${reference.source.sourcePath.split('/')[0]}`}>{reference.source.repository}</a> at <code>{reference.source.sourcePath}</code>. Artifact SHA-256 <code>{reference.source.sha256}</code>; no commit is pinned, the digest is the provenance.</div>
        <p>{reference.description}</p>
        <div className="melodee-actions">
          <a className="button button--primary" href={href} download>Download OpenAPI JSON</a>
          <Link className="button button--secondary button--outline" to="/docs/site/components/">Component status &amp; compatibility</Link>
        </div>

        {reference.securitySchemes.length > 0 && <>
          <h2>Security schemes</h2>
          <div className="api-table-wrap"><table className="api-table">
            <thead><tr><th>Name</th><th>Type</th><th>Scheme</th><th>Description</th></tr></thead>
            <tbody>{reference.securitySchemes.map(scheme => <tr key={scheme.name}>
              <td><code>{scheme.name}</code></td><td>{scheme.type ?? ''}</td><td>{scheme.scheme ?? ''}{scheme.bearerFormat ? ` (${scheme.bearerFormat})` : ''}</td><td>{scheme.description ?? ''}</td>
            </tr>)}</tbody>
          </table></div>
        </>}

        <h2>Operations</h2>
        <div className="api-filter">
          <label htmlFor="api-operation-filter">Filter operations</label>
          <input id="api-operation-filter" type="search" value={query} onChange={event => setQuery(event.target.value)} placeholder="Path, operation, tag or summary" autoComplete="off"/>
          <span aria-live="polite">{filtered.length} of {operations.length} operations</span>
        </div>
        {grouped.length === 0 ? <p>No operations match this filter.</p> : grouped.map(([tag, items]) => <section className="api-tag" key={tag}>
          <h3>{tag} <span className="api-count">{items.length}</span></h3>
          {items.map(operation => <Operation operation={operation} key={`${operation.method}-${operation.path}`}/>) }
        </section>)}
      </> : <div className="melodee-callout">A verified OpenAPI artifact has not been imported. Consult the <a href="https://github.com/melodee-project/melodee/tree/main/api">authoritative API source</a>; a development-branch file is not a release pin.</div>}
      <p className="api-meta">This reference reflects the imported artifact only. It is not a statement that the API or any client is published, supported or production-qualified.</p>
    </main>
  </Layout>;
}
