// 브라우저 시험: npm run build 뒤에 node tests/e2e.mjs
// 인터넷을 막고 앱에 든 예시 구역만으로 돌린다. Playwright가 전역에 있어야 한다.
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const require = createRequire(import.meta.url);
let pw;
try { pw = require('playwright'); } catch { pw = require(`${execSync('npm root -g').toString().trim()}/playwright`); }
const URL_ = new URL('../index.html', import.meta.url).href;
const browser = await pw.chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });

async function open(hash = '', opt = {}) {
  const ctx = await browser.newContext({ locale: 'ko-KR', viewport: { width: 1280, height: 800 }, acceptDownloads: true, reducedMotion: 'reduce', ...opt });
  const page = await ctx.newPage();
  page.setDefaultTimeout(15000);
  page.errors = [];
  page.on('pageerror', (e) => page.errors.push(e.message));
  await page.route(/^https?:/, (r) => r.abort());
  await page.goto(URL_ + hash);
  await ready(page);
  return page;
}
const ready = (p) => p.waitForFunction(() => (document.querySelector('#clock-time').textContent || document.querySelector('#sky-clock').textContent) && document.querySelector('#busy').hidden, null, { timeout: 40000 });
const map = '#v=map&at=37.5235,126.9255';
const dawn = '#v=sun&at=37.69183,129.0331&d=2027-01-01';
const star = dawn.replace('sun', 'star');
const scrub = (p, v) => p.$eval('#sky-time', (e, t) => { e.value = t; e.dispatchEvent(new Event('input')); e.dispatchEvent(new Event('change')); }, v).then(() => p.waitForTimeout(200));
/** 보이는 이름표의 위쪽 가운데 */
const labelAt = async (p, name) => {
  await p.waitForTimeout(250);
  const r = await p.waitForFunction((n) => { const e = [...document.querySelectorAll('#sky-labels>span')].find((e) => e.textContent === n && e.style.visibility === 'visible'); if (!e) return null; const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y]; }, name);
  return r.jsonValue();
};
const text = (p, s) => p.textContent(s);
const at = (p) => p.url().match(/at=([\d.]+),([\d.]+)/).slice(1).map(Number);
const CLIP = { x: 300, y: 120, width: 800, height: 330 };
/** 두 화면에서 눈에 띄게 달라진 점의 비율. 글자가 새로 붙는 정도는 작다 */
const differ = (p, a, b) => p.evaluate(async (list) => {
  const px = await Promise.all(list.map(async (s) => {
    const i = await createImageBitmap(await (await fetch(`data:image/png;base64,${s}`)).blob()), c = new OffscreenCanvas(200, 82).getContext('2d');
    c.drawImage(i, 0, 0, 200, 82);
    return c.getImageData(0, 0, 200, 82).data;
  }));
  let n = 0;
  for (let i = 0; i < px[0].length; i += 4) if (Math.abs(px[0][i] - px[1][i]) + Math.abs(px[0][i + 1] - px[1][i + 1]) > 50) n++;
  return n / (px[0].length / 4);
}, [a.toString('base64'), b.toString('base64')]);
const near = '#at=37.5235,126.9255&r=600&d=2026-12-22&t=840&cam=320,40,520,60,0';
/** 화면 가운데 픽셀들의 색 종류 수: 빈 화면이 아닌지 확인 */
const colors = (p) => p.evaluate(async () => {
  await new Promise(requestAnimationFrame);
  const src = document.querySelector('#gl'), c = document.createElement('canvas');
  c.width = c.height = 64;
  return new Promise((r) => {
    dispatchEvent(new Event('resize'));
    document.querySelector('#north').click();
    requestAnimationFrame(() => { c.getContext('2d').drawImage(src, 0, 0, 64, 64); r(new Set(new Uint32Array(c.getContext('2d').getImageData(0, 0, 64, 64).data.buffer)).size); });
  });
});

const tests = {
  async '이름 검색은 주소로 열면 되고, 파일로 열면 이유를 알려 준다'() {
    const f = await open();
    await f.fill('#q', '해운대'); await f.press('#q', 'Enter');
    await f.waitForSelector('#results p');
    assert.match(await f.textContent('#results'), /파일로 바로 열면.*좌표/);
    await f.context().close();
    const ctx = await browser.newContext({ locale: 'ko-KR' }), p = await ctx.newPage();
    await p.route(/^https?:/, (r) => {
      const u = new URL(r.request().url());
      if (u.hostname === 'byeot.test') return r.fulfill({ contentType: 'text/html; charset=utf-8', body: readFileSync(new URL('../index.html', import.meta.url)) });
      if (u.hostname === 'nominatim.openstreetmap.org') return r.fulfill({ headers: { 'access-control-allow-origin': '*' }, json: [
        { name: '강남역 정류장', display_name: '강남역 정류장, 서울', category: 'highway', lat: '37.1', lon: '127.1' },
        { name: '강남', display_name: '강남, 서울', category: 'railway', lat: '37.2', lon: '127.2' }] });
      return r.abort();
    });
    await p.goto('http://byeot.test/'); await ready(p);
    await p.fill('#q', '강남역'); await p.press('#q', 'Enter');
    await p.waitForSelector('#results button');
    assert.match((await p.$$eval('#results button', (b) => b.map((x) => x.innerText)))[0], /^강남\s/);
    await p.route(/nominatim/, (r) => r.abort());
    await p.press('#q', 'Enter');
    await p.waitForFunction(() => /연결하지 못했습니다/.test(document.querySelector('#results').textContent));
    return p;
  },
  async '인터넷 없이 예시 구역이 열리고 3D가 그려진다'() {
    const p = await open(map);
    assert.ok(await colors(p) > 200);
    assert.match(await p.textContent('#labels'), /여의도/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '건물을 누르면 보고서가 나오고 층수를 바꾸면 값이 바뀐다'() {
    const p = await open(near);
    await p.mouse.click(700, 420);
    await p.waitForSelector('#card h2');
    const before = await p.textContent('#card h2');
    assert.match(before, /^\d+ m 건물, 약 \d+층$/);
    assert.doesNotMatch(await p.textContent('#card'), /false|undefined|NaN|null/);
    await p.$eval('#floors-range', (e) => { e.value = 3; e.dispatchEvent(new Event('change')); });
    assert.match(await p.textContent('#card h2'), /약 3층/);
    await p.click('text=원래 높이로');
    assert.equal(await p.textContent('#card h2'), before);
    await p.keyboard.press('Escape');
    assert.ok(await p.isHidden('#card'));
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '하지에는 동지보다 해가 많이 든다'() {
    const p = await open(`${near}&heat=1`);
    const share = async () => +(await p.textContent('#heat-note')).match(/(\d+)%/)[1];
    const winter = await share();
    await p.click('[data-day="summer"]');
    await p.waitForFunction(() => document.querySelector('#heat-note').textContent.startsWith('6월'));
    const summer = await share();
    assert.ok(winter > 5 && summer > winter + 20, `${winter}% → ${summer}%`);
    return p;
  },
  async '링크로 열면 날짜, 시각, 시점이 그대로다'() {
    const p = await open('#at=37.52350,126.92550&r=500&d=2026-06-21&t=1000&cam=77.0,33.0,900,50,-20');
    assert.equal(await p.textContent('#clock-time'), '16:40');
    assert.equal(await p.inputValue('#date'), '2026-06-21');
    assert.match(p.url(), /r=500.*d=2026-06-21.*t=1000.*cam=77\.0,33\.0,900,50,-20/);
    return p;
  },
  async 'GLB를 저장한다'() {
    const p = await open(map);
    await p.click('summary[aria-label="저장과 공유"]');
    const [d] = await Promise.all([p.waitForEvent('download'), p.click('#save-glb')]);
    const f = readFileSync(await d.path());
    assert.equal(f.subarray(0, 4).toString(), 'glTF');
    assert.equal(f.readUInt32LE(8), f.length);
    if (process.env.GLB_OUT) await d.saveAs(process.env.GLB_OUT);
    return p;
  },
  async '끊긴 인터넷과 잘못된 입력을 알려 준다'() {
    const p = await open(map);
    await p.fill('#q', '35.68, 139.76'); // 도쿄
    await p.press('#q', 'Enter');
    await p.click('#results button');
    assert.match(await p.textContent('#toast'), /한국 안에서만/);
    await p.fill('#q', '35.1796, 129.0756'); // 부산: 타일을 못 받아도 지금 지도는 남는다
    await p.press('#q', 'Enter');
    await p.click('#results button');
    await p.waitForFunction(() => /불러오지 못했습니다/.test(document.querySelector('#toast').textContent));
    assert.ok(await colors(p) > 200);
    return p;
  },
  async '지도를 끌면 멈춤 없이 이어지고 정밀한 장면이 그 자리로 따라온다'() {
    const p = await open('#v=map&at=37.5235,126.9255&r=300&d=2026-12-22&t=840&cam=0,50,700,0,0');
    await p.evaluate(() => { window.covered = 0; new MutationObserver(() => { if (!document.querySelector('#busy').hidden) covered++; }).observe(document.querySelector('#busy'), { attributes: true }); });
    const [lat0, lon0] = at(p), before = await text(p, '#labels');
    await p.waitForTimeout(1500); // 둘레 조각
    await p.mouse.move(900, 300); await p.mouse.down();
    for (let i = 1; i <= 10; i++) await p.mouse.move(900 - i * 60, 300);
    // 누르고 있는 동안에는 장면을 바꾸지 않는다
    await p.waitForTimeout(700);
    assert.deepEqual(at(p), [lat0, lon0]);
    const held = await p.screenshot({ clip: CLIP });
    await p.mouse.up();
    await p.waitForFunction((lon) => +location.hash.match(/at=[\d.]+,([\d.]+)/)[1] > lon + 0.002, lon0);
    const moved = await p.screenshot({ clip: CLIP });
    assert.ok(await differ(p, held, moved) < 0.12, '장면이 바뀌어도 보던 화면이 이어져야 한다');
    // 옮긴 거리만큼만 가운데가 바뀌고, 시각과 각도는 그대로다
    const cam = p.url().match(/cam=([^&]+)/)[1].split(',').map(Number);
    assert.ok(Math.abs(cam[3]) < 5 && Math.abs(cam[4]) < 5, cam.join());
    assert.match(p.url(), /t=840.*cam=0\.0,50\.0,700,/);
    assert.equal(await p.evaluate(() => covered), 0);
    assert.notEqual(await text(p, '#labels'), before);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '둘레의 먼 건물을 눌러도 그곳이 세워지며 보고서가 나온다'() {
    const p = await open('#v=map&at=37.5235,126.9255&r=300&d=2026-12-22&t=840&cam=30,40,1700,0,0');
    await p.waitForTimeout(2000);
    await p.evaluate(() => document.querySelector('#toast').hidden = true);
    let hit = false;
    for (const [x, y] of [[330, 180], [420, 150], [520, 130], [250, 240]]) {
      await p.mouse.click(x, y);
      await p.waitForTimeout(1200);
      if (await p.isVisible('#card')) { hit = /m 건물/.test(await text(p, '#card')) || hit; if (hit) break; }
    }
    assert.ok(hit);
    assert.notDeepEqual(at(p), [37.5235, 126.9255]);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '바꿔 본 층수와 고른 건물은 지도를 옮겨도 남는다'() {
    const p = await open('#v=map&at=37.5235,126.9255&r=300&d=2026-12-22&t=840&cam=320,40,520,60,0');
    await p.mouse.click(700, 420);
    await p.waitForSelector('#card h2');
    await p.$eval('#floors-range', (e) => { e.value = 3; e.dispatchEvent(new Event('change')); });
    const name = await text(p, '#card h2');
    await p.focus('#gl');
    for (let i = 0; i < 8; i++) await p.keyboard.press('ArrowRight');
    await p.waitForFunction(() => !/at=37\.52350,126\.92550/.test(location.hash));
    assert.equal(await text(p, '#card h2'), name);
    assert.match(name, /약 3층/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '하늘 보기에서 걸어가면 땅이 이어지고 시각과 방향은 그대로다'() {
    const p = await open('#v=sun&at=37.5235,126.9255&r=300&d=2027-01-01&t=480&look=45,5,60');
    await p.waitForTimeout(1500);
    await p.focus('#gl');
    await p.keyboard.down('ArrowUp');
    await p.waitForFunction(() => !/at=37\.52350,126\.92550/.test(location.hash), null, { timeout: 30000 });
    await p.keyboard.up('ArrowUp');
    await p.waitForTimeout(900);
    const [lat, lon] = at(p);
    assert.ok(lat > 37.5235 && lon > 126.9255, `${lat},${lon}`);
    assert.match(p.url(), /t=480&look=45\.0,5\.0,60\.0/);
    assert.match(await text(p, '#info-body'), /이 자리에서 보이는 때/);
    // 땅을 누르면 그리로 간다
    const was = p.url();
    await p.mouse.click(760, 470);
    await p.waitForFunction((u) => location.href !== u, was);
    // 지도로 바꾸면 걸어온 곳이 가운데다
    const e = (p.url().match(/eye=([^&]+)/)?.[1] ?? '0,0').split(',').map(Number);
    await p.click('[data-go=map]');
    await p.waitForFunction(() => /v=map/.test(location.hash));
    const c = p.url().match(/cam=([^&]+)/)[1].split(',').map(Number);
    assert.ok(Math.hypot(c[3] - e[0], c[4] - e[1]) < 3, `${c} / ${e}`);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '인터넷이 끊긴 곳에서는 지도 끝에서 멈춘다'() {
    const p = await open('#v=map&at=37.5235,126.9255&r=300&d=2026-12-22&t=840&cam=0,50,700,0,0');
    await p.waitForTimeout(1500);
    await p.focus('#gl');
    for (let i = 0; i < 150; i++) await p.keyboard.press('ArrowRight');
    await p.waitForFunction(() => /이 앞의 지도를 받지 못했습니다/.test(document.querySelector('#toast').textContent));
    assert.ok(await colors(p) > 100, '빈 화면으로 나가지 않는다');
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '휴대폰 화면에서 넘치거나 가리지 않는다'() {
    const p = await open(map, { ...pw.devices['iPhone 14'] });
    await p.touchscreen.tap(195, 330);
    await p.waitForSelector('#card h2');
    const box = await p.evaluate(() => {
      const r = (s) => document.querySelector(s).getBoundingClientRect();
      const date = r('#date'), dock = r('#dock'), card = r('#card'), tools = r('#tools');
      return { wide: document.documentElement.scrollWidth <= innerWidth, date: date.right <= dock.right - 8, stack: card.bottom <= dock.top && tools.bottom <= card.top };
    });
    assert.deepEqual(box, { wide: true, date: true, stack: true });
    return p;
  },
  async '첫 화면은 인터넷 없이 열리는 정동진 해돋이다'() {
    const p = await open();
    assert.match(await text(p, '#info summary'), /^해돋이 0[4-7]:\d\d/);
    assert.match(p.url(), /v=sun&at=37\.69183,129\.03310/);
    assert.match(await text(p, '#info summary'), /^해돋이 07:39동남동쪽 119°/);
    await p.waitForFunction(() => !/먼 산/.test(document.querySelector('#info-body').textContent));
    assert.ok(await colors(p) > 100);
    await p.click('text=해넘이');
    assert.match(await text(p, '#info summary'), /^해넘이 17:1\d서남서쪽/);
    await p.click('[data-day="summer"]');
    assert.match(await text(p, '#info summary'), /^해넘이 19:4\d서북서쪽/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '달 모양이 음력 날짜를 따라 바뀐다'() {
    const p = await open(dawn.replace('sun', 'moon'));
    const n = await p.locator('#moon-strip button').count();
    assert.ok(n === 29 || n === 30, `${n}일`);
    const see = async (day) => { await p.click(`#moon-strip button[aria-label^="음력 ${day}일"]`); return text(p, '#info summary'); };
    assert.match(await see(9), /상현달.*음력 11월 9일/);
    assert.match(await see(15), /보름달.*음력 11월 15일, (99|100)%/);
    assert.match(await text(p, '#info-body'), /가장 높은 때(다음 날 )?\d\d:\d\d, \d+°지는 때다음 날/);
    assert.match(await see(23), /하현달/);
    assert.doesNotMatch(await text(p, '#info-body'), /undefined|NaN|null/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '별의 일주: 방향, 궤적 길이, 낮에 별 보기'() {
    const p = await open(dawn.replace('sun', 'star'));
    assert.match(await text(p, '#info summary'), /북쪽 하늘북극성 높이 37\.7°/);
    assert.match(await text(p, '#sky-labels'), /북극성/);
    await p.selectOption('#trail', '4');
    assert.match(await text(p, '#info-body'), /그려진 궤적\d시간/);
    await p.click('[data-face="180"]');
    assert.match(await text(p, '#info summary'), /^남쪽 하늘/);
    await p.$eval('#sky-time', (e) => { e.value = 970; e.dispatchEvent(new Event('input')); e.dispatchEvent(new Event('change')); });
    assert.match(await text(p, '#info-body'), /하늘이 밝아 별이 보이지 않습니다/);
    await p.click('text=대기를 걷어 낮에도 별 보기');
    assert.doesNotMatch(await text(p, '#info-body'), /별이 보이지 않습니다/);
    await p.click('#sky-play');
    const t = await text(p, '#sky-clock');
    await p.waitForFunction((v) => document.querySelector('#sky-clock').textContent !== v, t);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '재생하면 궤적이 쌓이고 빛가루를 끌 수 있다'() {
    const p = await open(star);
    assert.match(await text(p, '#info-body'), /그려진 궤적1시간/);
    await p.selectOption('#pace', 'fast');
    await p.click('#sky-play');
    await p.waitForFunction(() => +document.querySelector('#sky-time').value > 1420);
    await p.click('#sky-play');
    const grown = (+await p.inputValue('#sky-time') - 1230) / 60;
    const m = (await text(p, '#info-body')).match(/그려진 궤적(\d+)시간(?: (\d+)분)?/);
    assert.ok(Math.abs(+m[1] + (+(m[2] ?? 0)) / 60 - grown) < 0.05, `${m[0]} ${grown}`);
    const a = await p.screenshot({ clip: CLIP });
    await p.uncheck('text=궤적에 빛가루');
    await p.waitForTimeout(200);
    assert.ok(!a.equals(await p.screenshot({ clip: CLIP })));
    assert.match(p.url(), /nodust/);
    // 시작한 때보다 앞으로 돌리면 궤적이 없다
    await scrub(p, 1100);
    assert.match(await text(p, '#info-body'), /그려진 궤적없음/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '별을 누르면 그 별의 하루를 알려 주고 링크로 이어진다'() {
    const p = await open(star);
    await p.click('[data-face="180"]');
    await scrub(p, 1320);
    const spot = await labelAt(p, '리겔');
    await p.mouse.click(spot[0], spot[1] - 7);
    assert.match(await text(p, '#info summary'), /^리겔뜨고 지는 별/);
    assert.match(await text(p, '#info-body'), /뜨는 때\d\d:\d\d 동.*가장 높은 때.*지는 때.*푸른 흰색/);
    await p.waitForSelector('#sky-labels .ring', { state: 'visible' });
    const dot = await p.getAttribute('.globe .dot', 'cx');
    await scrub(p, 1470);
    assert.notEqual(await p.getAttribute('.globe .dot', 'cx'), dot);
    await p.click('text=가장 높은 때로');
    assert.match(await text(p, '#info-body'), new RegExp(`가장 높은 때(다음 날 )?${await text(p, '#sky-clock')}`));
    const q = await open(star + '&x=st17.trplay');
    assert.match(await text(q, '#info summary'), /^북극성지지 않는 별/);
    assert.match(await text(q, '#info-body'), /주극성/);
    await q.selectOption('#follow', '');
    assert.match(await text(q, '#info summary'), /^북쪽 하늘/);
    await q.waitForSelector('#sky-labels .ring', { state: 'hidden' });
    assert.doesNotMatch(q.url(), /x=\S*st\d/);
    assert.deepEqual([...p.errors, ...q.errors], []);
    await p.context().close();
    return q;
  },
  async '위도가 높으면 카노푸스는 뜨지 않는다'() {
    const p = await open('#v=star&at=38.55000,128.40000&d=2027-01-01');
    await p.selectOption('#follow', '카노푸스');
    assert.match(await text(p, '#info'), /뜨지 않는 별.*전몰성/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '별을 고정하면 땅이 돈다'() {
    const p = await open(star);
    await p.click('[data-face="180"]');
    const free = await labelAt(p, '리겔');
    await p.check('text=별을 고정하고');
    await scrub(p, 1350);
    const held = await labelAt(p, '리겔');
    assert.ok(Math.hypot(held[0] - free[0], held[1] - free[1]) < 3, `${free} ${held}`);
    assert.match(await text(p, '#info'), /별을 고정한 하늘.*땅이 돕니다/);
    await p.mouse.move(700, 300); await p.mouse.down(); await p.mouse.move(640, 320, { steps: 4 }); await p.mouse.up();
    await p.waitForTimeout(700);
    const dragged = await labelAt(p, '리겔');
    assert.ok(dragged[0] < held[0] - 30, `${held} ${dragged}`);
    await p.uncheck('text=별을 고정하고');
    await scrub(p, 1410);
    const moved = await labelAt(p, '리겔');
    assert.ok(Math.hypot(moved[0] - dragged[0], moved[1] - dragged[1]) > 40);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '날마다 넘기면 시각은 그대로이고 별이 하루 1°씩 더 돈다'() {
    const p = await open(star);
    await p.selectOption('#pace', 'year');
    await p.click('#sky-play');
    await p.waitForFunction(() => /2027\. 1\. (1\d|2\d)/.test(document.querySelector('#sky-day').textContent));
    await p.click('#sky-play');
    assert.equal(await text(p, '#sky-clock'), '21:30');
    const day = +(await text(p, '#sky-day')).split('. ')[2];
    assert.match(await text(p, '#info-body'), new RegExp(`${day - 1}일을 넘겼습니다.*모두 ${Math.round((day - 1) * 0.9856)}°`));
    assert.match(await text(p, '#info-body'), new RegExp(`그려진 궤적${day - 1}일`));
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '하늘 링크로 열면 장소, 시각, 시선이 그대로다'() {
    const p = await open('#v=star&at=37.52350,126.92550&d=2026-08-12&t=1500&look=45.0,40.0,60.0&x=circles.tr8&eye=30,-20');
    assert.equal(await text(p, '#sky-clock'), '01:00');
    assert.match(await text(p, '#sky-day'), /2026\. 8\. 13/);
    assert.equal(await p.inputValue('#trail'), '8');
    await p.click('[data-go=map]');
    assert.ok(await p.isVisible('#clock-time') && await p.isHidden('#sky-clock'));
    await p.click('[data-go=star]');
    assert.match(p.url(), /v=star.*d=2026-08-12.*eye=30,-20/);
    return p;
  },
  async '자료를 못 받는 곳에서도 하늘은 볼 수 있다'() {
    const p = await open(dawn);
    await p.fill('#q', '33.45888, 126.94081'); await p.press('#q', 'Enter');
    await p.click('#results button');
    await p.waitForFunction(() => /at=33\.45888/.test(location.hash) && document.querySelector('#busy').hidden);
    assert.match(await text(p, '#info summary'), /^해돋이 07:3\d/);
    await p.waitForFunction(() => /먼 산 자료를 받지 못해/.test(document.querySelector('#info-body').textContent));
    await p.fill('#q', ''); await p.click('#top strong, #top h1').catch(() => {}); await p.focus('#search button'); await p.focus('#q');
    assert.match(await text(p, '#results'), /간절곶/);
    return p;
  },
  async 'V-World 키를 넣으면 건축물대장 높이로 세운다 (흉내 낸 응답)'() {
    const p = await open(`${map}&d=2026-12-22&t=720&cam=0,80,300,0,0`);
    const asked = [];
    await p.route(/api\.vworld\.kr/, (r) => {
      const u = new URL(r.request().url()), cb = u.searchParams.get('callback'); asked.push(u);
      const [x, y, d] = [126.9255, 37.5235, 0.0003], ring = [[x - d, y - d], [x + d, y - d], [x + d, y + d], [x - d, y + d], [x - d, y - d]];
      const features = [{ type: 'Feature', geometry: { type: 'MultiPolygon', coordinates: [[ring]] }, properties: { height: '66', grnd_flr: '20', bld_nm: '시험아파트', dong_nm: '101', usability: '02001' } }];
      return r.fulfill({ contentType: 'application/javascript', body: `${cb}(${JSON.stringify({ response: { status: 'OK', page: { total: '1' }, result: { featureCollection: { features } } } })})` });
    });
    await p.click('summary[aria-label="공공데이터 연결"]');
    await p.fill('#vkey', 'TEST-KEY'); await p.press('#vkey', 'Enter');
    await p.waitForFunction(() => /건물 1채/.test(document.querySelector('#vstate').textContent) && document.querySelector('#busy').hidden);
    assert.equal(asked[0].searchParams.get('data'), 'LT_C_BLDGINFO');
    assert.ok(!p.url().includes('TEST-KEY'), '공유 주소에 키가 들어가면 안 된다');
    await p.keyboard.press('Escape'); await p.mouse.click(640, 400);
    await p.waitForSelector('#card h2');
    assert.equal(await text(p, '#card h2'), '시험아파트 101동');
    assert.match(await text(p, '#card .sub'), /^66 m 건물/);
    assert.match(await text(p, '.who'), /용도아파트동101동/);
    const links = await p.$$eval('.who a', (l) => l.map((a) => decodeURIComponent(a.href)));
    assert.match(links[0], /^https:\/\/map\.naver\.com\/p\/search\/37\.523\d+,126\.925\d+$/);
    assert.match(links[1], /^https:\/\/map\.kakao\.com\/link\/map\/시험아파트,37\.523\d+,126\.925\d+$/);
    await p.click('text=옥상에서 하늘 보기');
    assert.match(p.url(), /v=sun/);
    assert.match(await text(p, '#info summary'), /^해돋이 07:4\d/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '위성사진 색을 입히고, 끄면 그린 지도로 돌아가고, 못 받으면 그대로 둔다'() {
    const p = await open(near);
    const plain = await p.screenshot({ clip: CLIP });
    assert.equal(await text(p, '#credit-photo'), '', '받지 못했으면 출처도 적지 않는다');
    // 갈색 한 장
    const brown = await p.evaluate(async () => { const c = new OffscreenCanvas(256, 256), g = c.getContext('2d'); g.fillStyle = '#a03c1e'; g.fillRect(0, 0, 256, 256); const b = new Uint8Array(await (await c.convertToBlob()).arrayBuffer()); return btoa(String.fromCharCode(...b)); });
    const asked = [];
    await p.route(/arcgisonline/, (r) => { asked.push(r.request().url()); return r.fulfill({ contentType: 'image/png', headers: { 'access-control-allow-origin': '*' }, body: Buffer.from(brown, 'base64') }); });
    await p.click('#photo'); await p.click('#photo');
    await p.waitForFunction(() => /Powered by Esri/.test(document.querySelector('#credit-photo').textContent));
    await p.waitForTimeout(2500);
    const photo = await p.screenshot({ clip: CLIP });
    assert.ok(await differ(p, plain, photo) > 0.4, '사진 색으로 바뀌어야 한다');
    assert.ok(asked.length < 260, `사진 조각이 너무 많다: ${asked.length}`);
    await p.click('#photo'); await p.waitForTimeout(1500);
    assert.ok(await differ(p, plain, await p.screenshot({ clip: CLIP })) < 0.05, '끄면 처음 그림으로 돌아와야 한다');
    assert.equal(await p.getAttribute('#photo', 'aria-pressed'), 'false');
    await p.reload(); await ready(p);
    assert.equal(await p.getAttribute('#photo', 'aria-pressed'), 'false', '고른 것을 기억한다');
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '건물을 누르면 이름과 동과 용도가 나오고, 같은 구역은 한 번만 묻는다'() {
    const p = await open(near), cells = [];
    await p.route(/overpass/, (r) => {
      const q = new URL(r.request().url()).searchParams.get('data'), b = q.match(/\(([\d.,]+)\)/)[1].split(',').map(Number), elements = [];
      cells.push(b.join());
      for (let y = b[0]; y < b[2]; y += 0.0001) for (let x = b[1]; x < b[3]; x += 0.0001) elements.push({ type: 'way', center: { lat: y, lon: x }, tags: { building: 'apartments', name: '101', 'building:levels': '15', 'building:flats': '60', start_date: '1999-05' } });
      const g = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]], [b[0], b[1]]].map(([lat, lon]) => ({ lat, lon }));
      elements.push({ type: 'relation', tags: { landuse: 'residential', name: '시험단지' }, members: [{ role: 'outer', geometry: g.slice(0, 3) }, { role: 'outer', geometry: g.slice(2) }] });
      return r.fulfill({ headers: { 'access-control-allow-origin': '*' }, json: { elements } });
    });
    let seen = 0;
    for (const [x, y] of [[640, 300], [760, 330], [520, 330], [860, 260], [460, 240]]) {
      await p.mouse.click(x, y); await p.waitForSelector('#card h2');
      if (/^땅/.test(await text(p, '#card h2'))) continue;
      await p.waitForFunction(() => /자료:/.test(document.querySelector('.who').textContent));
      assert.match(await text(p, '#card h2'), / 101동$/);
      assert.match(await text(p, '.who dl'), /용도아파트.*동101동.*층수지상 15층.*세대60세대.*준공1999년/);
      seen++;
    }
    assert.ok(seen >= 2, `누른 건물이 ${seen}채뿐`);
    assert.equal(new Set(cells).size, cells.length, '같은 구역을 두 번 물었다');
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '이름 서버가 죽어도 되풀이해 묻지 않고, 지도 타일의 이름은 보여 준다'() {
    const p = await open(near);
    let n = 0;
    await p.route(/overpass/, (r) => { n++; return r.fulfill({ status: 504, body: '' }); });
    for (const [x, y] of [[640, 300], [760, 330], [520, 330]]) { await p.mouse.click(x, y); await p.waitForSelector('#card h2'); if (!/^땅/.test(await text(p, '#card h2'))) break; }
    await p.waitForTimeout(3500);
    assert.ok(n >= 1 && n <= 4, `${n}번 물었다`);
    assert.match(await text(p, '.who'), /더 찾는 중/);
    await p.waitForFunction(() => /답하지 않습니다/.test(document.querySelector('.who').textContent));
    assert.ok(n <= 8, `${n}번 물었다`);
    assert.equal(await p.$$eval('.who a', (l) => l.length), 2);
    return p;
  },
  async '카카오 키를 넣으면 카카오맵의 이름과 시설이 나온다 (흉내 낸 SDK)'() {
    const p = await open(near);
    await p.route(/dapi\.kakao\.com/, (r) => {
      assert.equal(new URL(r.request().url()).searchParams.get('appkey'), 'KAKAO-TEST');
      return r.fulfill({ contentType: 'application/javascript', body: `window.kakao={maps:{load:f=>f(),LatLng:class{},services:{Status:{OK:'OK'},SortBy:{DISTANCE:'d'},
        Geocoder:class{coord2Address(x,y,f){f([{road_address:{building_name:'시험아파트',address_name:'서울 시험로 1'}}],'OK')}},
        Places:class{categorySearch(c,f){c==='CE7'?f([{place_name:'시험카페',category_group_name:'카페',distance:'3'}],'OK'):f([],'ZERO_RESULT')} keywordSearch(q,f){f([{place_name:'시험아파트 105동',category_name:'부동산 > 주거시설 > 아파트'}],'OK')}}}}}` });
    });
    await p.click('summary[aria-label="공공데이터 연결"]');
    await p.fill('#kkey', 'KAKAO-TEST'); await p.press('#kkey', 'Enter');
    await p.waitForFunction(() => /연결했습니다/.test(document.querySelector('#kstate').textContent));
    await p.keyboard.press('Escape');
    for (const [x, y] of [[640, 300], [760, 330], [520, 330]]) { await p.mouse.click(x, y); await p.waitForSelector('#card h2'); if (!/^땅/.test(await text(p, '#card h2'))) break; }
    await p.waitForFunction(() => document.querySelector('#card h2').textContent === '시험아파트 105동');
    assert.match(await text(p, '.who'), /용도아파트.*주소서울 시험로 1.*시험카페카페/);
    assert.ok(!p.url().includes('KAKAO-TEST'), '공유 주소에 키가 들어가면 안 된다');
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '지도와 하늘을 오갈 때 서는 자리로 내려앉고 그 자리에서 떠오른다'() {
    const p = await open('#at=37.69183,129.0331&r=600&d=2026-12-22&t=840&cam=320,40,520,60,0', { reducedMotion: 'no-preference' });
    await p.evaluate(() => {
      window.seen = [];
      const look = () => { const s = document.querySelector('#spot'); seen.push({ fly: document.body.dataset.fly, spot: !s.hidden && s.textContent, turn: +document.querySelector('#needle').style.transform.match(/-?[\d.]+/)[0] }); requestAnimationFrame(look); };
      look();
    });
    const landed = () => p.waitForFunction(() => !document.body.dataset.fly, null, { timeout: 40000 });
    const steps = async (dir) => { const l = (await p.evaluate(() => seen.splice(0))).filter((v) => v.fly === dir); assert.ok(l.length > 5, `${dir} ${l.length}장면`); return l; };
    await p.click('[data-go=sun]');
    await p.waitForFunction(() => document.body.dataset.fly === 'down'); await landed();
    const down = await steps('down');
    assert.ok(down.some((v) => v.spot === '여기에 서서 봅니다'), '서는 자리를 알려 준다');
    assert.ok(new Set(down.map((v) => Math.round(v.turn))).size > 4, '방향이 조금씩 돈다');
    assert.match(p.url(), /v=sun/);
    assert.equal(await p.isVisible('#spot'), false);
    await p.waitForFunction(() => document.querySelector('#veil').hidden);
    assert.ok(await p.$$eval('#sky-labels>span', (l) => l.some((e) => e.style.visibility === 'visible')), '하늘 이름표가 보인다');
    const az = +p.url().match(/look=([\d.]+)/)[1];
    await p.click('[data-go=map]');
    await p.waitForFunction(() => document.body.dataset.fly === 'up'); await landed();
    assert.ok((await steps('up')).some((v) => v.spot === '여기서 보았습니다'));
    await p.waitForFunction(() => /v=map/.test(location.hash));
    const cam = p.url().match(/cam=([^&]+)/)[1].split(',').map(Number);
    assert.ok(Math.abs(cam[0] - az) < 0.2, `보던 쪽이 위가 된다: ${cam[0]} ${az}`);
    assert.equal(cam[1], 40, '기울기는 처음 그대로다');
    assert.equal(cam[2], 520, '거리도 처음 그대로다');
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '하늘 화면으로 처음 열어도 동네 그림자로 가고, 그림도 저장된다'() {
    for (const [hash, opt] of [['', {}], [star, pw.devices['iPhone 14']]]) {
      const p = await open(hash, { ...opt, reducedMotion: 'no-preference' });
      if (!hash) { await p.click('summary[aria-label="저장과 공유"]'); const [d] = await Promise.all([p.waitForEvent('download'), p.click('#save-png')]); assert.match(d.suggestedFilename(), /png$/); }
      await p.click('[data-go=map]');
      await p.waitForFunction(() => document.body.dataset.fly === 'up');
      await p.waitForFunction(() => /v=map/.test(location.hash) && !document.body.dataset.fly, null, { timeout: 40000 });
      const old = p.url(), { width, height } = p.viewportSize();
      await p.mouse.move(width / 2, height * 0.4); await p.mouse.down(); await p.mouse.move(width / 2 + 60, height * 0.4 + 40, { steps: 4 }); await p.mouse.up();
      await p.waitForFunction((u) => location.href !== u, old);
      const clock = await text(p, '#clock-time');
      await p.click('#play'); await p.waitForFunction((t) => document.querySelector('#clock-time').textContent !== t, clock);
      assert.deepEqual(p.errors, []);
      if (hash) return p;
      await p.context().close();
    }
  },
  async '하늘 화면끼리도 시각이 흐르며 고개를 돌린다'() {
    const flat = 'at=37.69183,129.0331&d=2026-12-22', p = await open(`#v=sun&${flat}`, { reducedMotion: 'no-preference' });
    const still = await open(`#v=sun&${flat}`);
    await p.evaluate(() => {
      window.seen = [];
      const look = () => { if ('turn' in document.body.dataset) seen.push([+document.querySelector('#needle').style.transform.match(/-?[\d.]+/)[0], document.querySelector('#sky-clock').textContent]); requestAnimationFrame(look); };
      look();
    });
    const landed = () => p.waitForFunction(() => !('turn' in document.body.dataset) && document.querySelector('#veil').hidden, null, { timeout: 40000 });
    for (const act of ['[data-go=star]', '[data-go=moon]', '[data-go=sun]', 'button:text-is("해넘이")']) {
      await p.evaluate(() => { seen.length = 0; });
      await p.click(act); await landed();
      const l = await p.evaluate(() => seen);
      assert.ok(new Set(l.map((v) => Math.round(v[0]))).size > 5, `${act} 방향이 조금씩 돈다`);
      assert.ok(new Set(l.map((v) => v[1])).size > 5, `${act} 시각이 흐른다`);
      // 도착한 곳은 바로 바꾼 것과 같다
      await still.click(act);
      const where = (u) => u.match(/v=\w+|t=\d+|look=[^&]+/g).join();
      await p.waitForFunction((u) => location.href.includes(u), still.url().match(/look=[^&]+/)[0]);
      assert.equal(where(p.url()), where(still.url()));
      assert.equal(await text(p, '#sky-clock'), await text(still, '#sky-clock'));
    }
    // 돌아가는 중에 다른 것을 눌러도 마지막에 고른 대로 된다
    await p.click('[data-go=star]');
    assert.ok(await p.evaluate(() => 'turn' in document.body.dataset));
    await p.click('[data-face="90"]');
    await p.waitForFunction(() => /v=star.*look=90\.0/.test(location.hash));
    await p.click('[data-go=moon]'); await p.click('#sky-play');
    await p.waitForFunction(() => /v=moon/.test(location.hash) && !/d=2026-12-22/.test(location.hash));
    await p.click('[data-go=star]'); await p.click('[data-go=map]');
    await p.waitForFunction(() => /v=map/.test(location.hash) && !document.body.dataset.fly, null, { timeout: 40000 });
    assert.deepEqual([...p.errors, ...still.errors], []);
    await still.context().close();
    return p;
  },
  async '어느 화면에서나 절기와 날짜를 고를 수 있다'() {
    const p = await open('#v=moon&at=37.69183,129.0331&d=2027-01-02');
    const phase = () => text(p, '#info summary');
    for (const go of ['moon', 'star', 'sun', 'map']) {
      await p.click(`[data-go=${go}]`);
      // 2027년의 춘분은 3월 21일이다
      for (const [name, day] of [['spring', '2027-03-21'], ['summer', '2027-06-21'], ['autumn', '2027-09-23'], ['winter', '2027-12-22']]) {
        const old = await phase();
        await p.click(`[data-day=${name}]`);
        await p.waitForFunction((d) => location.hash.includes(`d=${d}`), day);
        assert.equal(await p.inputValue('#date'), day);
        assert.equal(await p.getAttribute(`[data-day=${name}]`, 'aria-pressed'), 'true');
        if (go === 'moon') assert.notEqual(await phase(), old);
      }
    }
    await p.click('[data-go=star]');
    await p.fill('#date', '2024-09-01'); await p.click('[data-day=autumn]');
    assert.match(p.url(), /d=2024-09-22/, '해마다 계산한다');
    assert.ok(await p.evaluate(() => document.querySelector('#dock').offsetHeight < 170));
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '방향 단추를 누르면 고개를 돌리고 재생은 이어진다'() {
    const p = await open('#v=star&at=37.69183,129.0331&d=2026-12-22', { reducedMotion: 'no-preference' });
    await p.evaluate(() => { window.seen = []; const look = () => { if ('turn' in document.body.dataset) seen.push(+document.querySelector('#needle').style.transform.match(/-?[\d.]+/)[0]); requestAnimationFrame(look); }; look(); });
    const turned = async (az) => { await p.waitForFunction((a) => new RegExp(`look=${a}\\.0`).test(location.hash) && !('turn' in document.body.dataset), az); return new Set((await p.evaluate(() => seen.splice(0))).map(Math.round)).size; };
    await p.click('[data-face="90"]'); assert.ok(await turned(90) > 4);
    assert.match(await text(p, '#info summary'), /^동쪽 하늘/);
    // 도는 중에 다른 쪽을 누르면 그 자리에서 이어 돈다
    await p.click('[data-face="180"]'); await p.click('[data-face="270"]');
    const way = await p.evaluate(() => new Promise((r) => setTimeout(() => r(seen), 300)));
    assert.ok(way.every((v, i) => !i || Math.abs(v - way[i - 1]) < 60), way.join());
    await turned(270);
    await p.click('#sky-play'); await p.click('[data-face="0"]'); await turned(0);
    assert.equal(await p.getAttribute('#sky-play', 'aria-label'), '멈춤');
    const t = await text(p, '#sky-clock'); await p.waitForFunction((v) => document.querySelector('#sky-clock').textContent !== v, t);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '메뉴를 숨겨 두면 마우스를 아래로 가져갈 때 올라온다'() {
    const p = await open('#v=sun&at=37.69183,129.0331&d=2026-12-22');
    const gone = (v) => p.waitForFunction((v) => document.body.hasAttribute('data-tucked') === v, v);
    await p.mouse.move(640, 300); await p.waitForTimeout(900); await gone(false);
    await p.click('#tuck'); await p.mouse.move(640, 300); await gone(true);
    await p.waitForSelector('#dock', { state: 'hidden' });
    assert.equal(await text(p, '#peek-time'), await text(p, '#sky-clock'));
    await p.mouse.move(640, 790); await gone(false); await p.waitForSelector('#dock', { state: 'visible' });
    await p.click('[data-go=moon]'); await p.waitForTimeout(900); await gone(false);
    await p.mouse.move(640, 300); await gone(true);
    await p.reload(); await p.waitForFunction(() => document.querySelector('#busy').hidden); await gone(true);
    // 자판으로도 올린다
    await p.focus('#peek'); await p.keyboard.press('Enter'); await gone(false);
    assert.equal(await p.evaluate(() => document.activeElement.dataset.go), 'moon');
    await p.click('#tuck'); await p.mouse.move(640, 300); await p.waitForTimeout(900); await gone(false);
    assert.deepEqual(p.errors, []);
    const q = await open('#v=sun&at=37.69183,129.0331&d=2026-12-22', { ...pw.devices['iPhone 14'] });
    const has = (v) => q.waitForFunction((v) => document.body.hasAttribute('data-tucked') === v, v);
    await q.tap('#tuck'); await has(true);
    await q.tap('#peek'); await has(false); await q.waitForTimeout(900); await has(false);
    await q.touchscreen.tap(195, 300); await has(true);
    assert.deepEqual(q.errors, []);
    await q.context().close();
    return p;
  },
  async '별자리선을 켜고 끈다'() {
    const p = await open('#v=star&at=37.69183,129.0331&d=2026-12-22');
    const names = () => p.$$eval('#sky-labels .con', (l) => l.filter((e) => e.style.visibility === 'visible').length);
    const state = () => p.getAttribute('#lines', 'aria-pressed');
    assert.equal(await state(), 'true'); assert.ok(await names() > 2);
    await p.click('#lines');
    assert.equal(await state(), 'false'); await p.waitForFunction(() => !document.querySelector('#sky-labels .con') || [...document.querySelectorAll('#sky-labels .con')].every((e) => e.style.visibility !== 'visible'));
    await p.waitForFunction(() => /nolines/.test(location.hash));
    // 재생해도, 다른 화면에 다녀와도, 다시 열어도 그대로다
    await p.click('#sky-play'); await p.waitForTimeout(400); await p.click('#sky-play');
    await p.click('[data-go=moon]'); await p.click('[data-go=star]'); assert.equal(await state(), 'false'); assert.equal(await names(), 0);
    await p.reload(); await p.waitForFunction(() => document.querySelector('#busy').hidden); assert.equal(await state(), 'false');
    await p.click('#lines'); assert.equal(await state(), 'true'); await p.waitForFunction(() => [...document.querySelectorAll('#sky-labels .con')].some((e) => e.style.visibility === 'visible'));
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '날아가는 중에 누르면 바로 도착하고, 움직임 줄이기를 켠 기기에서는 날지 않는다'() {
    const p = await open(near, { reducedMotion: 'no-preference' });
    const fly = () => p.evaluate(() => document.body.dataset.fly);
    await p.click('[data-go=moon]'); assert.equal(await fly(), 'down');
    await p.mouse.click(700, 300);
    assert.equal(await fly(), undefined); assert.match(p.url(), /v=moon/);
    // 내려앉는 중에 마음을 바꿔도 마지막에 고른 곳으로 간다
    await p.click('[data-go=map]'); await p.waitForFunction(() => document.body.dataset.fly === 'up');
    await p.click('[data-go=star]'); await p.waitForFunction(() => document.body.dataset.fly === 'down');
    await p.click('[data-go=map]'); await p.waitForFunction(() => document.body.dataset.fly === 'up');
    await p.mouse.move(700, 300); await p.mouse.wheel(0, 100);
    await p.waitForFunction(() => /v=map/.test(location.hash) && !document.body.dataset.fly);
    assert.equal(await p.isHidden('#card'), true, '누른 것이 건물 고르기가 되면 안 된다');
    await p.emulateMedia({ reducedMotion: 'reduce' });
    await p.click('[data-go=sun]'); assert.equal(await fly(), undefined); assert.match(p.url(), /v=sun/);
    assert.deepEqual(p.errors, []);
    return p;
  },
  async '휴대폰에서 하늘 화면이 넘치지 않는다'() {
    const p = await open(dawn, { ...pw.devices['iPhone 14'] });
    for (const go of ['sun', 'moon', 'star']) {
      await p.click(`[data-go=${go}]`);
      const r = await p.evaluate(() => {
        const r = (s) => document.querySelector(s).getBoundingClientRect(), dock = r('#dock'), info = r('#info');
        const out = [...document.querySelectorAll('#dock button,#dock select,#dock input')].filter((e) => e.offsetParent && !e.closest('#moon-strip') && e.getBoundingClientRect().right > dock.right + 1).map((e) => e.outerHTML.slice(0, 60));
        return { wide: document.documentElement.scrollWidth <= innerWidth, stack: info.bottom <= dock.top, out };
      });
      assert.deepEqual(r, { wide: true, stack: true, out: [] }, go);
    }
    assert.deepEqual(p.errors, []);
    return p;
  },
};

// 그래픽 카드 없이 그리므로 한꺼번에 다 열지 않고 네 개씩 돌린다
const only = process.argv[2]; // 이름 일부를 주면 그 시험만
const queue = Object.entries(tests).filter(([n]) => !only || new RegExp(only).test(n)), results = [];
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let t; (t = queue.shift());) {
    const [name, f] = t;
    try { const p = await f(); await p.context().close(); results.push([name]); } catch (e) { results.push([name, e]); }
  }
}));
for (const [name, e] of results) console.log(e ? `✗ ${name}\n  ${e.message}` : `✓ ${name}`);
await browser.close();
process.exit(results.some((r) => r[1]) ? 1 : 0);
