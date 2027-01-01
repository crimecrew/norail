import { chromium } from 'playwright-core';
import { preview } from 'vite';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const dir = path.resolve('out/launcher-layout',process.argv[2] || 'after');
await mkdir(dir,{recursive:true});
const config = JSON.parse(await readFile('config.json','utf8'));
const mocks = (await readFile('node_modules/@tauri-apps/api/mocks.js','utf8')).replace(/export\s*\{[^}]*\};?\s*$/,'');
const server = await preview({preview:{host:'127.0.0.1',port:1423,strictPort:true}});
const browser = await chromium.launch({channel:'msedge',headless:true});
const report=[];
try {
    for (const theme of ['dark','light']) for (const width of [390,1440]) {
        const name = `${theme}-${width}`;
        const context=await browser.newContext({viewport:{width,height:900},recordVideo:{dir,size:{width,height:900}}});
        const page=await context.newPage();
        const errors=[]; page.on('pageerror',e=>errors.push(e.message));
        await page.addInitScript({content:mocks+';window.isTauri=true;window.fixtureConfig='+JSON.stringify({...config,theme})+';('+function fixture(){
            window.calls=[];window.__shifts=[];window.phase='load';
            new PerformanceObserver(list=>{for(const e of list.getEntries()) window.__shifts.push({t:e.startTime,value:e.value,recent:e.hadRecentInput,phase:window.phase,sources:e.sources.map(s=>({node:s.node?.className,from:s.previousRect,to:s.currentRect}))});}).observe({type:'layout-shift',buffered:true});
            mockIPC(async(cmd,args)=>{
                if(cmd==='bootstrap') return {config:window.fixtureConfig,snapshot:{time:'09:41'},configPath:'config.json',error:null};
                if(cmd==='launcher_query'){
                    await new Promise(r=>setTimeout(r,args.query==='slow'?500:100));
                    if(args.query==='=1/0') return {items:[],status:'Проверьте выражение',count:20};
                    if(args.query==='>restart') return {items:[{id:'action:restart',name:'Перезагрузить компьютер',detail:'> restart',kind:'action',confirm:true}],status:'Команды NORAIL',count:20};
                    return {items:Array.from({length:9},(_,i)=>({id:'app:'+i,name:(args.query||'Приложение')+' — длинное название приложения Windows '.repeat(i%3+1),detail:'Приложение · меню «Пуск»',kind:'app',confirm:false})),status:'20 приложений · > команды · = счёт · ? поиск',count:20};
                }
                window.calls.push({cmd,args});
            });
        }.toString()+')();'});
        const cdp=await context.newCDPSession(page);
        await cdp.send('Network.enable');await cdp.send('Network.setCacheDisabled',{cacheDisabled:true});
        await cdp.send('Network.emulateNetworkConditions',{offline:false,latency:562.5,downloadThroughput:180000,uploadThroughput:84375});
        if(width===390) await cdp.send('Emulation.setCPUThrottlingRate',{rate:4});
        await page.goto('http://127.0.0.1:1423/?launcher',{waitUntil:'networkidle'});
        await page.waitForTimeout(3100);
        const input=page.getByRole('combobox');
        const geometry=()=>page.locator('.launcher-head,.launcher-input-row,.launcher-result-area,.launcher-footer,.launcher-clock').evaluateAll(nodes=>nodes.map(n=>{const r=n.getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height};}));
        const before=await geometry();
        await page.screenshot({path:path.join(dir,name+'.png')});
        await page.evaluate(()=>window.phase='flow');
        await input.fill('slow');await input.fill('latest');await page.waitForTimeout(650);
        assert.match(await page.locator('.launcher-result-name').first().innerText(),/^latest/);
        await input.press('ArrowDown');assert.equal(await input.getAttribute('aria-activedescendant'),'launcher-option-1');
        await input.press('Alt+5');
        assert.equal((await page.evaluate(()=>window.calls.filter(c=>c.cmd==='launcher_activate').at(-1))).args.id,'app:4');
        await input.fill('>restart');await page.waitForTimeout(250);await input.press('Enter');
        await page.locator('.launcher-confirm').waitFor({state:'visible'});
        assert.equal(await page.evaluate(()=>window.calls.filter(c=>c.cmd==='launcher_activate'&&c.args.id==='action:restart').length),0);
        await input.press('Escape');await input.fill('=1/0');await page.waitForTimeout(250);
        await page.screenshot({path:path.join(dir,name+'-invalid.png')});
        await input.fill('');await page.waitForTimeout(250);
        await page.evaluate(()=>{const input=document.querySelector('input');input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true}));});
        assert.deepEqual(await geometry(),before);
        assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
        assert.equal(await page.locator('.launcher').evaluate(el=>el.getBoundingClientRect().width),Math.min(width,640));
        assert.equal(await page.locator('#launcher-results').evaluate(el=>el.clientHeight),288);
        assert.equal(await page.locator('.launcher-result kbd').count(),5);
        await page.waitForTimeout(3100);
        const shifts=await page.evaluate(()=>window.__shifts);
        assert.deepEqual(errors,[]);
        const cls=shifts.filter(s=>!s.recent).reduce((a,b)=>a+b.value,0);
        assert.equal(cls,0,'unexpected layout shift');
        report.push({name,cls,shifts,geometry:before,errors,checks:['cold Slow4G','stable async geometry','stale replies ignored','Alt+5','arrows','inline confirmation','invalid expression','IME guard','no horizontal overflow']});
        const video=page.video();await context.close();await video.saveAs(path.join(dir,name+'.webm'));
        console.log(name+' CLS='+cls);
    }
} finally {await browser.close();await server.httpServer.close();await writeFile(path.join(dir,'report.json'),JSON.stringify(report,null,2));}
