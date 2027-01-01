import { matrix } from './matrix';
type Command = (name: string, args?: Record<string, unknown>) => Promise<unknown>;
export interface PcInfo {
    name: string;
    board: string;
    cpu: string;
    cpuMhz: number | null;
    gpus: {
        name: string;
        memoryBytes: number;
    }[];
    memoryBytes: number | null;
    memoryMhz: number[];
    memoryTypes: string[];
    edition: string;
    version: string;
    build: string;
    warnings: string[];
}
const groups = [
    [['about', 'Об этом ПК']],
    [['settings', 'Системные настройки'], ['store', 'Магазин приложений']],
    [['taskmgr', 'Диспетчер задач'], ['workshop', 'Мастерская']],
    [['sleep', 'Режим сна'], ['restart', 'Перезагрузить...'], ['shutdown', 'Выключить...']],
    [['lock', 'Заблокировать экран'], ['signout', 'Завершить сеанс...']],
] as const;
const confirmations: Record<string, string> = { restart: 'Перезагрузить сейчас', shutdown: 'Выключить сейчас', signout: 'Завершить сеанс' };
export function mountMenu(root: HTMLElement, command: Command) {
    root.innerHTML = '<section class="system-menu" aria-label="Системное меню"><header class="menu-head"><span class="status-dot" aria-hidden="true"></span><span>NORAIL</span><span class="menu-caption">СИСТЕМА</span></header><div class="menu-items" role="menu" aria-label="Системные команды"></div><p id="message" class="menu-message" role="status" aria-live="polite"></p></section>';
    const items = root.querySelector('.menu-items')!;
    let pending = '';
    let busy = false;
    function reset() { pending = ''; for (const row of items.querySelectorAll<HTMLElement>('.menu-row'))
        render(row, row.dataset.action!); }
    function render(row: HTMLElement, action: string) {
        const label = groups.flatMap(group => [...group]).find(item => item[0] === action)![1];
        row.replaceChildren();
        if (pending === action) {
            const confirm = document.createElement('button');
            confirm.className = 'confirm-action';
            confirm.textContent = confirmations[action];
            confirm.setAttribute('role', 'menuitem');
            const cancel = document.createElement('button');
            cancel.className = 'cancel-action';
            cancel.textContent = 'Отмена';
            cancel.setAttribute('role', 'menuitem');
            confirm.addEventListener('click', () => void perform(action, true));
            cancel.addEventListener('click', reset);
            row.append(confirm, cancel);
            confirm.focus();
        }
        else {
            const button = document.createElement('button');
            button.className = 'menu-action';
            button.setAttribute('role', 'menuitem');
            button.textContent = label;
            if (action in confirmations || action === 'sleep')
                button.classList.add('danger-action');
            const arrow = document.createElement('span');
            arrow.className = 'menu-arrow';
            arrow.setAttribute('aria-hidden', 'true');
            arrow.textContent = action in confirmations ? '···' : '↗';
            button.append(arrow);
            button.addEventListener('click', () => { if (action in confirmations) {
                pending = action;
                for (const other of items.querySelectorAll<HTMLElement>('.menu-row'))
                    render(other, other.dataset.action!);
            }
            else
                void perform(action, false); });
            row.append(button);
        }
    }
    async function perform(action: string, confirmed: boolean) {
        if (busy)
            return;
        busy = true;
        root.querySelectorAll<HTMLButtonElement>('.menu-items button').forEach(b => b.disabled = true);
        try {
            if (action === 'about')
                await command('show_about');
            else {
                await command('system_action', { action, confirmed });
                await command('close_menu');
            }
            reset();
        }
        catch (error) {
            const message = root.querySelector('#message');
            if (message)
                message.textContent = String(error);
        }
        finally {
            busy = false;
            root.querySelectorAll<HTMLButtonElement>('.menu-items button').forEach(b => b.disabled = false);
        }
    }
    groups.forEach((group, index) => {
        const section = document.createElement('div');
        section.className = 'menu-group';
        section.setAttribute('role', 'group');
        section.setAttribute('aria-label', `Группа ${index + 1}`);
        for (const [action] of group) {
            const row = document.createElement('div');
            row.className = 'menu-row';
            row.dataset.action = action;
            render(row, action);
            section.append(row);
        }
        items.append(section);
    });
    document.addEventListener('keydown', event => {
        if (event.key === 'Escape') {
            reset();
            void command('close_menu');
            event.preventDefault();
        }
        if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
            const buttons = [...items.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
            const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
            const next = event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1 : (index + (event.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length;
            buttons[next]?.focus();
            event.preventDefault();
        }
    });
    return { reset };
}
const unavailable = 'Не сообщено Windows';
const gb = (bytes: number) => new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 1 }).format(bytes / 1024 ** 3);
export function mountAbout(root: HTMLElement, command: Command) {
    root.innerHTML = '<section class="about-panel" role="dialog" aria-labelledby="pc-name" aria-describedby="pc-board"><header class="about-head"><button id="about-close" class="about-close" aria-label="Закрыть окно Об этом ПК"></button><span>ОБ ЭТОМ ПК</span><span class="about-edition">NORAIL</span></header><div class="monitor-art" aria-hidden="true"><svg width="164" height="96" viewBox="0 0 164 96" fill="none"><defs><pattern id="screen-dots" x="10" y="9" width="6" height="6" patternUnits="userSpaceOnUse"><circle cx="3" cy="3" r=".8" fill="currentColor"/></pattern></defs><rect x="1.5" y="1.5" width="161" height="73" rx="5" stroke="currentColor"/><rect x="9.5" y="9.5" width="145" height="57" rx="1" fill="url(#screen-dots)"/><path d="M72.5 75v14m19-14v14m-34 5.5h49M67 89.5h30l9.5 5H57.5l9.5-5Z" stroke="currentColor"/></svg></div><h1 id="pc-name" class="pc-name" aria-label="Имя компьютера"></h1><p id="pc-board" class="pc-board">Чтение характеристик Windows</p><dl class="spec-table"><div class="spec-row"><dt>Процессор</dt><dd id="pc-cpu">—</dd></div><div class="spec-row"><dt>Видеокарта</dt><dd id="pc-gpu">—</dd></div><div class="spec-row"><dt>Память</dt><dd id="pc-memory">—</dd></div><div class="spec-row"><dt>Система</dt><dd id="pc-system">—</dd></div></dl><footer class="about-footer"><button id="about-details">Подробнее <span aria-hidden="true">↗</span></button><p id="message" class="about-message" role="status" aria-live="polite"></p></footer></section>';
    let pc: PcInfo | undefined;
    let density = 2;
    const set = (selector: string, value: string) => { const node = root.querySelector<HTMLElement>(selector)!; node.textContent = value; node.title = value; };
    function update() {
        const name = root.querySelector<HTMLElement>('#pc-name')!;
        name.replaceChildren(matrix(pc?.name || '—', density));
        name.setAttribute('aria-label', pc?.name || 'Чтение имени компьютера');
        name.title = pc?.name || '';
        if (!pc)
            return;
        set('#pc-board', pc.board || unavailable);
        set('#pc-cpu', pc.cpu || unavailable);
        if (pc.cpuMhz) {
            const small = document.createElement('small');
            small.textContent = `${new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 2 }).format(pc.cpuMhz / 1000)} ГГц · максимальная частота`;
            root.querySelector('#pc-cpu')!.append(small);
        }
        const gpuText = pc.gpus.map(gpu => `${gpu.name} · ${gb(gpu.memoryBytes)} ГБ выделенной памяти`).join('\n');
        set('#pc-gpu', gpuText || unavailable);
        const memory = root.querySelector<HTMLElement>('#pc-memory')!;
        memory.replaceChildren();
        const amount = document.createElement('span');
        amount.className = 'memory-amount';
        amount.setAttribute('aria-label', pc.memoryBytes ? `${gb(pc.memoryBytes)} ГБ` : unavailable);
        amount.append(matrix(pc.memoryBytes ? gb(pc.memoryBytes) : '—', density), document.createTextNode(' ГБ'));
        memory.append(amount);
        const detail = document.createElement('small');
        detail.textContent = [pc.memoryMhz.length ? `${pc.memoryMhz.join(' / ')} МГц` : 'Частота не сообщена', pc.memoryTypes.join(' / ') || 'Тип не сообщён'].join(' · ');
        memory.append(detail);
        set('#pc-system', [pc.edition, pc.version ? `Версия ${pc.version}` : '', pc.build ? `Сборка ${pc.build}` : ''].filter(Boolean).join('\n') || unavailable);
        if (pc.warnings.length) {
            const message = root.querySelector<HTMLElement>('#message')!;
            message.textContent = 'Некоторые сведения недоступны';
            message.title = pc.warnings.join('\n');
        }
    }
    root.querySelector('#about-close')!.addEventListener('click', () => void command('close_about'));
    root.querySelector('#about-details')!.addEventListener('click', () => void command('system_action', { action: 'details', confirmed: false }));
    root.querySelector('.about-head')!.addEventListener('pointerdown', event => { if ((event as PointerEvent).button === 0 && !(event.target as Element).closest('button'))
        void command('drag_about'); });
    document.addEventListener('keydown', event => { if (event.key === 'Escape')
        void command('close_about'); });
    update();
    return { updateDensity(value: number) { density = value; update(); }, async load() { try {
            pc = await command('get_pc_info') as PcInfo;
            update();
        }
        catch (error) {
            set('#pc-board', 'Не удалось прочитать сведения');
            set('#message', String(error));
        } } };
}
