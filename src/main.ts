import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { matrix } from './matrix';
import { mountLauncher } from './launcher';
import { mountMenu, mountAbout } from './surfaces';
type Module = 'brand' | 'workspaces' | 'activeWindow' | 'rhythm' | 'cpu' | 'ram' | 'volume' | 'language' | 'clock';
interface Config {
    height: number;
    paddingX: number;
    gap: number;
    theme: 'dark' | 'light';
    matrixDensity: number;
    showGrid: boolean;
    reserveAppBar: boolean;
    launcherEnabled: boolean;
    launcherHotkey: string;
    modules: Record<'left' | 'center' | 'right', Module[]>;
}
interface Snapshot {
    cpu: number | null;
    cores: number[];
    ram: number | null;
    volume: number | null;
    muted: boolean | null;
    title: string;
    language: string;
    time: string;
    date: string;
    activeDesktop: number | null;
    desktopCount: number;
}
interface Bootstrap {
    config: Config;
    snapshot: Snapshot;
    configPath: string;
    error: string | null;
}
const params = new URLSearchParams(location.search);
const surface = params.has('launcher') ? 'launcher' : params.has('panel') ? 'panel' : params.has('menu') ? 'menu' : params.has('about') ? 'about' : 'bar';
const panel = surface === 'panel';
let launcher: ReturnType<typeof mountLauncher> | undefined;
let systemMenu: ReturnType<typeof mountMenu> | undefined;
let aboutPc: ReturnType<typeof mountAbout> | undefined;
document.documentElement.dataset.surface = surface;
const root = document.querySelector<HTMLElement>('#app')!;
let config: Config = { height: 36, paddingX: 12, gap: 8, theme: 'dark', matrixDensity: 2, showGrid: false, reserveAppBar: true, launcherEnabled: true, launcherHotkey: 'Alt+Space', modules: { left: ['brand', 'workspaces'], center: ['activeWindow', 'rhythm'], right: ['cpu', 'ram', 'volume', 'language', 'clock'] } };
let data: Snapshot = { cpu: null, cores: [], ram: null, volume: null, muted: null, title: '', language: '', time: '', date: '', activeDesktop: null, desktopCount: 0 };
let configPath = '';
let saving = false;
let lastClock = '';
const elements = new Map<Module, HTMLElement>();
const svg = (body: string) => `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const speaker = svg('<path d="M11 4 6 8H3v8h3l5 4V4Z"/><path d="M15 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14"/>');
const chip = svg('<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4m6-4v4M9 18v4m6-4v4M2 9h4m-4 6h4m12-6h4m-4 6h4"/>');
const memory = svg('<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10v4m5-4v4m5-4v4M7 18v3m5-3v3m5-3v3"/>');
function message(text: string) { const el = document.querySelector<HTMLElement>('#message'); if (el) {
    el.textContent = text;
    el.title = text;
}
else {
    root.title = text;
    root.dataset.error = 'true';
} }
async function command<T = void>(name: string, args?: Record<string, unknown>): Promise<T | undefined> {
    if (!isTauri()) {
        message('Системные данные доступны в приложении Windows. Запуск: npm run dev:app');
        return;
    }
    try {
        return await invoke<T>(name, args);
    }
    catch (error) {
        message(String(error));
        return;
    }
}
function makeModule(id: Module): HTMLElement {
    const el = document.createElement(id === 'clock' || id === 'volume' || id === 'brand' ? 'button' : 'div');
    el.className = `module module-${id}`;
    el.dataset.module = id;
    switch (id) {
        case 'brand':
            el.innerHTML = '<svg class="brand-mark" width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="6" cy="6" r="1.6"/><circle cx="14" cy="6" r="1.6"/><circle cx="6" cy="14" r="1.6"/><circle cx="14" cy="14" r="1.6"/></svg><span>NORAIL</span>';
            el.setAttribute('aria-label', 'Открыть системное меню');
            el.setAttribute('aria-haspopup', 'menu');
            el.addEventListener('click', () => void command('toggle_menu'));
            break;
        case 'workspaces':
            el.setAttribute('aria-label', 'Рабочие столы');
            for (let i = 0; i < 4; i++) {
                const b = document.createElement('button');
                b.className = 'desktop';
                b.title = `Рабочий стол ${i + 1}`;
                b.setAttribute('aria-label', b.title);
                b.innerHTML = '<span></span>';
                b.addEventListener('click', () => void command('switch_desktop', { index: i }));
                el.append(b);
            }
            break;
        case 'activeWindow':
            el.innerHTML = '<span class="window-sign" aria-hidden="true"></span><span class="window-title">—</span>';
            break;
        case 'rhythm':
            el.setAttribute('aria-label', 'Загрузка логических ядер CPU');
            break;
        case 'cpu':
        case 'ram':
            el.innerHTML = `${id === 'cpu' ? chip : memory}<span class="metric-name">${id.toUpperCase()}</span><span class="metric-value">—</span>`;
            break;
        case 'volume':
            el.innerHTML = `${speaker}<span class="metric-value">—</span>`;
            el.setAttribute('aria-label', 'Выключить звук');
            el.addEventListener('click', () => void command('toggle_mute'));
            break;
        case 'language':
            el.textContent = '—';
            el.title = 'Раскладка активного окна';
            break;
        case 'clock':
            el.setAttribute('aria-label', 'Открыть мини-пульт');
            el.setAttribute('aria-haspopup', 'dialog');
            el.addEventListener('click', () => void command('toggle_controls'));
            break;
    }
    elements.set(id, el);
    return el;
}
function bar() {
    elements.clear();
    const bar = document.createElement('div');
    bar.className = 'bar';
    for (const zone of ['left', 'center', 'right'] as const) {
        const el = document.createElement('div');
        el.className = `zone zone-${zone}`;
        el.dataset.zone = zone;
        if (zone === 'left')
            el.append(makeModule('brand'));
        for (const id of config.modules[zone])
            if (id !== 'brand')
                el.append(makeModule(id));
        bar.append(el);
    }
    bar.addEventListener('pointerdown', event => { if (!(event.target as Element).closest('.module-brand'))
        void command('close_menu'); });
    root.replaceChildren(bar);
    lastClock = '';
    renderData();
}
function controls() {
    root.innerHTML = `<section class="control-panel" role="dialog" aria-labelledby="panel-title">
    <header class="panel-head"><div class="panel-brand"><span class="status-dot" aria-hidden="true"></span>NORAIL <span class="version">/ 01</span></div><button class="close" id="close" aria-label="Закрыть пульт">${svg('<path d="m6 6 12 12M6 18 18 6"/>')}</button></header>
    <div class="time-display"><div id="panel-clock" class="panel-clock" aria-label="Текущее время"></div><div class="time-meta"><span id="date">—</span><span>LOCAL TIME</span></div></div>
    <div class="section-heading"><h1 id="panel-title">Мини-пульт</h1><span>НАСТРОЙКИ</span></div>
    <div class="settings">
      <div class="setting"><span id="theme-label">Тема</span><div class="segmented" role="group" aria-labelledby="theme-label"><button data-theme-choice="dark" aria-pressed="true">Тёмная</button><button data-theme-choice="light" aria-pressed="false">Светлая</button></div></div>
      <div class="setting"><label for="grid">Фоновая сетка <small>24 px</small></label><button class="switch" id="grid" role="switch" aria-label="Фоновая сетка 24 px" aria-checked="false"><span></span></button></div>
      <div class="setting"><span id="density-label">Плотность матрицы</span><div class="segmented density" role="group" aria-labelledby="density-label"><button data-density="1" aria-pressed="false">1</button><button data-density="2" aria-pressed="true">2</button><button data-density="3" aria-pressed="false">3</button></div></div>
      <div class="setting"><label for="reserve">Резерв места <small>AppBar</small></label><button class="switch" id="reserve" role="switch" aria-label="Резерв места AppBar" aria-checked="true"><span></span></button></div>
    </div>
    <p class="message" id="message" role="status" aria-live="polite">Изменения сохраняются автоматически</p>
    <footer class="panel-footer"><button id="open-config">Открыть config.json <span aria-hidden="true">↗</span></button><button id="quit">Выход ${svg('<path d="M9 5H4v14h5m5-14 7 7-7 7M8 12h13"/>')}</button></footer>
  </section>`;
    document.querySelector('#close')!.addEventListener('click', () => void command('close_controls'));
    document.querySelector('#open-config')!.addEventListener('click', () => void command('open_config'));
    document.querySelector('#quit')!.addEventListener('click', () => void command('quit'));
    document.querySelectorAll<HTMLButtonElement>('[data-theme-choice]').forEach(b => b.addEventListener('click', () => void save({ theme: b.dataset.themeChoice as Config['theme'] })));
    document.querySelectorAll<HTMLButtonElement>('[data-density]').forEach(b => b.addEventListener('click', () => void save({ matrixDensity: Number(b.dataset.density) })));
    document.querySelector('#grid')!.addEventListener('click', () => void save({ showGrid: !config.showGrid }));
    document.querySelector('#reserve')!.addEventListener('click', () => void save({ reserveAppBar: !config.reserveAppBar }));
    document.addEventListener('keydown', e => { if (e.key === 'Escape')
        void command('close_controls'); });
    lastClock = '';
    renderData();
}
async function save(patch: Partial<Config>) {
    if (saving)
        return;
    saving = true;
    const next = { ...config, ...patch };
    if (isTauri()) {
        try {
            await invoke('save_config', { config: next });
            applyConfig(next);
            message('Сохранено в config.json');
        }
        catch (e) {
            message(String(e));
        }
    }
    else {
        applyConfig(next);
        message('Предпросмотр. Сохранение доступно в приложении.');
    }
    saving = false;
}
function applyConfig(next: Config) {
    const rebuild = JSON.stringify(config.modules) !== JSON.stringify(next.modules);
    config = next;
    const html = document.documentElement;
    html.dataset.theme = config.theme;
    html.dataset.grid = String(config.showGrid);
    html.style.setProperty('--bar-height', `${config.height}px`);
    html.style.setProperty('--padding-x', `${config.paddingX}px`);
    html.style.setProperty('--gap', `${config.gap}px`);
    if (panel) {
        document.querySelectorAll<HTMLButtonElement>('[data-theme-choice]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.themeChoice === config.theme)));
        document.querySelectorAll<HTMLButtonElement>('[data-density]').forEach(b => b.setAttribute('aria-pressed', String(Number(b.dataset.density) === config.matrixDensity)));
        document.querySelector('#grid')?.setAttribute('aria-checked', String(config.showGrid));
        document.querySelector('#reserve')?.setAttribute('aria-checked', String(config.reserveAppBar));
        const open = document.querySelector<HTMLElement>('#open-config');
        if (open)
            open.title = configPath;
    }
    else if (surface === 'bar' && rebuild)
        bar();
    if (aboutPc)
        aboutPc.updateDensity(config.matrixDensity);
    lastClock = '';
    renderData();
}
function renderData() {
    if (launcher) launcher.clock(data.time);
    if (surface === 'launcher' || surface === 'menu' || surface === 'about')
        return;
    const clockKey = `${data.time}:${config.matrixDensity}`;
    if (panel) {
        if (lastClock !== clockKey) {
            const el = document.querySelector('#panel-clock');
            el?.replaceChildren(matrix(data.time || '——:——', config.matrixDensity));
            el?.setAttribute('aria-label', data.time || 'Время недоступно');
        }
        const date = document.querySelector('#date');
        if (date)
            date.textContent = data.date || '—';
    }
    else {
        for (const id of ['cpu', 'ram', 'volume'] as const) {
            const el = elements.get(id);
            const value = data[id];
            const node = el?.querySelector('.metric-value');
            if (node)
                node.textContent = value === null ? '—' : `${String(value).padStart(3, ' ')}%`;
        }
        const vol = elements.get('volume');
        if (vol) {
            vol.dataset.muted = String(data.muted === true);
            vol.setAttribute('aria-label', data.muted ? 'Включить звук' : 'Выключить звук');
            vol.title = data.volume === null ? 'Аудиоустройство недоступно' : `${data.volume}% · ${data.muted ? 'звук выключен' : 'нажмите для mute'}`;
        }
        const title = elements.get('activeWindow');
        const titleText = title?.querySelector('.window-title');
        if (titleText)
            titleText.textContent = data.title || '—';
        if (title)
            title.title = data.title;
        const language = elements.get('language');
        if (language)
            language.textContent = data.language || '—';
        const desktops = elements.get('workspaces');
        desktops?.querySelectorAll<HTMLButtonElement>('button').forEach((b, i) => { b.dataset.active = String(i === data.activeDesktop); b.setAttribute('aria-pressed', String(i === data.activeDesktop)); b.disabled = i >= data.desktopCount; b.title = i >= data.desktopCount ? `Стол ${i + 1} не создан · Win+Tab` : `Рабочий стол ${i + 1}`; });
        const rhythm = elements.get('rhythm');
        if (rhythm) {
            if (rhythm.children.length !== data.cores.length)
                rhythm.replaceChildren(...data.cores.map(() => document.createElement('i')));
            data.cores.forEach((v, i) => { (rhythm.children[i] as HTMLElement).style.height = `${Math.max(2, Math.round(v / 100 * 18))}px`; });
            rhythm.title = data.cores.map((v, i) => `${i + 1}: ${v}%`).join(' · ');
        }
        const clock = elements.get('clock');
        if (clock && lastClock !== clockKey) {
            clock.replaceChildren(matrix(data.time || '——:——', config.matrixDensity));
            clock.title = `${data.time || 'Время недоступно'} · Открыть мини-пульт`;
        }
    }
    lastClock = clockKey;
}
async function surfaceCommand<T = unknown>(name: string, args?: Record<string, unknown>): Promise<T> {
    if (!isTauri())
        throw new Error('Команда доступна в приложении Windows');
    return invoke<T>(name, args);
}
if (surface === 'launcher')
    launcher = mountLauncher(root,surfaceCommand);
else if (panel)
    controls();
else if (surface === 'menu')
    systemMenu = mountMenu(root, surfaceCommand);
else if (surface === 'about')
    aboutPc = mountAbout(root, surfaceCommand);
else
    bar();
if (isTauri()) {
    await listen<Snapshot>('system-updated', event => { data = event.payload; renderData(); });
    await listen<Config>('config-changed', event => { applyConfig(event.payload); if (panel)
        message('Изменения сохраняются автоматически'); });
    await listen<string>('config-error', event => message(event.payload));
    if (launcher) {
        await listen('launcher-opened',() => launcher?.open());
        await listen('launcher-closed',() => launcher?.close());
        await listen('launcher-indexed',() => void launcher?.refresh());
        window.addEventListener('focus',() => launcher?.focus());
        void launcher.refresh();
    }
    if (systemMenu) {
        await listen('menu-opened', () => systemMenu?.reset());
        await listen('menu-closed', () => systemMenu?.reset());
    }
    const boot = await command<Bootstrap>('bootstrap');
    if (boot) {
        data = boot.snapshot;
        configPath = boot.configPath;
        applyConfig(boot.config);
        if (boot.error)
            message(boot.error);
    }
    if (aboutPc)
        void aboutPc.load();
}
else {
    message('Системные данные доступны в приложении Windows. Запуск: npm run dev:app');
}
