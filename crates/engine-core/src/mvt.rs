//! Mapbox Vector Tile(프로토콜 버퍼) 해독기. 필요한 부분만 직접 구현했다.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeomType {
    Unknown,
    Point,
    Line,
    Polygon,
}

#[derive(Debug)]
pub struct Feature {
    pub id: u64,
    pub kind: GeomType,
    tags: Vec<(u32, u32)>,
    /// 선은 꼭짓점 목록, 면은 닫는 점을 뺀 고리 목록 (타일 안 좌표)
    pub parts: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug)]
pub struct Layer {
    pub name: String,
    pub extent: f64,
    keys: Vec<String>,
    values: Vec<Value>,
    pub features: Vec<Feature>,
}

impl Layer {
    pub fn get(&self, f: &Feature, key: &str) -> Option<&Value> {
        f.tags.iter().find_map(|&(k, v)| {
            (self.keys.get(k as usize).map(String::as_str) == Some(key))
                .then(|| self.values.get(v as usize))
                .flatten()
        })
    }
    pub fn str<'a>(&'a self, f: &Feature, key: &str) -> Option<&'a str> {
        match self.get(f, key) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self, f: &Feature, key: &str) -> Option<f64> {
        match self.get(f, key) {
            Some(Value::Num(n)) => Some(*n),
            Some(Value::Str(s)) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn truthy(&self, f: &Feature, key: &str) -> bool {
        matches!(self.get(f, key), Some(Value::Bool(true)))
            || matches!(self.get(f, key), Some(Value::Num(n)) if *n != 0.0)
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

type Res<T> = Result<T, String>;

enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    F64(f64),
    F32(f32),
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }
    fn varint(&mut self) -> Res<u64> {
        let mut out = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *self.buf.get(self.pos).ok_or("타일 자료가 중간에 끊겼습니다")?;
            self.pos += 1;
            out |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err("잘못된 가변 길이 정수".into())
    }
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let end = end.ok_or("타일 자료가 중간에 끊겼습니다")?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn next(&mut self) -> Res<Option<(u32, Field<'a>)>> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let f = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => Field::F64(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            2 => {
                let n = self.varint()? as usize;
                Field::Bytes(self.take(n)?)
            }
            5 => Field::F32(f32::from_le_bytes(self.take(4)?.try_into().unwrap())),
            w => return Err(format!("모르는 자료 형식 {w}")),
        };
        Ok(Some(((key >> 3) as u32, f)))
    }
}

fn zigzag(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn value(buf: &[u8]) -> Res<Value> {
    let mut r = Reader::new(buf);
    let mut out = Value::Bool(false);
    while let Some((tag, f)) = r.next()? {
        out = match (tag, f) {
            (1, Field::Bytes(b)) => Value::Str(text(b)),
            (2, Field::F32(v)) => Value::Num(v as f64),
            (3, Field::F64(v)) => Value::Num(v),
            (4, Field::Varint(v)) => Value::Num(v as i64 as f64),
            (5, Field::Varint(v)) => Value::Num(v as f64),
            (6, Field::Varint(v)) => Value::Num(zigzag(v) as f64),
            (7, Field::Varint(v)) => Value::Bool(v != 0),
            _ => continue,
        };
    }
    Ok(out)
}

fn geometry(buf: &[u8], kind: GeomType) -> Res<Vec<Vec<[f64; 2]>>> {
    let mut r = Reader::new(buf);
    let (mut x, mut y) = (0i64, 0i64);
    let mut parts: Vec<Vec<[f64; 2]>> = Vec::new();
    while r.pos < buf.len() {
        let cmd = r.varint()?;
        let (op, count) = (cmd & 7, cmd >> 3);
        match op {
            1 | 2 => {
                for _ in 0..count {
                    x += zigzag(r.varint()?);
                    y += zigzag(r.varint()?);
                    let p = [x as f64, y as f64];
                    if op == 1 {
                        parts.push(vec![p]);
                    } else {
                        parts.last_mut().ok_or("시작점 없는 선")?.push(p);
                    }
                }
            }
            7 => {}
            _ => return Err(format!("모르는 도형 명령 {op}")),
        }
    }
    let least = match kind {
        GeomType::Polygon => 3,
        GeomType::Line => 2,
        _ => 1,
    };
    parts.retain(|p| p.len() >= least);
    Ok(parts)
}

fn feature(buf: &[u8]) -> Res<Feature> {
    let mut r = Reader::new(buf);
    let (mut id, mut kind, mut geom) = (0, GeomType::Unknown, &[][..]);
    let mut tags = Vec::new();
    while let Some((tag, f)) = r.next()? {
        match (tag, f) {
            (1, Field::Varint(v)) => id = v,
            (2, Field::Bytes(b)) => {
                let mut t = Reader::new(b);
                while t.pos < b.len() {
                    let k = t.varint()? as u32;
                    tags.push((k, t.varint()? as u32));
                }
            }
            (3, Field::Varint(v)) => {
                kind = match v {
                    1 => GeomType::Point,
                    2 => GeomType::Line,
                    3 => GeomType::Polygon,
                    _ => GeomType::Unknown,
                }
            }
            (4, Field::Bytes(b)) => geom = b,
            _ => {}
        }
    }
    Ok(Feature { id, kind, tags, parts: geometry(geom, kind)? })
}

/// 타일 하나를 해독한다. `want`에 든 레이어만 읽어 시간을 아낀다.
pub fn decode(buf: &[u8], want: &[&str]) -> Res<Vec<Layer>> {
    let mut r = Reader::new(buf);
    let mut layers = Vec::new();
    while let Some((tag, f)) = r.next()? {
        let (3, Field::Bytes(b)) = (tag, f) else { continue };
        let mut lr = Reader::new(b);
        let mut l = Layer { name: String::new(), extent: 4096.0, keys: vec![], values: vec![], features: vec![] };
        let mut raw = Vec::new();
        while let Some((tag, f)) = lr.next()? {
            match (tag, f) {
                (1, Field::Bytes(b)) => l.name = text(b),
                (2, Field::Bytes(b)) => raw.push(b),
                (3, Field::Bytes(b)) => l.keys.push(text(b)),
                (4, Field::Bytes(b)) => l.values.push(value(b)?),
                (5, Field::Varint(v)) if v > 0 => l.extent = v as f64,
                _ => {}
            }
        }
        if want.contains(&l.name.as_str()) {
            l.features = raw.into_iter().map(feature).collect::<Res<_>>()?;
            layers.push(l);
        }
    }
    Ok(layers)
}
