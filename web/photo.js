// 위성사진: 웹 메르카토르 타일을 받아 한 장으로 잇는다. 작업자 스레드에서 돌아 화면을 멈추지 않는다.
// 사진은 화면에 보이는 만큼만 받고, 저장하거나 3D 파일에 넣지 않는다.

/** box: z14 타일 좌표 [x0, y0, x1, y1]. 그 안을 zoom단계 타일로 채운 너비(px) */
export const photoWidth = (box, zoom) => Math.ceil((box[2] - box[0]) * 2 ** (zoom - 14) * 256);

async function get(url) {
  const r = await fetch(url, { signal: AbortSignal.timeout(12000) });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return createImageBitmap(await r.blob());
}

/** 거친 사진을 먼저 깔고 그 위에 고운 사진을 덮어, 몇 장을 못 받아도 구멍이 없게 한다 */
export async function makePhoto({ box, zoom, url }, canvas) {
  const g = canvas.getContext('2d', { alpha: false }), base = Math.min(zoom, 15);
  const layer = async (z) => {
    const k = 2 ** (z - 14), [x0, y0, x1, y1] = box.map((v) => v * k), sx = canvas.width / (x1 - x0), sy = canvas.height / (y1 - y0);
    const jobs = [];
    for (let y = Math.floor(y0); y < y1; y++) for (let x = Math.floor(x0); x < x1; x++) {
      jobs.push(get(url.replace('{z}', z).replace('{x}', x).replace('{y}', y)).then((img) => {
        // 이웃과 맞닿게 정수 픽셀로 맞춘다
        const l = Math.round((x - x0) * sx), t = Math.round((y - y0) * sy);
        return { img, l, t, w: Math.round((x + 1 - x0) * sx) - l, h: Math.round((y + 1 - y0) * sy) - t };
      }));
    }
    return Promise.allSettled(jobs);
  };
  const draw = (list) => { for (const { value: v } of list) if (v) { g.drawImage(v.img, v.l, v.t, v.w, v.h); v.img.close(); } };
  const [rough, fine] = await Promise.all([layer(base), zoom > base ? layer(zoom) : []]);
  const bad = rough.find((r) => r.status === 'rejected');
  if (bad && (zoom === base || fine.some((r) => r.status === 'rejected'))) throw bad.reason;
  draw(rough); draw(fine);
  return canvas;
}
