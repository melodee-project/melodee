const METHODS = ['get', 'post', 'put', 'patch', 'delete', 'options', 'head', 'trace'];

function truncate(value, limit) {
  if (typeof value !== 'string') return null;
  const text = value.replace(/\s+/g, ' ').trim();
  return text.length > limit ? `${text.slice(0, limit - 1)}…` : text;
}

function schemaName(schema) {
  if (!schema || typeof schema !== 'object') return 'unspecified';
  if (schema.$ref) return String(schema.$ref).split('/').pop();
  if (schema.type) return Array.isArray(schema.type) ? schema.type.join('|') : String(schema.type);
  for (const key of ['oneOf', 'anyOf', 'allOf']) {
    if (Array.isArray(schema[key])) return schema[key].map(schemaName).join(key === 'allOf' ? ' & ' : ' | ');
  }
  if (schema.enum) return 'enum';
  if (schema.items) return `array<${schemaName(schema.items)}>`;
  return 'object';
}

function schemaFormat(schema) {
  if (!schema || typeof schema !== 'object') return null;
  if (schema.format) return String(schema.format);
  if (schema.items) return schemaFormat(schema.items);
  return null;
}

function securitySchemes(spec) {
  return Object.entries(spec.components?.securitySchemes ?? {}).map(([name, scheme]) => ({
    name,
    type: scheme.type ?? null,
    scheme: scheme.scheme ?? null,
    bearerFormat: scheme.bearerFormat ?? null,
    description: truncate(scheme.description, 500),
  })).sort((a, b) => a.name.localeCompare(b.name));
}

function operationTag(operation, pathName) {
  if (Array.isArray(operation.tags) && operation.tags.length) return operation.tags[0];
  if (pathName.startsWith('/api/v1/admin')) return 'admin';
  if (pathName.startsWith('/api/v1/auth')) return 'auth';
  if (pathName.startsWith('/api/v1')) return 'catalog';
  if (pathName.startsWith('/rest')) return 'opensubsonic';
  if (/^\/(?:System|Users|Items|UserViews|Artists|Audio|Playlists|Search|Sessions|Branding|QuickConnect)/.test(pathName)) return 'jellyfin';
  return 'root';
}

function parametersFor(pathItem, operation) {
  const combined = [...(pathItem.parameters ?? []), ...(operation.parameters ?? [])];
  const byKey = new Map();
  for (const parameter of combined) {
    if (!parameter || typeof parameter !== 'object') continue;
    const key = `${parameter.in}:${parameter.name}`;
    byKey.set(key, {
      name: parameter.name ?? '(unnamed)',
      in: parameter.in ?? 'unknown',
      required: Boolean(parameter.required),
      deprecated: Boolean(parameter.deprecated),
      type: schemaName(parameter.schema),
      format: schemaFormat(parameter.schema),
      description: truncate(parameter.description, 320),
    });
  }
  return [...byKey.values()];
}

function requestBodyFor(operation) {
  const body = operation.requestBody;
  if (!body) return null;
  const content = body.content ?? {};
  return {
    required: Boolean(body.required),
    description: truncate(body.description, 320),
    contentTypes: Object.keys(content).sort(),
    schemas: Object.entries(content).map(([contentType, media]) => ({contentType, schema: schemaName(media.schema)})),
  };
}

function responsesFor(operation) {
  return Object.entries(operation.responses ?? {}).map(([status, response]) => ({
    status,
    description: truncate(response?.description, 320),
    contentTypes: Object.keys(response?.content ?? {}).sort(),
  })).sort((a, b) => a.status.localeCompare(b.status));
}

function anchorFor(operationId, used) {
  const base = `operation-${String(operationId).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`;
  let anchor = base;
  let suffix = 2;
  while (used.has(anchor)) anchor = `${base}-${suffix++}`;
  used.add(anchor);
  return anchor;
}

/**
 * Normalise the pinned OpenAPI document into a static, presentation-only
 * reference. No network calls, no live API console and no hand-edited JSON.
 */
export function buildOpenApiReference(pin, artifactBytes) {
  if (!artifactBytes) throw new Error('Cannot build the OpenAPI reference without the pinned artifact');
  const spec = JSON.parse(artifactBytes.toString('utf8'));
  if (!spec.openapi?.startsWith('3.') || !spec.paths || typeof spec.paths !== 'object') throw new Error('Pinned artifact is not an OpenAPI 3.x document with paths');
  if (spec.info?.version !== pin.contractVersion) throw new Error('Pinned OpenAPI info.version does not match the provenance record');
  const operations = [];
  const usedAnchors = new Set();
  const tagCounts = new Map();
  for (const pathName of Object.keys(spec.paths).sort()) {
    const pathItem = spec.paths[pathName];
    for (const method of METHODS) {
      const operation = pathItem?.[method];
      if (!operation || typeof operation !== 'object') continue;
      const tag = operationTag(operation, pathName);
      tagCounts.set(tag, (tagCounts.get(tag) ?? 0) + 1);
      const operationId = operation.operationId ?? `${method}-${pathName.replace(/[{}]/g, '').replace(/\//g, '-')}`;
      operations.push({
        method: method.toUpperCase(),
        path: pathName,
        operationId,
        anchor: anchorFor(operationId, usedAnchors),
        tag,
        summary: truncate(operation.summary, 500),
        description: truncate(operation.description, 900),
        deprecated: Boolean(operation.deprecated),
        security: Array.isArray(operation.security) ? operation.security.map(entry => Object.keys(entry).join('+')).join(', ') : null,
        parameters: parametersFor(pathItem, operation),
        requestBody: requestBodyFor(operation),
        responses: responsesFor(operation),
      });
    }
  }
  operations.sort((a, b) => a.tag.localeCompare(b.tag) || a.path.localeCompare(b.path) || a.method.localeCompare(b.method));
  if (!operations.length) throw new Error('Pinned OpenAPI artifact contains no operations');
  return {
    schema: 1,
    status: 'imported',
    title: spec.info?.title ?? 'Melodee API',
    version: spec.info?.version ?? pin.contractVersion,
    openapi: spec.openapi,
    description: truncate(spec.info?.description, 1200),
    license: spec.info?.license ?? null,
    source: {
      repository: pin.repository,
      sourcePath: pin.sourcePath,
      artifactPath: pin.artifactPath,
      sha256: pin.sha256,
    },
    servers: (spec.servers ?? []).map(server => ({url: server.url, description: truncate(server.description, 200)})),
    securitySchemes: securitySchemes(spec),
    tags: [...tagCounts.entries()].map(([name, count]) => ({name, count})).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name)),
    pathCount: Object.keys(spec.paths).length,
    operationCount: operations.length,
    operations,
  };
}
