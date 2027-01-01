// 마우스·손가락·키보드 조작. 지도 앱과 같은 방식(끌면 이동)을 따른다.
export function bindGestures(el, h) {
  // 손가락이 닿아 있는 동안에는 무거운 일을 미룬다
  h.held = () => pts.size > 0;
  const pts = new Map();
  let start = null, moved = false, rotate = false;
  const xy = (e) => ({ x: e.clientX, y: e.clientY });

  el.addEventListener('pointerdown', (e) => {
    el.setPointerCapture(e.pointerId);
    pts.set(e.pointerId, xy(e));
    if (pts.size === 1) {
      start = xy(e); moved = false;
      rotate = e.button === 2 || e.button === 1 || e.ctrlKey || e.shiftKey;
    } else moved = true;
  });

  el.addEventListener('pointermove', (e) => {
    const old = pts.get(e.pointerId);
    if (!old) return;
    const now = xy(e);
    const H = el.clientHeight;
    if (pts.size === 1) {
      if (!moved && Math.hypot(now.x - start.x, now.y - start.y) < 6) return;
      moved = true;
      const dx = now.x - old.x, dy = now.y - old.y;
      if (rotate) h.orbit(dx * 0.3, dy * 0.25); else h.pan(dx / H, dy / H);
    } else if (pts.size === 2) {
      const other = [...pts].find(([id]) => id !== e.pointerId)[1];
      const a = { x: old.x - other.x, y: old.y - other.y }, b = { x: now.x - other.x, y: now.y - other.y };
      h.zoom(Math.hypot(a.x, a.y) / Math.max(1, Math.hypot(b.x, b.y)));
      let turn = (Math.atan2(b.y, b.x) - Math.atan2(a.y, a.x)) * 180 / Math.PI;
      if (turn > 180) turn -= 360; else if (turn < -180) turn += 360;
      // 두 손가락을 함께 위아래로 밀면 기울기
      h.orbit(-turn, (now.y - old.y) * 0.12);
      h.pan((now.x - old.x) / 2 / H, 0);
    }
    pts.set(e.pointerId, now);
  });

  const up = (e) => {
    if (!pts.delete(e.pointerId)) return;
    if (e.type === 'pointerup' && !moved && !rotate && pts.size === 0) {
      const r = el.getBoundingClientRect();
      h.tap((e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height);
    }
    if (pts.size === 1) start = [...pts.values()][0];
  };
  el.addEventListener('pointerup', up);
  el.addEventListener('pointercancel', up);
  el.addEventListener('contextmenu', (e) => e.preventDefault());
  el.addEventListener('wheel', (e) => {
    e.preventDefault();
    h.zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaY * (e.deltaMode ? 20 : 1))) * 0.0025));
  }, { passive: false });

  const keys = {
    ArrowLeft: () => h.arrow(-1, 0), ArrowRight: () => h.arrow(1, 0), ArrowUp: () => h.arrow(0, 1), ArrowDown: () => h.arrow(0, -1),
    w: () => h.arrow(0, 1), s: () => h.arrow(0, -1), a: () => h.arrow(-1, 0), d: () => h.arrow(1, 0),
    '+': () => h.zoom(0.88), '=': () => h.zoom(0.88), '-': () => h.zoom(1.14),
    q: () => h.orbit(-8, 0), e: () => h.orbit(8, 0), r: () => h.orbit(0, 5), f: () => h.orbit(0, -5),
  };
  el.addEventListener('keydown', (e) => {
    const f = keys[e.key] ?? keys[e.key.toLowerCase()];
    if (f && !e.metaKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); f(); }
  });
  el.addEventListener('keyup', () => h.release());
  el.addEventListener('blur', () => h.release());
}
