// 이어지는 지도: 보는 곳 둘레의 조각을 가까운 것부터 미리 받아 세운다.
import { ChunkMaker } from './engine/engine_web.js';
import { makeChunk } from './chunk.js';
import { makePhoto, photoWidth } from './photo.js';
import { tile } from './tiles.js';

/** 작업자 스레드를 띄운다. 막힌 곳에서는 화면 스레드에서 만든다. */
function createMaker(module) {
  let local, worker, next = 0;
  const waiting = new Map();
  const paper = (width, height) => Object.assign(document.createElement('canvas'), { width, height });
  const here = (job) => (job.photo ? makePhoto(job.photo, paper(job.photo.w, job.photo.h)) : makeChunk(local ??= new ChunkMaker(), job, paper(job.size, job.size)));
  const ready = new Promise((done) => {
    try {
      if (typeof OffscreenCanvas === 'undefined') throw new Error('OffscreenCanvas 없음');
      const url = URL.createObjectURL(new Blob([globalThis.BYEOT_WORKER], { type: 'text/javascript' }));
      worker = new Worker(url);
      const fail = () => {
        worker = null;
        done();
        for (const [, w] of waiting) w.no(new Error('작업자 스레드가 멈췄습니다'));
        waiting.clear();
      };
      worker.onerror = fail;
      worker.onmessage = ({ data }) => {
        if (data.broken) { fail(); return; }
        if (data.ready) { done(); return; }
        const w = waiting.get(data.id);
        waiting.delete(data.id);
        if (data.error) w?.no(new Error(data.error)); else w?.ok(data.r);
      };
      worker.postMessage({ module });
    } catch { worker = null; done(); }
  });
  return async (job) => {
    await ready;
    if (!worker) return here(job);
    return new Promise((ok, no) => {
      const id = next++;
      waiting.set(id, { ok, no });
      worker.postMessage({ ...job, id });
    });
  };
}

const RETRY = 10000;

/** sources: 위성사진 주소 목록. 앞의 것이 안 되면 다음 것을 쓰고, 모두 안 되면 그린 지면을 그대로 둔다 */
export function createStream({ engine, module, sources, onPhoto, onAdd, onIdle, onBusy }) {
  const coarse = matchMedia('(pointer: coarse)').matches;
  const base = coarse ? 1100 : 1500, size = coarse ? 1024 : 1536;
  const make = createMaker(module);
  const busy = new Set(), failed = new Map();
  let added = false, timer;

  // ---- 위성사진 ----
  let rest = 0;
  const off = new Set();
  async function photo(box, zoom) {
    if (performance.now() < rest) return null;
    for (const s of sources()) {
      if (off.has(s.url)) continue;
      const z = Math.min(zoom, s.max), w = photoWidth(box, z), h = Math.ceil((w * (box[3] - box[1])) / (box[2] - box[0]));
      try { const img = await make({ photo: { box, zoom: z, url: s.url, w, h } }); onPhoto(s.name); return img; } catch { off.add(s.url); }
    }
    // 인터넷이 끊겼거나 서버가 쉬는 중이면 잠시 뒤에 다시 물어본다
    off.clear();
    rest = performance.now() + 30000;
    return null;
  }
  async function dress(x, y) {
    const img = await photo([x, y, x + 1, y + 1], 16);
    if (!img) return;
    await new Promise((r) => requestAnimationFrame(r));
    if (sources().length && engine.set_chunk_image(x, y, img, true)) onAdd();
    img.close?.();
  }

  async function load(x, y) {
    const key = `${x}/${y}`;
    busy.add(key);
    try {
      const around = [-1, 0, 1].flatMap((j) => [-1, 0, 1].map((i) => [x + i, y + j]));
      const [pbf, own, ...rest] = await Promise.allSettled([tile('vector', [x, y]), tile('dem', [x, y]), ...around.map((t) => tile('dem', t))]);
      // 제 땅 높이를 모르면 옆과 높이가 어긋나므로 세우지 않는다
      for (const r of [pbf, own]) if (r.status === 'rejected') throw r.reason;
      const dems = around.flatMap((t, i) => (rest[i].status === 'fulfilled' ? [[...t, rest[i].value]] : []));
      const c = await make({ x, y, pbf: pbf.value, dems, size });
      // 여러 조각이 한꺼번에 올라가 화면이 멈칫하지 않게 한 장면에 하나씩 올린다
      await new Promise((r) => requestAnimationFrame(r));
      engine.add_chunk(x, y, ...c.arrays);
      engine.set_chunk_image(x, y, c.image, false);
      c.image.close?.();
      dress(x, y);
      failed.delete(key);
      added = true;
      onAdd();
    } catch (e) {
      failed.set(key, { at: performance.now(), n: (failed.get(key)?.n ?? 0) + 1 });
    } finally {
      busy.delete(key);
      update();
    }
  }

  /** 움직인 뒤에 부른다. 필요한 조각을 셋까지 함께 받는다. */
  function update() {
    const w = engine.want_chunks(base), now = performance.now();
    let left = 0, again = false;
    for (let i = 0; i < w.length; i += 2) {
      const key = `${w[i]}/${w[i + 1]}`, f = failed.get(key);
      if (busy.has(key)) { left++; continue; }
      if (f && now - f.at < RETRY) { again ||= f.n < 4; continue; }
      left++;
      if (busy.size < 3) load(w[i], w[i + 1]);
    }
    clearTimeout(timer);
    if (again) timer = setTimeout(update, RETRY);
    onBusy(left);
    if (!left && added) { added = false; onIdle(); }
  }
  addEventListener('online', () => { failed.clear(); rest = 0; update(); });
  return { update, photo, reset: () => { engine.drop_chunks(); off.clear(); rest = 0; update(); } };
}
