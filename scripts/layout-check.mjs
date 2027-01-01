import { chromium } from 'playwright-core';
import { preview } from 'vite';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
const label = process.argv[2] ?? 'after';
const dir = path.resolve('out/layout-shift', label);
await mkdir(dir, { recursive: true });
const config = JSON.parse(await readFile('config.json', 'utf8'));
const mockSource = (await readFile('node_modules/@tauri-apps/api/mocks.js', 'utf8')).replace(/export\s*\{[^}]*\};?\s*$/, '');
const server = await preview({ preview: { host: '127.0.0.1', port: 1421, strictPort: true } });
const browser = await chromium.launch({ channel: 'msedge', headless: true });
const rows = [];
const failures = [];
try {
    for (const [route, width, height] of [['bar', 390, 844], ['bar', 1440, 900], ['panel', 390, 844], ['panel', 352, 480], ['menu', 288, 480], ['menu', 390, 844], ['menu', 1440, 900], ['about', 390, 844], ['about', 520, 624], ['about', 1440, 900]]) {
        const name = route + '-' + width;
        console.log('Checking ' + name);
        const context = await browser.newContext({ viewport: { width, height }, recordVideo: { dir, size: { width, height } }, isMobile: width === 390, hasTouch: width === 390 });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', e => errors.push(e.message));
        await page.addInitScript({ content: mockSource + '\nwindow.isTauri=true;window.fixtureConfig=' + JSON.stringify(config) + ';('
                + (function fixture() {
                    let config = window.fixtureConfig;
                    let snapshot = { cpu: 9, cores: Array.from({ length: 16 }, (_, i) => i * 6), ram: 72, volume: 48, muted: false, title: 'Терминал — norail', language: 'RU', time: '09:41', date: '01.01.2027', activeDesktop: 0, desktopCount: 4 };
                    mockIPC(async (cmd, args) => {
                        if (cmd === 'bootstrap')
                            return { config, snapshot, configPath: 'C:/norail/config.json', error: null };
                        if (cmd === 'save_config') {
                            config = args.config;
                            return;
                        }
                        if (cmd === 'get_pc_info') {
                            await new Promise(resolve => setTimeout(resolve, 1200));
                            return { name: 'DESKTOP-NORAIL', board: 'Материнская плата · проверка длинного названия модели', cpu: 'Процессор с длинным полным названием и дополнительными сведениями', cpuMhz: 3400, gpus: [{ name: 'Видеокарта с полным названием модели', memoryBytes: 12 * 1024 ** 3 }], memoryBytes: 32 * 1024 ** 3, memoryMhz: [3200], memoryTypes: ['DDR4'], edition: 'Windows 11 Pro', version: '25H2', build: '26200.1234', warnings: [] };
                        }
                    }, { shouldMockEvents: true });
                    window.sendTestData = () => window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'system-updated', payload: { ...snapshot, cpu: 100, ram: 1, volume: 100, muted: true, title: 'Очень длинный заголовок активного окна '.repeat(30), language: 'EN', time: '23:59' } });
                }).toString() + ')();' });
        await page.addInitScript(() => {
            window.__shifts = [];
            window.__phase = 'load';
            function selector(node) { return node ? [node.parentElement, node].filter(Boolean).map(n => n.tagName.toLowerCase() + (n.id ? '#' + n.id : '') + [...n.classList].slice(0, 3).map(c => '.' + c).join('')).join(' > ') : 'unknown'; }
            new PerformanceObserver(list => {
                for (const e of list.getEntries()) {
                    window.__shifts.push({ t: Math.round(e.startTime), value: e.value, afterInput: e.hadRecentInput, phase: window.__phase, sources: e.sources.map(s => ({ node: selector(s.node), interactive: !!s.node?.closest?.('button,input,select'), from: s.previousRect.toJSON(), to: s.currentRect.toJSON() })) });
                    for (const s of e.sources) {
                        const r = s.currentRect;
                        const el = document.createElement('div');
                        Object.assign(el.style, { position: 'fixed', pointerEvents: 'none', border: '3px solid red', left: r.x + 'px', top: r.y + 'px', width: r.width + 'px', height: r.height + 'px', zIndex: '9999' });
                        document.documentElement.append(el);
                        setTimeout(() => el.remove(), 1000);
                    }
                }
            }).observe({ type: 'layout-shift', buffered: true });
        });
        const cdp = await context.newCDPSession(page);
        await cdp.send('Network.enable');
        await cdp.send('Network.setCacheDisabled', { cacheDisabled: true });
        await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 562.5, downloadThroughput: 1.6e6 / 8 * .9, uploadThroughput: 750e3 / 8 * .9 });
        if (width === 390)
            await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
        await page.goto('http://127.0.0.1:1421/' + (route === 'bar' ? '' : '?' + route), { waitUntil: 'networkidle' });
        await page.waitForTimeout(3000);
        const bounds = await page.locator('.module-clock,.module-volume,.module-activeWindow,.menu-row,.spec-row,#about-details').evaluateAll(nodes => nodes.map(n => ({ id: n.className, rect: n.getBoundingClientRect().toJSON() })));
        await page.evaluate(() => { window.__phase = 'flow'; window.sendTestData(); });
        if (route === 'panel') {
            await page.getByRole('button', { name: 'Светлая', exact: true }).click();
            await page.getByRole('switch', { name: 'Фоновая сетка 24 px' }).click();
            await page.getByRole('button', { name: '3', exact: true }).click();
            await page.getByRole('switch', { name: 'Резерв места AppBar' }).click();
            await page.getByRole('button', { name: 'Тёмная', exact: true }).click();
            await page.getByRole('button', { name: '2', exact: true }).click();
        }
        if (route === 'menu') {
            for (const action of ['restart', 'shutdown', 'signout']) {
                await page.locator('[data-action=' + action + '] .menu-action').click();
                await page.getByRole('menuitem', { name: 'Отмена', exact: true }).click();
            }
        }
        await page.waitForTimeout(3000);
        const result = await page.evaluate(() => ({ shifts: window.__shifts, font: document.fonts.check('11px "JetBrains Mono"'), overflow: document.documentElement.scrollWidth > innerWidth, styles: [...document.querySelectorAll('button,.module,.control-panel,.about-panel,.system-menu')].map(n => { const s = getComputedStyle(n); return { boxShadow: s.boxShadow, animation: s.animationName, transition: s.transitionDuration }; }), rects: [...document.querySelectorAll('.module-clock,.module-volume,.module-activeWindow,.menu-row,.spec-row,#about-details')].map(n => ({ id: n.className, rect: n.getBoundingClientRect().toJSON() })) }));
        const stable = bounds.every((b, i) => ['x', 'y', 'width', 'height'].every(k => b.rect[k] === result.rects[i]?.rect[k]));
        if (!stable || !result.font || result.overflow || errors.length || result.styles.some(s => s.boxShadow !== 'none' || s.animation !== 'none' || s.transition !== '0s'))
            failures.push({ name, stable, font: result.font, overflow: result.overflow, errors });
        await page.screenshot({ path: path.join(dir, name + '.png'), fullPage: true });
        function cls(entries) { let best = 0, sum = 0, start = 0, last = 0; for (const e of entries.filter(e => !e.afterInput)) {
            if (e.t - last >= 1000 || e.t - start > 5000) {
                sum = 0;
                start = e.t;
            }
            sum += e.value;
            best = Math.max(best, sum);
            last = e.t;
        } return best; }
        rows.push({ name, clsLoad: cls(result.shifts.filter(s => s.phase === 'load')), clsFlow: cls(result.shifts.filter(s => s.phase === 'flow')), stable, shifts: result.shifts, errors });
        const video = page.video();
        await context.close();
        await video.saveAs(path.join(dir, name + '.webm'));
    }
}
finally {
    await browser.close();
    await new Promise(resolve => server.httpServer.close(resolve));
}
await writeFile(path.join(dir, 'report.json'), JSON.stringify({ rows, failures }, null, 2));
await writeFile(path.join(dir, 'report.md'), '# Layout shift: ' + label + '\n\nCold cache, Slow 4G, mobile CPU ×4. IPC fixtures exist only in this harness.\n\n| Surface | CLS load | CLS flow | Stable data bounds |\n|---|---:|---:|---|\n' + rows.map(r => '| ' + r.name + ' | ' + r.clsLoad.toFixed(6) + ' | ' + r.clsFlow.toFixed(6) + ' | ' + r.stable + ' |').join('\n') + '\n\n' + JSON.stringify(failures));
console.log(JSON.stringify({ rows: rows.map(({ shifts, ...r }) => ({ ...r, shifts: shifts.length })), failures }, null, 2));
if (failures.length)
    process.exitCode = 1;
