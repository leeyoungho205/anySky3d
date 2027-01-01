"""d3-celestial(BSD)의 별·별자리 자료를 엔진에 넣을 작은 파일로 바꾼다.
사용: python3 scripts/make_sky.py <stars.6.json 등이 든 폴더>"""
import json, struct, sys, pathlib
src = pathlib.Path(sys.argv[1]); out = pathlib.Path(__file__).parent.parent / 'crates/engine-core/data'
load = lambda n: json.loads((src / n).read_text('utf8'))
pos = lambda c: (round((c[0] % 360) / 360 * 65536) % 65536, round((c[1] + 90) / 180 * 65535))
NAMES = {32349:'시리우스',30438:'카노푸스',69673:'아르크투루스',91262:'베가(직녀성)',24608:'카펠라',24436:'리겔',37279:'프로키온',
 27989:'베텔게우스',97649:'알타이르(견우성)',21421:'알데바란',65474:'스피카',80763:'안타레스',37826:'폴룩스',113368:'포말하우트',
 102098:'데네브',49669:'레굴루스',36850:'카스토르',11767:'북극성'}
stars = [(f['properties']['mag'], f['properties']['bv'], f['geometry']['coordinates'], f['id']) for f in load('stars.6.json')['features']]
stars.sort(key=lambda s: s[0])
(out / 'stars.bin').write_bytes(b''.join(struct.pack('<HHBB', *pos(c), round((m + 2) * 25), round((min(2, max(-.4, float(b or .6))) + .4) * 100)) for m, b, c, _ in stars))
seg = b''; n = 0
for f in load('constellations.lines.json')['features']:
    for line in f['geometry']['coordinates']:
        for a, b in zip(line, line[1:]):
            seg += struct.pack('<HHHH', *pos(a), *pos(b)); n += 1
(out / 'lines.bin').write_bytes(seg)
names = [{'name': NAMES[i], 'kind': 'star', 'ra': c[0] % 360, 'dec': c[1], 'mag': m} for m, _, c, i in stars if i in NAMES]
names += [{'name': f['properties']['ko'], 'kind': 'con', 'ra': f['geometry']['coordinates'][0] % 360, 'dec': f['geometry']['coordinates'][1], 'mag': float(f['properties']['rank'])}
          for f in load('constellations.json')['features'] if f['geometry']['coordinates'][1] > -56]
(out / 'names.json').write_text(json.dumps(names, ensure_ascii=False, separators=(',', ':')), 'utf8')
print(len(stars), '별', n, '선', len(names), '이름'); print([(x['name'], x['mag']) for x in names[:18]])
