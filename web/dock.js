// 아래 메뉴 숨기기. 켜 두면 메뉴가 아래로 내려가고, 마우스를 화면 아래로 가져가거나 손잡이를 누르면 올라온다
const $ = (id) => document.getElementById(id);
const KEY = 'anysky3d-tuck', WAIT = 700;

/** moved: 메뉴가 차지하는 높이가 바뀐 뒤에 부른다 */
export function createDock({ moved, toast }) {
  const dock = $('dock'), peek = $('peek'), button = $('tuck');
  let on = false, away = false, timer;
  try { on = localStorage.getItem(KEY) === '1'; } catch { /* 저장하지 못하는 브라우저에서는 켤 때마다 고른다 */ }

  function set(hide) {
    clearTimeout(timer);
    timer = 0;
    if (away === hide) return;
    away = hide;
    document.body.toggleAttribute('data-tucked', hide);
    peek.hidden = !hide;
    moved();
  }
  const later = (ms = WAIT) => { if (on && !away && !timer) timer = setTimeout(() => set(!dock.querySelector(':focus-visible')), ms); };
  const stay = () => { clearTimeout(timer); timer = 0; };
  /** 메뉴 자리(숨었을 때는 화면 맨 아래)에 있는지 */
  function near(e) {
    const half = dock.offsetWidth / 2 + 16, tall = away ? 64 : dock.offsetHeight + 46;
    return Math.abs(e.clientX - innerWidth / 2) < half && e.clientY > innerHeight - tall;
  }
  function watch(e) {
    if (!on) return;
    if (near(e)) { stay(); if (away && e.pointerType === 'mouse' && !e.buttons) set(false); } else if (!e.buttons || e.type === 'pointerdown') later();
  }
  // 지도를 끄는 동작은 아래로 전달되지 않을 수 있어 먼저 본다
  for (const k of ['pointermove', 'pointerdown', 'pointerup']) document.addEventListener(k, watch, { capture: true, passive: true });
  dock.addEventListener('focusin', stay);
  dock.addEventListener('focusout', (e) => { if (e.relatedTarget && !dock.contains(e.relatedTarget)) later(); });
  peek.addEventListener('click', () => { set(false); $('tabs').querySelector('[aria-pressed=true]')?.focus({ focusVisible: false }); });
  button.addEventListener('click', (e) => {
    on = !on;
    button.setAttribute('aria-pressed', String(on));
    try { if (on) localStorage.setItem(KEY, '1'); else localStorage.removeItem(KEY); } catch { /* 이번에만 쓴다 */ }
    if (!on) { stay(); return; }
    const touch = e.pointerType === 'touch' || matchMedia('(hover: none)').matches;
    toast(touch ? '메뉴를 내렸습니다. 아래의 시각을 누르면 다시 올라옵니다.' : '마우스가 벗어나면 메뉴가 내려갑니다. 화면 아래로 가져가면 다시 올라옵니다.');
    if (touch) set(true);
  });
  button.setAttribute('aria-pressed', String(on));
  // 손잡이에는 지금 시각을 보여 준다
  const tell = () => { $('peek-time').textContent = (document.body.dataset.mode === 'map' ? $('clock-time') : $('sky-clock')).textContent; };
  const see = new MutationObserver(tell);
  for (const id of ['clock-time', 'sky-clock']) see.observe($(id), { childList: true });
  see.observe(document.body, { attributes: true, attributeFilter: ['data-mode'] });
  later(2500); // 처음에는 잠깐 보여 준다
  return { height: () => (away ? peek.offsetHeight : dock.offsetHeight) };
}
