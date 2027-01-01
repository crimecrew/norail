import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import assert from 'node:assert/strict';
import path from 'node:path';
const dir = path.resolve('out/system-menu-smoke');
await mkdir(dir, { recursive: true });
const exe = path.resolve('out/release/norail.exe');
const configPath = path.resolve('out/release/config.json');
const bytes = await readFile(configPath);
const original = JSON.parse(bytes);
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function until(fn, label) { for (let i = 0; i < 60; i++) {
    const value = await fn();
    if (value)
        return value;
    await sleep(100);
} throw new Error('Timeout: ' + label); }
let probe;
let probeLines = '';
const pending = [];
async function query(pid, mode = 'query') {
    const script = String.raw `
[Console]::OutputEncoding=New-Object Text.UTF8Encoding($false)
$ProgressPreference='SilentlyContinue'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class MenuProbe {
 public delegate bool Callback(IntPtr h,IntPtr p);
 [StructLayout(LayoutKind.Sequential)] public struct R {public int left,top,right,bottom;}
 [DllImport("user32.dll")] public static extern bool EnumWindows(Callback c,IntPtr p);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out R r);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr h,int i);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,System.Text.StringBuilder t,int n);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a,uint p,out R r,uint f);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr CreateWindowEx(uint ex,string cls,string title,uint style,int x,int y,int w,int h,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
 [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);
}
'@
while($taskLine=[Console]::ReadLine()){
$taskRequest=$taskLine|ConvertFrom-Json
$taskWindows=New-Object System.Collections.ArrayList
$taskAbout=[IntPtr]::Zero
[MenuProbe+Callback]$taskCallback={param($h,$p)
 $taskPid=0;[void][MenuProbe]::GetWindowThreadProcessId($h,[ref]$taskPid)
 if($taskPid -eq $taskRequest.pid){
  $taskText=New-Object Text.StringBuilder 256;[void][MenuProbe]::GetWindowText($h,$taskText,256)
  if($taskText.ToString().StartsWith('NORAIL')){
   $taskRect=New-Object MenuProbe+R;[void][MenuProbe]::GetWindowRect($h,[ref]$taskRect)
   if($taskRect.right-$taskRect.left -eq 520){$script:taskAbout=$h}
   [void]$taskWindows.Add(@{title=$taskText.ToString();rect=$taskRect;visible=[MenuProbe]::IsWindowVisible($h);ex=[MenuProbe]::GetWindowLongPtr($h,-20).ToInt64()})
  }
 };return $true
}
[void][MenuProbe]::EnumWindows($taskCallback,[IntPtr]::Zero)
$taskWork=New-Object MenuProbe+R;[void][MenuProbe]::SystemParametersInfo(48,0,[ref]$taskWork,0)
if($taskRequest.mode -eq 'outside'){
 $taskFixture=[MenuProbe]::CreateWindowEx(0,'STATIC','NORAIL outside click fixture',2415919104,800,700,300,200,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero)
 [void][MenuProbe]::SetCursorPos(900,800);[MenuProbe]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[MenuProbe]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 [void][MenuProbe]::DestroyWindow($taskFixture)
}
if($taskRequest.mode -eq 'drag'){
 $taskRect=New-Object MenuProbe+R;[void][MenuProbe]::GetWindowRect($taskAbout,[ref]$taskRect)
 [void][MenuProbe]::SetCursorPos(($taskRect.left+200),($taskRect.top+20));[MenuProbe]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 150
 [void][MenuProbe]::SetCursorPos(($taskRect.left+264),($taskRect.top+52));Start-Sleep -Milliseconds 150
 [MenuProbe]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
@{windows=@($taskWindows);work=$taskWork}|ConvertTo-Json -Depth 5 -Compress
}
`;
    if (!probe) {
        probe = spawn('powershell.exe', ['-NoProfile', '-OutputFormat', 'Text', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64')], { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
        probe.stdout.on('data', chunk => { probeLines += chunk; for (let end; (end = probeLines.indexOf('\n')) >= 0;) {
            const line = probeLines.slice(0, end).trim();
            probeLines = probeLines.slice(end + 1);
            if (line.startsWith('{')) {
                const next = pending.shift();
                if (next)
                    next(JSON.parse(line));
            }
        } });
        probe.stderr.on('data', chunk => console.error(String(chunk)));
    }
    return new Promise(resolve => { pending.push(resolve); probe.stdin.write(JSON.stringify({ pid, mode }) + '\n'); });
}
const before = await query(0);
const checks = [];
let browser, bar;
let stderr = '';
const app = spawn(exe, [], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9231' } });
app.stderr.on('data', b => stderr += b);
try {
    await until(async () => { try {
        return (await fetch('http://127.0.0.1:9231/json/version')).ok;
    }
    catch {
        return false;
    } }, 'debug port');
    browser = await chromium.connectOverCDP('http://127.0.0.1:9231');
    const pages = () => browser.contexts().flatMap(c => c.pages());
    bar = await until(() => pages().find(p => p.url() !== 'about:blank' && !p.url().includes('?')), 'bar');
    const menu = await until(() => pages().find(p => p.url().includes('?menu')), 'menu');
    const about = await until(() => pages().find(p => p.url().includes('?about')), 'about');
    const invoke = (cmd, args) => bar.evaluate(([cmd, args]) => window.__TAURI_INTERNALS__.invoke(cmd, args), [cmd, args]);
    await menu.waitForSelector('.system-menu', { state: 'attached' });
    await about.waitForSelector('.about-panel', { state: 'attached' });
    await invoke('toggle_menu');
    await sleep(250);
    let state = await query(app.pid);
    const barState = state.windows.find(w => w.title === 'NORAIL');
    const menuState = state.windows.find(w => w.rect.right - w.rect.left === 288);
    assert.ok(menuState.visible);
    assert.equal(menuState.rect.left, barState.rect.left);
    assert.equal(menuState.rect.top, barState.rect.bottom);
    for (const w of state.windows) {
        assert.ok(w.ex & 0x80);
        assert.equal(w.ex & 0x40000, 0);
        assert.ok(w.ex & 8);
    }
    checks.push('native left alignment, topmost tool windows, no taskbar entries');
    await invoke('toggle_menu');
    await sleep(150);
    assert.equal((await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 288).visible, false);
    await invoke('toggle_menu');
    await sleep(150);
    await menu.keyboard.press('Escape');
    await sleep(150);
    assert.equal((await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 288).visible, false);
    await invoke('toggle_menu');
    await sleep(150);
    await query(app.pid, 'outside');
    await sleep(150);
    assert.equal((await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 288).visible, false);
    checks.push('menu closes on toggle, Escape and native outside click');
    await invoke('toggle_menu');
    await sleep(200);
    assert.equal(await menu.getByRole('group').count(), 5);
    for (const [action, label] of [['restart', 'Перезагрузить...'], ['shutdown', 'Выключить...'], ['signout', 'Завершить сеанс...']]) {
        const row = menu.locator('[data-action=' + action + ']');
        const before = await row.boundingBox();
        await menu.getByRole('menuitem', { name: label, exact: true }).click();
        assert.deepEqual(await row.boundingBox(), before);
        await menu.getByRole('menuitem', { name: 'Отмена', exact: true }).click();
        await assert.rejects(invoke('system_action', { action, confirmed: false }), /подтверждение/);
    }
    checks.push('three inline confirmations stay in their row; backend rejects unconfirmed power/session actions');
    const pc = await invoke('get_pc_info');
    assert.ok(pc.name && pc.cpu && pc.edition);
    assert.ok(pc.memoryBytes > 0);
    assert.ok(pc.gpus.length);
    await menu.getByRole('menuitem', { name: 'Об этом ПК', exact: true }).click();
    await sleep(350);
    assert.equal((await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 520).visible, true);
    await until(async () => ((await about.locator('#pc-name').getAttribute('aria-label')) === pc.name), 'real hardware render');
    assert.equal(await about.locator('#pc-board').textContent(), pc.board);
    assert.ok((await about.locator('#pc-cpu').textContent()).includes(pc.cpu));
    const initialRect = (await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 520).rect;
    await query(app.pid, 'drag');
    await sleep(150);
    const movedRect = (await query(app.pid)).windows.find(w => w.rect.right - w.rect.left === 520).rect;
    assert.ok(Math.abs(movedRect.left - initialRect.left) > 8 || Math.abs(movedRect.top - initialRect.top) > 8, 'native header drag moves About window');
    checks.push('About header drag moves native HWND');
    await about.screenshot({ path: path.join(dir, 'about-dark.png') });
    checks.push('About PC renders real WMI/DXGI/registry hardware and Windows version');
    await invoke('save_config', { config: { ...original, theme: 'light' } });
    await until(async () => (await about.locator('html').getAttribute('data-theme')) === 'light', 'light theme');
    await about.screenshot({ path: path.join(dir, 'about-light.png') });
    await invoke('close_about');
    await invoke('toggle_menu');
    await sleep(150);
    await menu.screenshot({ path: path.join(dir, 'menu-light.png') });
    await invoke('save_config', { config: { ...original, theme: 'dark' } });
    await until(async () => (await menu.locator('html').getAttribute('data-theme')) === 'dark', 'dark theme');
    await menu.screenshot({ path: path.join(dir, 'menu-dark.png') });
    for (const page of [menu, about]) {
        const invalid = await page.evaluate(() => [...document.querySelectorAll('*')].some(n => { const s = getComputedStyle(n); return s.boxShadow !== 'none' || s.animationName !== 'none' || s.transitionDuration !== '0s' || s.backdropFilter !== 'none' || s.backgroundImage.includes('gradient'); }));
        assert.equal(invalid, false);
    }
    checks.push('both themes, no shadows/gradients/blur/transitions/animations');
    await writeFile(configPath, bytes);
    await sleep(700);
    await invoke('quit').catch(() => { });
    await until(() => app.exitCode !== null, 'exit');
    assert.deepEqual((await query(0)).work, before.work);
    checks.push('graceful exit restores AppBar work area');
    const report = { passed: true, checks, pc };
    await writeFile(path.join(dir, 'report.json'), JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
}
catch (error) {
    await writeFile(path.join(dir, 'failure.json'), JSON.stringify({ error: String(error), stderr }, null, 2));
    throw error;
}
finally {
    await writeFile(configPath, bytes);
    if (bar && !bar.isClosed())
        await bar.evaluate(() => window.__TAURI_INTERNALS__.invoke('quit')).catch(() => { });
    await browser?.close();
    probe?.stdin.end();
}
