// 지도와 하늘 사이의 시점 전환. 지도에서는 "보는 자리"로 내려앉아 고개를 들고, 하늘에서는 그 자리에서 떠오른다.
// 내려앉는 동안은 지도의 햇빛으로 땅을 보여 주고, 다 와서 하늘빛으로 서서히 바꾼다.
const DOWN = 3000, UP = 2600, FADE = 800;

export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/** paint(veil): 지금 화면을 veil에 그대로 옮겨 그린다. draw(거리): 한 장면을 그린다 */
export function createFlight({ engine, veil, paint, draw }) {
  let frame = 0, finish = null;

  /** 지금 화면을 사진처럼 덮어 둔다 */
  function freeze() {
    for (const a of veil.getAnimations()) a.cancel();
    paint(veil);
    veil.hidden = false;
  }
  function thaw(ms = FADE) {
    const a = veil.animate([{ opacity: 1 }, { opacity: 0 }], { duration: ms, easing: 'ease-in-out' });
    const off = () => { veil.hidden = true; veil.width = veil.height = 0; };
    a.onfinish = off;
  }
  /** 나는 동안 화면을 건드리면 바로 도착한다 */
  const skip = () => finish?.();

  /** toSky면 내려앉고, 아니면 떠오른다. 도착하면 끝난다 */
  function run(toSky) {
    skip();
    return new Promise((done) => {
      let went = 0, last = 0;
      const time = toSky ? DOWN : UP, at = (k) => (toSky ? k : 1 - k);
      const end = () => {
        cancelAnimationFrame(frame);
        finish = null;
        if (toSky) { draw(engine.fly(1)); freeze(); }
        engine.land();
        document.body.removeAttribute('data-fly');
        draw();
        if (toSky) thaw();
        done();
      };
      const step = (t) => {
        // 느린 기기에서 한 장면이 오래 걸려도 길을 건너뛰지 않는다
        went += last ? Math.min(120, t - last) : 0;
        last = t;
        if (went >= time) { end(); return; }
        draw(engine.fly(at(went / time)));
        frame = requestAnimationFrame(step);
      };
      finish = end;
      document.body.dataset.fly = toSky ? 'down' : 'up';
      draw(engine.fly(at(0)));
      if (!toSky) thaw(600);
      frame = requestAnimationFrame(step);
    });
  }
  return { run, skip, freeze, get on() { return !!finish; } };
}
