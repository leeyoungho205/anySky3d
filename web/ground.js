// 지면 그림: 엔진이 넘겨준 도형을 캔버스에 칠한다. 색과 폭은 여기서만 정한다.
const FILL = {
  1: '#ece5d6', 2: '#e8e4e0', 3: '#cfe0b9', 4: '#b6d0a2', 5: '#c3dbac', 6: '#c9dcc4', 7: '#ece2c0', 10: '#a4c8e4', 20: '#efece6',
};
// [색, 폭(m)]
const LINE = {
  11: ['#a4c8e4', 6], 21: ['#f4f1ea', 2], 22: ['#ffffff', 4], 23: ['#ffffff', 7.5], 24: ['#fdf6e3', 15], 25: ['#f9e6b8', 19], 26: ['#a9a9ad', 3],
};

/** src: 도형을 가진 엔진이나 조각. canvas를 주지 않으면 새로 만든다. */
export function paintGround(src, half, size, canvas) {
  if (!canvas) {
    canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
  }
  const g = canvas.getContext('2d');
  g.fillStyle = '#e3e0d8';
  g.fillRect(0, 0, size, size);
  g.lineCap = g.lineJoin = 'round';
  const px = size / (2 * half);
  const idx = src.ground_index();
  const pts = src.ground_points();
  const lines = [];
  for (let i = 0, p = 0; i < idx.length;) {
    const code = idx[i++], parts = idx[i++];
    const path = new Path2D();
    for (let k = 0; k < parts; k++) {
      const n = idx[i++];
      for (let j = 0; j < n; j++, p += 2) path[j ? 'lineTo' : 'moveTo'](pts[p] * size, pts[p + 1] * size);
      if (FILL[code]) path.closePath();
    }
    if (FILL[code]) {
      g.fillStyle = FILL[code];
      g.fill(path, 'evenodd');
    } else if (LINE[code]) lines.push([code, path]);
  }
  // 도로는 테두리를 먼저 모두 긋고 속을 채워야 교차로가 이어져 보인다
  for (const [code, path] of lines) {
    if (code < 22 || code > 25) continue;
    g.strokeStyle = '#cdc8bd';
    g.lineWidth = LINE[code][1] * px + 2;
    g.stroke(path);
  }
  for (const [code, path] of lines) {
    [g.strokeStyle, g.lineWidth] = [LINE[code][0], Math.max(1, LINE[code][1] * px)];
    g.stroke(path);
  }
  return canvas;
}
