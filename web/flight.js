// 지도와 하늘 사이, 하늘 화면끼리의 시점 전환. 지도에서는 "보는 자리"로 내려앉아 고개를 들고, 하늘에서는 그 자리에서 떠오른다.
// 하늘 화면끼리는 시각이 흐르는 가운데 고개를 돌린다.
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
  /** 도착하지 않고 그 자리에서 멈춘다 */
  const cut = () => finish?.(true);

  /** time 동안 장면마다 scene(0~1)을 부르고, 다 왔거나 건너뛰면 arrive를 부른다 */
  function play(time, scene, arrive) {
    return new Promise((done) => {
      let went = 0, last = 0;
      const end = (cut) => {
        cancelAnimationFrame(frame);
        finish = null;
        try { if (!cut) arrive(); } finally { done(); }
      };
      const step = (t) => {
        // 느린 기기에서 한 장면이 오래 걸려도 길을 건너뛰지 않는다
        went += last ? Math.min(120, t - last) : 0;
        last = t;
        if (went >= time) { end(); return; }
        scene(went / time);
        frame = requestAnimationFrame(step);
      };
      finish = end;
      scene(0);
      frame = requestAnimationFrame(step);
    });
  }
  /** toSky면 내려앉고, 아니면 떠오른다. 도착하면 끝난다 */
  function run(toSky) {
    skip();
    document.body.dataset.fly = toSky ? 'down' : 'up';
    const going = play(toSky ? DOWN : UP, (k) => draw(engine.fly(toSky ? k : 1 - k)), () => {
      if (toSky) { draw(engine.fly(1)); freeze(); }
      engine.land();
      document.body.removeAttribute('data-fly');
      draw();
      if (toSky) thaw();
    });
    if (!toSky) thaw(600);
    return going;
  }
  /** 하늘 화면을 바꾼다. 덮어 둔 옛 화면을 걷으며 move(0~1)로 고개를 돌리고 land()로 맺는다 */
  function turn({ time, move, land }) {
    skip();
    document.body.dataset.turn = '';
    const going = play(time, (k) => { move(k); draw(); }, () => {
      document.body.removeAttribute('data-turn');
      land();
      draw();
    });
    thaw(600);
    return going;
  }
  return { run, turn, cut, skip, freeze, get on() { return !!finish; } };
}
