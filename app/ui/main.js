
const invoke=window.__TAURI__.core.invoke;
const $=id=>document.getElementById(id);
function setStatus(t){$('status').textContent=t||''}
function show(r){const out=[r.stdout,r.stderr].filter(Boolean).join('\n');$('output').textContent=out||('退出码 exit code: '+r.exit_code);setStatus('完成，退出码 '+r.exit_code+(r.exit_code===0?' ✅':'（非 0 请看下方说明）'))}
async function run(args){setStatus('运行中…');try{const r=await invoke('run_cli',{args});show(r);return r}catch(e){setStatus('出错：'+e);$('output').textContent=String(e);return null}}
let lang='zh';$('langBtn').onclick=()=>{lang=lang==='zh'?'en':'zh';document.documentElement.lang=lang==='zh'?'zh-CN':'en';document.querySelectorAll('[data-en]').forEach(el=>{if(!el.dataset.zh)el.dataset.zh=el.textContent;el.textContent=lang==='zh'?el.dataset.zh:el.dataset.en});$('langBtn').textContent=lang==='zh'?'English':'中文'};
if(window.__TAURI__.event){window.__TAURI__.event.listen("routeposter"+'://drag-state',e=>{const z=$('dropZone');if(z)z.classList.toggle('over',!!e.payload)});window.__TAURI__.event.listen("routeposter"+'://file-dropped',e=>{if(window.onDrop)window.onDrop(e.payload)})}

let chosen=null;
function choose(p){chosen=p;$('chosen').textContent=p}
window.onDrop=paths=>{choose(paths[0]);generate()};
$('pickBtn').onclick=async()=>{const p=await invoke('pick_file',{title:'选 GPX 文件',extensions:['gpx']});if(p)choose(p)};
async function generate(){if(!chosen)return setStatus('先拖一个 GPX 文件进来，或点选文件');
 const args=[chosen,'--lang',lang,'--theme',$('theme').value,'--trim-m',$('trim').value||'500','--duration',$('duration').value||'12','--json'];
 if($('title').value.trim())args.push('--title',$('title').value.trim());
 const r=await run(args);
 if(r&&r.exit_code===0){const svgPath=chosen.replace(/\.[^.\\/]+$/,'')+'.poster.svg';
  try{const svg=await invoke('read_text',{path:svgPath});const img=$('preview');
  img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);img.style.display='block';
  setStatus('海报已生成：'+svgPath)}catch(e){setStatus('已生成，但预览读取失败：'+e)}}}
$('genBtn').onclick=generate;
