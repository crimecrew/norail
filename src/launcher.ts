import { matrix } from './matrix';
import './launcher.css';
type Command = <T = unknown>(name: string, args?: Record<string, unknown>) => Promise<T>;
interface Item { id: string; name: string; detail: string; kind: string; confirm: boolean }
interface Results { items: Item[]; status: string; count: number }
const icon = (kind: string) => {
    const paths: Record<string,string> = { app: '<rect x="3.5" y="3.5" width="17" height="17" rx="3"/><path d="M3.5 9h17M9 9v11"/>', action: '<path d="m5 6 6 6-6 6m9 0h5"/>', calc: '<rect x="4.5" y="2.5" width="15" height="19" rx="2"/><path d="M8 7h8M8 12h2m4 0h2m-8 5h2m4 0h2"/>', web: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c5 5 5 13 0 18-5-5-5-13 0-18Z"/>', search: '<circle cx="10" cy="10" r="6.5"/><path d="m15 15 6 6"/>' };
    return `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">${paths[kind] || paths.app}</svg>`;
};
export function mountLauncher(root: HTMLElement, command: Command) {
    root.setAttribute('aria-label','Поиск NORAIL');
    root.innerHTML = `<section class="launcher" role="dialog" aria-label="Поиск приложений и команд"><header class="launcher-head"><span>NORAIL <span class="launcher-head-label">/ ПОИСК</span></span><i class="launcher-dot" aria-hidden="true"></i></header><div class="launcher-input-row">${icon('search')}<input id="launcher-query" type="text" placeholder="Приложения, команды, вычисления…" aria-label="Поисковый запрос" role="combobox" aria-autocomplete="list" aria-controls="launcher-results" aria-expanded="true" autocomplete="off" spellcheck="false" maxlength="256"><span class="launcher-clock" aria-label="Текущее время"></span><kbd>esc</kbd></div><div class="launcher-result-area"><div id="launcher-results" role="listbox" aria-label="Результаты поиска"></div><p class="launcher-empty" hidden>Нет совпадений</p></div><footer class="launcher-footer"><p class="launcher-status" role="status" aria-live="polite"></p><div class="launcher-confirm" hidden><span>Подтвердить действие?</span><button class="launcher-confirm-yes">Подтвердить ↵</button><button class="launcher-confirm-no">Отмена</button></div><span class="launcher-keys">↑↓ <span>выбор</span> ↵ <span>открыть</span></span></footer></section>`;
    const input = root.querySelector<HTMLInputElement>('#launcher-query')!;
    const list = root.querySelector<HTMLElement>('#launcher-results')!;
    const status = root.querySelector<HTMLElement>('.launcher-status')!;
    const empty = root.querySelector<HTMLElement>('.launcher-empty')!;
    const confirm = root.querySelector<HTMLElement>('.launcher-confirm')!;
    let items: Item[] = [];
    let selected = 0;
    let revision = 0;
    let pending = false;
    let busy = false;
    let confirming: Item | undefined;
    let currentQuery = '';
    let clockKey = '';
    function clock(time?: string) {
        const date = new Date();
        const value = time && /^\d{2}:\d{2}$/.test(time) ? time : `${String(date.getHours()).padStart(2,'0')}:${String(date.getMinutes()).padStart(2,'0')}`;
        if (value === clockKey) return;
        clockKey = value;
        const node = root.querySelector<HTMLElement>('.launcher-clock')!;
        node.replaceChildren(matrix(value,1));
        node.setAttribute('aria-label',value);
    }
    function cancel() { confirming = undefined; confirm.hidden = true; status.hidden = false; }
    function choose(at: number, scroll = true) {
        selected = at; cancel();
        list.querySelectorAll<HTMLElement>('[role=option]').forEach((row,i) => row.setAttribute('aria-selected',String(i === selected)));
        if (items[selected]) { input.setAttribute('aria-activedescendant',`launcher-option-${selected}`); if (scroll) list.children[selected]?.scrollIntoView({ block:'nearest' }); }
        else input.removeAttribute('aria-activedescendant');
    }
    async function search() {
        const token = ++revision;
        pending = true; cancel();
        const query = input.value;
        list.setAttribute('aria-busy','true');
        try {
            const result = await command<Results>('launcher_query',{ query });
            if (token !== revision) return;
            items = result.items; currentQuery = query;
            list.replaceChildren(...items.map((item,i) => {
                const row = document.createElement('div'); row.className = 'launcher-result'; row.id = `launcher-option-${i}`; row.setAttribute('role','option'); row.setAttribute('aria-selected','false');
                const mark = document.createElement('span'); mark.className = 'launcher-result-icon'; mark.innerHTML = icon(item.kind);
                const text = document.createElement('span'); text.className = 'launcher-result-text';
                const title = document.createElement('span'); title.className = 'launcher-result-name'; title.textContent = item.name; title.title = item.name;
                const detail = document.createElement('span'); detail.className = 'launcher-result-detail'; detail.textContent = item.detail; text.append(title,detail); row.append(mark,text);
                if (i < 5) { const key = document.createElement('kbd'); key.textContent = `Alt+${i+1}`; row.append(key); }
                row.addEventListener('pointerenter',() => { if (!busy && !pending) choose(i,false); });
                row.addEventListener('pointerdown',event => event.preventDefault());
                row.addEventListener('click',() => { choose(i,false); void activate(false); });
                return row;
            }));
            empty.hidden = items.length > 0; empty.textContent = query.trim() ? 'Нет совпадений' : result.count ? 'Нет совпадений' : 'Меню «Пуск» пока пусто';
            status.textContent = result.status; status.title = result.status; list.scrollTop = 0; choose(0,false);
        } catch (error) { if (token === revision) { items = []; list.replaceChildren(); status.textContent = String(error); empty.hidden = true; } }
        finally { if (token === revision) { pending = false; list.setAttribute('aria-busy','false'); } }
    }
    async function activate(confirmed: boolean) {
        if (pending || busy || currentQuery !== input.value || !items[selected]) return;
        const item = items[selected];
        if (item.confirm && (!confirmed || confirming?.id !== item.id)) { confirming = item; confirm.hidden = false; status.hidden = true; confirm.querySelector('span')!.textContent = `${item.name}?`; return; }
        busy = true;
        try { await command('launcher_activate',{ query:currentQuery, id:item.id, confirmed:item.confirm && confirmed }); cancel(); }
        catch (error) { cancel(); status.textContent = String(error); status.title = String(error); }
        finally { busy = false; }
    }
    input.addEventListener('input',() => { if (!busy) void search(); });
    input.addEventListener('compositionend',() => void search());
    document.addEventListener('keydown',event => {
        if (event.isComposing || event.keyCode === 229) return;
        if (event.key === 'Escape') { event.preventDefault(); cancel(); void command('close_launcher'); return; }
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') { event.preventDefault(); if (!pending && !busy && items.length) choose((selected + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length); return; }
        if (event.altKey && !event.ctrlKey && !event.metaKey && /^Digit[1-5]$/.test(event.code)) { event.preventDefault(); const at = Number(event.code.slice(-1))-1; if (!pending && !busy && items[at]) { choose(at); void activate(false); } return; }
        if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) { event.preventDefault(); if (!event.repeat) void activate(!!confirming); }
    });
    confirm.querySelector('button.launcher-confirm-yes')!.addEventListener('click',() => void activate(true));
    confirm.querySelector('button.launcher-confirm-no')!.addEventListener('click',() => { cancel(); input.focus(); });
    clock();
    const timer = setInterval(() => clock(),1000);
    window.addEventListener('unload',() => clearInterval(timer),{ once:true });
    return { clock, refresh: search, open() { busy = false; input.value = ''; void search(); input.focus({ preventScroll:true }); }, close() { ++revision; pending = false; cancel(); input.value = ''; }, focus() { input.focus({ preventScroll:true }); } };
}
