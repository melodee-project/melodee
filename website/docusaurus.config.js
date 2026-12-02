const {themes: prismThemes} = require('prism-react-renderer');
const {siteSettings} = require('./site-settings.cjs');
const {mode, url, baseUrl} = siteSettings(process.env.MELODEE_WEBSITE_MODE);

/** @type {import('@docusaurus/types').Config} */
module.exports = {
  title: 'Melodee',
  tagline: 'Your music. Your library. Your rules.',
  favicon: 'img/favicon.ico',
  headTags: [
    {tagName:'link', attributes:{rel:'icon', type:'image/png', sizes:'32x32', href:`${baseUrl}img/favicon-32x32.png`}},
    {tagName:'link', attributes:{rel:'icon', type:'image/png', sizes:'128x128', href:`${baseUrl}img/favicon-128x128.png`}},
    {tagName:'link', attributes:{rel:'apple-touch-icon', sizes:'180x180', href:`${baseUrl}img/apple-touch-icon-180x180.png`}},
  ],
  url, baseUrl, trailingSlash: true,
  organizationName: 'melodee-project', projectName: 'melodee',
  noIndex: mode !== 'canonical',
  onBrokenLinks: 'throw',
  onBrokenAnchors: 'throw',
  markdown: {format: 'detect', mermaid: true, hooks: {onBrokenMarkdownLinks: 'throw'}},
  i18n: {defaultLocale: 'en', locales: ['en']},
  themes: ['@docusaurus/theme-mermaid', [require.resolve('@easyops-cn/docusaurus-search-local'), {
    hashed: true, language: ['en'], docsDir: ['../docs', 'components/content'], indexDocs: true,
    indexBlog: true, indexPages: true, highlightSearchTermsOnTargetPage: true,
    forceIgnoreNoIndex: mode !== 'canonical', ignoreFiles: [/^\/legacy\/archive\//],
  }]],
  plugins: [['@docusaurus/plugin-content-docs', {
    id: 'components', path: 'components/content', routeBasePath: 'components',
    sidebarPath: require.resolve('./components/sidebar.js'),
    breadcrumbs: true, showLastUpdateTime: false, showLastUpdateAuthor: false,
  }]],
  presets: [['classic', {
    docs: {path: '../docs', routeBasePath: 'docs', sidebarPath: require.resolve('./sidebars.js'),
      include: [...require('./content-manifest.json').distributionDocs, ...require('./content-manifest.json').siteDocs],
      editUrl: ({docPath}) => `https://github.com/melodee-project/melodee/edit/main/docs/${docPath}`,
      versions: {current: {label: 'Development', badge: true}},
    },
    blog: {showReadingTime: true, blogTitle: 'Melodee news', blogDescription: 'Project announcements and release notes.',
      onInlineTags: 'throw', onInlineAuthors: 'throw', onUntruncatedBlogPosts: 'throw'},
    theme: {customCss: require.resolve('./src/css/custom.css')},
    sitemap: mode === 'canonical' ? {changefreq: 'weekly', priority: 0.5, ignorePatterns: ['/legacy/archive/**']} : false,
  }]],
  themeConfig: {
    image: 'img/social-preview.png',
    metadata: [{name:'theme-color', content:'#11151c'}],
    colorMode: {defaultMode:'dark', disableSwitch:false, respectPrefersColorScheme:true},
    announcementBar: {id:'rewrite-development', content:'The Rust-based Melodee distribution is in development. <a href="https://github.com/melodee-project/melodee-net">Looking for the original .NET edition?</a>', isCloseable: true, backgroundColor:'#232c3a', textColor:'#f4f7fb'},
    navbar: {title:'melodee', logo:{alt:'Melodee official Spectrum badge',src:'img/melodee-badge.webp'}, items:[
      {type:'docSidebar',sidebarId:'productSidebar',label:'Docs',position:'left'},
      {to:'/releases/',label:'Releases',position:'left'},
      {to:'/docs/site/api/',label:'Developers',position:'left'},
      {to:'/docs/site/components/',label:'Components',position:'left'},
      {to:'/blog/',label:'News',position:'left'},
      {to:'/legacy/',label:'Legacy .NET',position:'right'},
      {href:'https://github.com/melodee-project/melodee',label:'GitHub',position:'right'},
    ]},
    footer: {style:'dark', links:[
      {title:'Product',items:[{label:'Getting started',to:'/docs/site/intro/'},{label:'Installation status',to:'/docs/installation/'},{label:'Releases',to:'/releases/'}]},
      {title:'Resources',items:[{label:'CLI',to:'/docs/cli/'},{label:'API reference',to:'/api-reference/'},{label:'Components',to:'/docs/site/components/'},{label:'Legacy .NET',to:'/legacy/'}]},
      {title:'Community',items:[{label:'GitHub organization',href:'https://github.com/melodee-project'},{label:'Report an issue',href:'https://github.com/melodee-project/melodee/issues'},{label:'News',to:'/blog/'}]},
    ], copyright:'Melodee Project · Open source · No analytics or external search service.'},
    prism:{theme:prismThemes.github,darkTheme:prismThemes.dracula,additionalLanguages:['bash','json','toml','rust','sql']},
    mermaid:{theme:{light:'neutral',dark:'dark'},options:{securityLevel:'strict'}},
  },
};
