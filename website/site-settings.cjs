function siteSettings(mode = 'local') {
  const settings = {
    local: {url:'http://localhost:3000', baseUrl:'/'},
    preview: {url:'https://melodee-project.github.io', baseUrl:'/melodee/'},
    canonical: {url:'https://melodee.org', baseUrl:'/'},
  };
  if (!Object.hasOwn(settings, mode)) throw new Error(`Invalid MELODEE_WEBSITE_MODE: ${mode}`);
  return {mode, ...settings[mode]};
}
module.exports = {siteSettings};
