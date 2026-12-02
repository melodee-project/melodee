const manifest = require('./manifest.json');

const labels = {
  'melodee-api': 'API',
  'melodee-cli': 'CLI',
  'melodee-admin-ui': 'Admin UI',
  'melodee-auth-ui': 'Auth UI',
  'melodee-android-app': 'Android app',
  meloamp: 'MeloAmp',
};

/** Generated directly from the reviewed provenance manifest; do not hand-edit. */
module.exports = {componentsSidebar: manifest.components.map(component => ({
  type: 'category',
  label: `${labels[component.id] ?? component.id}${component.version ? ` · ${component.version}` : ''}`,
  collapsed: false,
  items: component.docs.map(doc => `${component.id}/${doc.slug}`),
}))};
