import { chromium } from 'playwright-core';
import { spawn, execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
const run = promisify(execFile);
await mkdir('out/fullscreen-smoke', { recursive: true });
const exe = path.resolve('out/release/norail.exe');
const app = spawn(exe, [], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9230' } });
let logs = '';
app.stderr.on('data', chunk => logs += chunk);
let browser;
let page;
let timer;
const samples = [];
try {
    for (let i = 0; i < 60; i++) {
        try {
            if ((await fetch('http://127.0.0.1:9230/json/version')).ok)
                break;
        }
        catch { }
        await new Promise(resolve => setTimeout(resolve, 200));
    }
    browser = await chromium.connectOverCDP('http://127.0.0.1:9230');
    for (let i = 0; i < 60; i++) {
        page = browser.contexts().flatMap(c => c.pages()).find(p => p.url() !== 'about:blank' && !p.url().includes('?'));
        if (page)
            break;
        await new Promise(resolve => setTimeout(resolve, 200));
    }
    if (!page)
        throw new Error('Bar WebView page not found');
    await page.waitForSelector('.bar', { state: 'attached' });
    timer = setInterval(() => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('bootstrap')).then(b => samples.push({ time: Date.now(), title: b.snapshot.title, error: b.error })).catch(() => { }), 250);
    const probe = run('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.resolve('scripts/fullscreen-smoke.ps1'), '-TaskAppPid', String(app.pid)], { windowsHide: true, encoding: 'utf8', timeout: 45000 });
    let lines = '';
    let actions = Promise.resolve();
    probe.child.stdout.on('data', chunk => {
        lines += chunk;
        for (let end; (end = lines.indexOf('\n')) >= 0;) {
            const line = lines.slice(0, end).trim();
            lines = lines.slice(end + 1);
            if (!line.startsWith('CONTROL_ACTION:'))
                continue;
            const action = line.slice('CONTROL_ACTION:'.length);
            actions = actions.then(async () => {
                await page.evaluate(command => window.__TAURI_INTERNALS__.invoke(command), action === 'close command' ? 'close_controls' : 'toggle_controls');
                await new Promise(resolve => setTimeout(resolve, 200));
                probe.child.stdin.write('\n');
            }).catch(error => { logs += String(error); probe.child.kill(); });
        }
    });
    const { stdout } = await probe;
    await actions;
    const report = JSON.parse(stdout.split(/\r?\n/).filter(line => !line.startsWith('CONTROL_ACTION:')).join('\n'));
    await writeFile('out/fullscreen-smoke/report.json', JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
}
catch (error) {
    await writeFile('out/fullscreen-smoke/failure.json', JSON.stringify({ error: String(error), stderr: error.stderr, logs, samples }, null, 2));
    throw error;
}
finally {
    clearInterval(timer);
    if (page && !page.isClosed())
        await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('quit')).catch(() => { });
    await browser?.close();
}
