import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { createServer } from 'node:http';
import path from 'node:path';
import { chromium } from 'playwright-core';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
const root = path.resolve('out/layout-shift');
const dir = path.join(root, 'system-compare');
await mkdir(dir, { recursive: true });
const { rows } = JSON.parse(await readFile(path.join(root, 'system-after/report.json'), 'utf8'));
const run = promisify(execFile);
const ffmpeg = path.join(process.env.LOCALAPPDATA, 'ms-playwright/ffmpeg-1013/ffmpeg-win64.exe');
for (const row of rows)
    for (const label of ['before', 'after'])
        for (const [frame, time] of [3.8, 5.2].entries()) {
            await run(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-y', '-ss', String(time), '-i', path.join(root, 'system-' + label, row.name + '.webm'), '-frames:v', '1', '-update', '1', path.join(dir, row.name + '-' + label + '-' + frame + '.png')], { windowsHide: true });
        }
const html = '<!doctype html><html lang="ru"><meta charset="utf-8"><title>NORAIL · сравнение компоновки</title><style>body{margin:24px;background:#141414;color:#f5f5f7;font:14px monospace}section{margin-bottom:32px}h2{font-size:14px}button{font:inherit}article{display:flex;gap:16px}figure{margin:0;width:48%}video{display:block;width:100%;max-height:70vh}figcaption{padding:8px 0}</style><h1>До / после · холодная загрузка</h1>' + rows.map(row => '<section id="' + row.name + '"><h2>' + row.name + '</h2><button>Воспроизвести синхронно</button><article>' + ['before', 'after'].map(label => '<figure><figcaption>' + label + '</figcaption><video controls preload="metadata" src="../system-' + label + '/' + row.name + '.webm"></video></figure>').join('') + '</article></section>').join('') + '<script>for(const section of document.querySelectorAll("section"))section.querySelector("button").onclick=()=>{for(const video of section.querySelectorAll("video")){video.currentTime=0;video.play();}}</script></html>';
await writeFile(path.join(dir, 'index.html'), html);
const server = createServer(async (req, res) => { try {
    const file = path.resolve(root, '.' + decodeURIComponent(new URL(req.url, 'http://local').pathname));
    if (!file.startsWith(root + path.sep))
        throw Error();
    const data = await readFile(file);
    res.setHeader('Content-Type', file.endsWith('.webm') ? 'video/webm' : file.endsWith('.png') ? 'image/png' : 'text/html; charset=utf-8');
    res.end(data);
}
catch {
    res.statusCode = 404;
    res.end();
} });
await new Promise(resolve => server.listen(1422, '127.0.0.1', resolve));
const browser = await chromium.launch({ channel: 'msedge', headless: true });
try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    await page.goto('http://127.0.0.1:1422/system-compare/index.html');
    for (const row of rows) {
        const canvas = await page.evaluate(async (name) => {
            const pictures = [];
            for (let frame = 0; frame < 2; frame++)
                for (const label of ['before', 'after']) {
                    const picture = new Image();
                    picture.src = name + '-' + label + '-' + frame + '.png';
                    await picture.decode();
                    pictures.push(picture);
                }
            const width = Math.min(520, pictures[0].naturalWidth);
            const height = Math.round(pictures[0].naturalHeight * width / pictures[0].naturalWidth);
            const canvas = document.createElement('canvas');
            canvas.id = 'frames';
            canvas.width = width * 2 + 16;
            canvas.height = (height + 28) * 2;
            const ctx = canvas.getContext('2d');
            ctx.fillStyle = '#141414';
            ctx.fillRect(0, 0, canvas.width, canvas.height);
            ctx.font = '12px monospace';
            for (const [index, time] of [3.8, 5.2].entries()) {
                for (let column = 0; column < 2; column++) {
                    ctx.fillStyle = '#f5f5f7';
                    ctx.fillText((column ? 'AFTER' : 'BEFORE') + ' · ' + time + 's', column * (width + 16), index * (height + 28) + 18);
                    ctx.drawImage(pictures[index * 2 + column], column * (width + 16), index * (height + 28) + 28, width, height);
                }
            }
            document.querySelector('#frames')?.remove();
            document.body.prepend(canvas);
            return { width: canvas.width, height: canvas.height };
        }, row.name);
        await page.locator('#frames').screenshot({ path: path.join(dir, row.name + '.png') });
        console.log(row.name + ' ' + canvas.width + 'x' + canvas.height);
    }
}
finally {
    await browser.close();
    await new Promise(resolve => server.close(resolve));
}
