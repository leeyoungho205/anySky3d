import init, { ChunkMaker } from './engine/engine_web.js';
import { makeChunk } from './chunk.js';
import { makePhoto } from './photo.js';

let maker;
onmessage = async ({ data }) => {
  if (data.module) {
    maker = init({ module_or_path: data.module }).then(() => new ChunkMaker());
    maker.then(() => postMessage({ ready: true }), (e) => postMessage({ broken: String(e) }));
    return;
  }
  if (data.photo) {
    try {
      const image = (await makePhoto(data.photo, new OffscreenCanvas(data.photo.w, data.photo.h))).transferToImageBitmap();
      postMessage({ id: data.id, r: image }, [image]);
    } catch (e) { postMessage({ id: data.id, error: String(e?.message ?? e) }); }
    return;
  }
  try {
    const r = makeChunk(await maker, data, new OffscreenCanvas(data.size, data.size));
    r.image = r.image.transferToImageBitmap();
    postMessage({ id: data.id, r }, [r.image, ...r.arrays.map((a) => a.buffer)]);
  } catch (e) { postMessage({ id: data.id, error: String(e?.message ?? e) }); }
};
