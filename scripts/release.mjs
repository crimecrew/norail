import { mkdir, copyFile } from 'node:fs/promises';
await mkdir('out/release', { recursive: true });
await copyFile('src-tauri/target/release/norail.exe', 'out/release/norail.exe');
await copyFile('config.json', 'out/release/config.json');
console.log('Portable build: out/release/norail.exe + config.json');
