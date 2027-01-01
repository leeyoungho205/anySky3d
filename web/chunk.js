// 둘레 지도 조각 하나를 만든다. 작업자 스레드에서 돌고, 그게 안 되는 브라우저에서는 화면 스레드에서 돈다.
import { paintGround } from './ground.js';

/** dems: [x, y, PNG 바이트] 목록. 이웃 타일까지 있어야 이음새가 맞는다. */
export function makeChunk(maker, { x, y, pbf, dems, size }, canvas) {
  for (const [i, j, png] of dems) if (!maker.has_dem(i, j)) maker.add_dem(i, j, png);
  const d = maker.make(x, y, pbf);
  try {
    return {
      x, y, arrays: [d.terrain_vertices(), d.terrain_indices(), d.building_vertices(), d.building_indices(), d.heights(), d.roofs()],
      image: paintGround(d, d.size() / 2, size, canvas),
    };
  } finally { d.free(); }
}
