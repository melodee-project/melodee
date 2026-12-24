/** @type {import('@docusaurus/plugin-content-docs').SidebarsConfig} */
module.exports = {productSidebar: [
  {type:'category',label:'Getting started',collapsed:false,items:['site/intro','installation','owner-testing','development-local','configuration']},
  {type:'category',label:'Concepts',items:['site/concepts','site/architecture']},
  {type:'category',label:'Administration',items:['operations','curations','metadata-discovery','artwork-manager','backup-restore','upgrades']},
  {type:'category',label:'Listening & automation',items:['site/clients','cli']},
  {type:'category',label:'Developers',items:['site/api','site/components','metadata-development','site/community','site/release-policy','supply-chain']},
  {type:'category',label:'Legacy transition',items:['legacy-migration']},
]};
