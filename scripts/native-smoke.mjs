import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { spawn, execFileSync } from 'node:child_process';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import assert from 'node:assert/strict';
import path from 'node:path';
const dir = path.resolve('out/native-smoke');
await mkdir(dir, { recursive: true });
const exe = path.resolve('out/release/norail.exe');
const configFile = path.resolve('out/release/config.json');
const originalBytes = await readFile(configFile);
const originalConfig = JSON.parse(originalBytes);
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(fn, label) { for (let i = 0; i < 60; i++) {
    const value = await fn();
    if (value)
        return value;
    await sleep(200);
} throw new Error('Timed out: ' + label); }
function nativeState(pid = 0) {
    const query = fileURLToPath(new URL('./native-query.ps1', import.meta.url));
    return JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-File', query, '-TargetProcessId', String(pid)], { encoding: 'utf8', windowsHide: true }));
}
const before = nativeState();
let browser;
let bar;
let initial;
let muteChanged = false;
const report = { before, checks: [] };
function assertToolWindows(state) {
    for (const w of state.windows.filter(w => w.rect.right - w.rect.left >= 300)) {
        assert.ok((w.extended & 0x80) !== 0, 'WS_EX_TOOLWINDOW persists');
        assert.equal(w.extended & 0x40000, 0, 'no WS_EX_APPWINDOW');
        assert.equal(w.style & 0x00C00000, 0, 'no caption after show/focus/resize');
        assert.ok((w.extended & 8) !== 0, 'always on top');
    }
}
const processHandle = spawn(exe, [], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9229' }, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
let logs = '';
processHandle.stderr.on('data', chunk => logs += chunk);
try {
    await until(async () => { try {
        return (await fetch('http://127.0.0.1:9229/json/version')).ok;
    }
    catch {
        return false;
    } }, 'WebView2');
    browser = await chromium.connectOverCDP('http://127.0.0.1:9229');
    bar = await until(() => Promise.resolve(browser.contexts().flatMap(c => c.pages()).find(p => !p.url().includes('panel') && p.url() !== 'about:blank')), 'bar page');
    await bar.waitForSelector('.module-clock');
    const invoke = (cmd, args) => bar.evaluate(([cmd, args]) => window.__TAURI_INTERNALS__.invoke(cmd, args), [cmd, args]);
    initial = await until(async () => { const b = await invoke('bootstrap'); return b.snapshot.cpu !== null && b.snapshot.cores.length ? b : false; }, 'real telemetry');
    assert.ok(initial.snapshot.ram >= 0 && initial.snapshot.ram <= 100);
    assert.match(initial.snapshot.time, /^\d{2}:\d{2}$/);
    assert.equal(initial.configPath, configFile);
    report.telemetry = initial.snapshot;
    report.checks.push('real Win32 telemetry');
    const during = nativeState(processHandle.pid);
    report.during = during;
    assert.ok((during.extended & 0x80) !== 0, 'WS_EX_TOOLWINDOW');
    assert.ok((during.extended & 0x08000000) !== 0, 'WS_EX_NOACTIVATE');
    assert.equal(during.style & 0x00C00000, 0, 'no native caption');
    assert.equal(during.bar.right - during.bar.left, 1920);
    report.checks.push('native tool window, no activation, no frame, monitor width');
    await invoke('toggle_controls');
    const controls = await until(() => Promise.resolve(browser.contexts().flatMap(c => c.pages()).find(p => p.url().includes('panel'))), 'controls page');
    await controls.waitForSelector('.control-panel');
    const placed = nativeState(processHandle.pid);
    assert.equal(placed.popup.right, placed.bar.right);
    assert.equal(placed.popup.top, placed.bar.bottom);
    report.checks.push('popup aligned below bar');
    assertToolWindows(placed);
    await controls.locator('.control-panel').screenshot({ path: path.join(dir, 'controls-dark.png') });
    await bar.locator('.bar').screenshot({ path: path.join(dir, 'bar.png') });
    await invoke('save_config', { config: { ...originalConfig, theme: 'light', showGrid: true, matrixDensity: 3, reserveAppBar: false } });
    await until(async () => JSON.parse(await readFile(configFile, 'utf8')).theme === 'light', 'persisted config');
    await until(() => controls.evaluate(() => document.documentElement.dataset.theme === 'light'), 'second window config event');
    const unreserved = nativeState(processHandle.pid);
    report.unreserved = unreserved;
    assert.equal(unreserved.work.top, before.work.top, 'AppBar reserve removed');
    assertToolWindows(unreserved);
    report.checks.push('both tool windows retain flags after focus and config changes');
    await controls.locator('.control-panel').screenshot({ path: path.join(dir, 'controls-light.png') });
    report.checks.push('settings persisted, both windows updated, AppBar disabled');
    await writeFile(configFile, '{"theme":');
    await until(async () => (await invoke('bootstrap')).error, 'invalid config reported');
    assert.equal((await invoke('bootstrap')).config.theme, 'light');
    report.checks.push('invalid config retains previous state');
    await writeFile(configFile, originalBytes);
    await until(async () => (await invoke('bootstrap')).config.theme === originalConfig.theme && !(await invoke('bootstrap')).error, 'external file hot reload');
    report.checks.push('external file hot reload restores config');
    if (initial.snapshot.muted !== null) {
        await invoke('toggle_mute');
        muteChanged = true;
        await until(async () => (await invoke('bootstrap')).snapshot.muted !== initial.snapshot.muted, 'Core Audio mute');
        await invoke('toggle_mute');
        muteChanged = false;
        await until(async () => (await invoke('bootstrap')).snapshot.muted === initial.snapshot.muted, 'Core Audio restored');
        report.checks.push('Core Audio mute toggled and restored');
    }
    if (initial.snapshot.desktopCount > 1 && initial.snapshot.activeDesktop !== null) {
        await invoke('close_controls');
        const target = initial.snapshot.activeDesktop === 0 ? 1 : 0;
        try {
            await invoke('switch_desktop', { index: target });
            await until(async () => (await invoke('bootstrap')).snapshot.activeDesktop === target, 'real desktop switch');
            report.switchedDesktop = nativeState(processHandle.pid);
            const barWindow = report.switchedDesktop.windows.find(w => w.rect.right - w.rect.left > 1000);
            assert.equal(barWindow.cloaked, 0, 'bar stays visible on another desktop');
            report.checks.push('desktop switched through SendInput, real active state, bar remains visible');
        }
        finally {
            await invoke('switch_desktop', { index: initial.snapshot.activeDesktop });
        }
        await until(async () => (await invoke('bootstrap')).snapshot.activeDesktop === initial.snapshot.activeDesktop, 'desktop restored');
    }
    await invoke('quit').catch(() => { });
    await until(() => Promise.resolve(processHandle.exitCode !== null), 'graceful exit');
    report.after = nativeState();
    assert.deepEqual(report.after.work, before.work, 'work area restored on exit');
    report.checks.push('graceful exit restores Windows work area');
    report.passed = true;
}
catch (error) {
    report.error = String(error);
    report.passed = false;
    process.exitCode = 1;
}
finally {
    if (bar && !bar.isClosed()) {
        if (muteChanged)
            await bar.evaluate(() => window.__TAURI_INTERNALS__.invoke('toggle_mute')).catch(() => { });
        await writeFile(configFile, originalBytes);
        await bar.evaluate(() => window.__TAURI_INTERNALS__.invoke('quit')).catch(() => { });
    }
    await browser?.close().catch(() => { });
    await writeFile(configFile, originalBytes);
    await writeFile(path.join(dir, 'report.json'), JSON.stringify({ ...report, logs }, null, 2));
    console.log(JSON.stringify(report, null, 2));
}
