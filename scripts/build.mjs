// Rust → WASM → 화면 코드와 묶어 index.html 한 파일로 만든다.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import binaryen from 'binaryen';
import { build } from 'esbuild';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const at = (...p) => join(root, ...p);
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: 'inherit' });

run('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'engine-web']);
run('wasm-bindgen', ['--target', 'web', '--no-typescript', '--out-dir', at('web/engine'), at('target/wasm32-unknown-unknown/release/engine_web.wasm')]);

const wasmPath = at('web/engine/engine_web_bg.wasm');
const mod = binaryen.readBinary(readFileSync(wasmPath));
// 요즘 브라우저가 모두 지원하는 기능만 켠다
const F = binaryen.Features;
mod.setFeatures(F.BulkMemory | F.BulkMemoryOpt | F.MutableGlobals | F.SignExt | F.NontrappingFPToInt | F.ReferenceTypes | F.Multivalue);
binaryen.setOptimizeLevel(2);
binaryen.setShrinkLevel(1);
mod.optimize();
const wasm = Buffer.from(mod.emitBinary());

const bundle = async (file) => (await build({
  entryPoints: [at(file)], bundle: true, minify: true, format: 'iife', write: false, target: 'es2022',
  define: { 'import.meta.url': '""' },
})).outputFiles[0].text;
const [js, worker] = await Promise.all([bundle('web/main.js'), bundle('web/worker.js')]);
const css = await build({ entryPoints: [at('web/style.css')], minify: true, write: false });

const sample = {};
if (existsSync(at('data/sample'))) {
  for (const f of readdirSync(at('data/sample'))) {
    const raw = readFileSync(at('data/sample', f));
    sample[f] = (f.endsWith('.pbf') ? gzipSync(raw, { level: 9 }) : raw).toString('base64');
  }
}
const safe = (s) => s.replaceAll('</script', '<\\/script');
const html = readFileSync(at('web/index.html'), 'utf8')
  .replace('<!--STYLE-->', () => `<style>${css.outputFiles[0].text}</style>`)
  .replace('<!--SCRIPT-->', () => `<script>BYEOT_WASM=${JSON.stringify(wasm.toString('base64'))};BYEOT_SAMPLE=${JSON.stringify(sample)};BYEOT_WORKER=${safe(JSON.stringify(worker))}</script>\n<script>${safe(js)}</script>`);
writeFileSync(at('index.html'), html);
const kb = (n) => `${Math.round(n / 1024)} KB`;
console.log(`WASM ${kb(wasm.length)} (gzip ${kb(gzipSync(wasm).length)}), index.html ${kb(html.length)} (gzip ${kb(gzipSync(html).length)})`);
