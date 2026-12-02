import asyncio,json,base64,re,mimetypes
from pathlib import Path
from playwright.async_api import async_playwright
R=Path(__file__).resolve().parents[1]; ss=json.loads((R/'design/screen-inventory.json').read_text()); errs=[]; results=[]
css=(R/'styles/tokens.css').read_text()+'\n'+(R/'styles/operations.css').read_text().replace("@import url('./tokens.css');",'')
from functools import lru_cache
@lru_cache(None)
def data(p):
 p=Path(p); return 'data:'+str(mimetypes.guess_type(p)[0] or 'application/octet-stream')+';base64,'+base64.b64encode(p.read_bytes()).decode()
def source(s,t):
 p=R/s['html'];text=p.read_text();text=re.sub(r'<script\b[^>]*>.*?</script>','',text,flags=re.S|re.I);text=re.sub(r'<link\b[^>]*rel="stylesheet"[^>]*>',lambda _: '<style>'+css+'</style>',text);text=re.sub(r'data-theme="(?:light|dark)"',f'data-theme="{t}"',text,count=1)
 text=re.sub(r'(<img\b[^>]*?\bsrc=")([^"]+)(")',lambda m:m[1]+(data((p.parent/m[2]).resolve()) if (p.parent/m[2]).exists() else m[2])+m[3],text)
 return text
async def main():
 async with async_playwright() as p:
  b=await p.chromium.launch(executable_path='/usr/bin/chromium',args=['--no-sandbox','--disable-dev-shm-usage'])
  q=asyncio.Queue()
  for s in ss:
   for t in ('light','dark'):q.put_nowait((s,t,1440,1080))
  for id,w,h in [('overview',390,844),('tracks',768,1024),('job-detail',390,844)]:
   for t in ('light','dark'):q.put_nowait((next(s for s in ss if s['id']==id),t,w,h))
  async def worker():
   page=await b.new_page(viewport={'width':1440,'height':1080},device_scale_factor=1)
   while not q.empty():
    try:s,t,w,h=q.get_nowait()
    except asyncio.QueueEmpty:break
    id=s['id']+(f'-{w}w' if w!=1440 else '')
    try:
     await page.set_viewport_size({'width':w,'height':h});await page.set_content(source(s,t),wait_until='load');await page.evaluate('document.fonts.ready');await page.screenshot(path=str(R/'mockups'/t/f'{id}.png'),full_page=True,animations='disabled')
     met=await page.evaluate('''()=>({width:document.documentElement.scrollWidth,height:document.documentElement.scrollHeight,theme:document.documentElement.dataset.theme,missing:[...document.images].filter(i=>!i.complete||i.naturalWidth===0).map(i=>i.alt),overflow:[...document.querySelectorAll('.table-scroll')].filter(x=>x.scrollWidth>x.clientWidth+2).length})''');results.append(dict(id=id,viewport=w,**met))
    except Exception as e:errs.append((id,t,str(e)))
    q.task_done()
   await page.close()
  await asyncio.gather(*(worker() for _ in range(4))); await b.close()
 (R/'validation/render-results.json').write_text(json.dumps({'screens':results,'pageErrors':errs},indent=2));print('Rendered',len(results),'screens. Errors:',errs,'Page overflow:',[(a['id'],a['theme'],a['width']) for a in results if a['width']>a['viewport']]);print('Tall:',[(a['id'],a['height']) for a in results if a['height']>1080 and a['theme']=='light'])
asyncio.run(main())
