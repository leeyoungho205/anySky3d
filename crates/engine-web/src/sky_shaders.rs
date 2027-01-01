//! 하늘 보기용 셰이더. COMMON을 각 셰이더 앞에 붙인다.

pub const HEAD: &str = "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\n";

pub const COMMON: &str = r#"
const float PI = 3.14159265;
uniform sampler2D uLut;
uniform vec3 uSun, uSunT, uNight, uMoon;
uniform float uAir, uMoonlight;
vec3 lin(vec3 c){ return pow(c, vec3(2.2)); }
vec3 tone(vec3 c){
  // 채널마다 따로 누르면 노을이 노랗게 바랜다. 색을 지키는 쪽을 더 섞는다
  float m = max(max(c.r, c.g), max(c.b, 1e-5));
  vec3 keep = c * ((1.0 - exp(-m * 1.55)) / m), each = 1.0 - exp(-c * 1.55);
  return pow(mix(each, keep, 0.72), vec3(1.0 / 2.2));
}
vec3 skyAir(vec3 d){
  float alt = asin(clamp(d.y, 0.0, 1.0));
  vec2 h = normalize(d.xz + 1e-6), s = normalize(uSun.xz + 1e-6);
  float rel = acos(clamp(dot(h, s), -1.0, 1.0));
  vec2 uv = vec2(pow(rel / PI, 1.0 / 1.5), sqrt(alt / (PI * 0.5)));
  vec2 n = vec2(textureSize(uLut, 0));
  return texture(uLut, (uv * (n - 1.0) + 0.5) / n).rgb;
}
vec3 skyColor(vec3 d){
  // 밤하늘 바탕: 지평선 쪽이 조금 밝고, 달이 밝으면 푸르게 뜬다
  float low = 1.0 - clamp(d.y, 0.0, 1.0);
  vec3 night = uNight * (0.75 + 0.9 * low * low * low);
  night += uNight * uMoonlight * (2.2 + 2.5 * pow(max(dot(d, uMoon), 0.0), 24.0));
  return skyAir(d) * uAir + night;
}
float noise(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
"#;

pub const REFRACT: &str = r#"
// 대기 굴절: sky.rs의 refraction과 같은 식
vec3 bend(vec3 d){
  float a = degrees(asin(clamp(d.y, -1.0, 1.0)));
  float q = max(a, -1.0);
  float r = 1.02 / tan(radians(q + 10.3 / (q + 5.11))) / 60.0;
  r = a < -1.0 ? r * max(0.0, 1.0 + (a + 1.0) / 3.0) : max(r, 0.0);
  float b = radians(a + r), h = length(d.xz);
  return vec3(d.xz / max(h, 1e-6) * cos(b), sin(b)).xzy;
}
"#;

pub const SKY_VS: &str = r#"
uniform vec3 uRight, uUp, uFwd; uniform vec2 uTan;
out vec3 vD;
void main(){
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  vD = uFwd + uRight * p.x * uTan.x + uUp * p.y * uTan.y;
  gl_Position = vec4(p, 0.0, 1.0);
}"#;

pub const SKY_FS: &str = r#"
in vec3 vD; out vec4 o;
uniform vec3 uGroundC;
void main(){
  vec3 d = normalize(vD);
  vec3 c = skyColor(d);
  float s = length(d - uSun);
  float disk = 1.0 - smoothstep(0.00466 * 0.97, 0.00466 * 1.03, s);
  float glow = exp(-s * 60.0) * 1.2 + exp(-s * 14.0) * 0.25;
  c += uSunT * glow * uAir * 0.35;
  // 해 원반은 지평선에서 주황, 높이 뜨면 희게
  vec3 hot = mix(mix(vec3(3.2, 1.15, 0.22), vec3(4.0, 2.7, 1.2), smoothstep(0.01, 0.10, uSun.y)), vec3(5.0), smoothstep(0.08, 0.30, uSun.y));
  c = mix(c, uAir > 0.5 ? hot : vec3(5.0), disk);
  if (d.y < 0.0) {
    // 탁 트인 평평한 땅
    vec3 g = mix(uGroundC, skyColor(vec3(d.x, 0.0, d.z)), exp(d.y * 40.0) * 0.55);
    c = mix(c, g, smoothstep(0.0, -0.0012, d.y));
  }
  o = vec4(tone(c) + (noise(gl_FragCoord.xy) - 0.5) / 255.0, 1.0);
}"#;

pub const STAR_VS: &str = r#"
layout(location=0) in vec3 aDir; layout(location=1) in vec2 aMag;
uniform mat3 uPre, uEq; uniform mat4 uVP; uniform float uLimit, uPx;
out vec3 vC; out float vA;
vec3 tint(float bv){
  return bv < 0.4 ? mix(vec3(0.66, 0.78, 1.0), vec3(1.0), clamp((bv + 0.3) / 0.7, 0.0, 1.0))
                  : mix(vec3(1.0), vec3(1.0, 0.66, 0.40), clamp((bv - 0.4) / 1.2, 0.0, 1.0));
}
void main(){
  vec3 d = bend(uEq * (uPre * aDir));
  float h = degrees(asin(d.y));
  // 낮게 뜬 별은 두꺼운 공기를 지나 어두워진다
  float mass = 1.0 / (max(d.y, 0.0) + 0.15 * pow(max(h, 0.0) + 3.885, -1.253));
  float m = aMag.x + 0.25 * (mass - 1.0) * uAir;
  float k = uLimit - m;
  vA = h > -1.0 ? clamp(k * 0.55 + 0.25, 0.0, 1.0) : 0.0;
  float size = 1.5 + 1.15 * pow(max(k, 0.0), 0.5) + 2.6 * pow(2.512, -0.55 * max(m, -2.0));
  vC = tint(aMag.y) * (0.75 + 0.35 * clamp(k / 4.0, 0.0, 1.0));
  gl_PointSize = min(size, 13.0) * uPx;
  gl_Position = vA > 0.0 ? uVP * vec4(d, 0.0) : vec4(2.0, 2.0, 2.0, 1.0);
  gl_Position.z = 0.0;
}"#;

pub const STAR_FS: &str = r#"
in vec3 vC; in float vA; out vec4 o;
void main(){
  float r = length(gl_PointCoord - 0.5) * 2.0;
  float a = exp(-r * r * 5.5) * 1.5 * (1.0 - smoothstep(0.75, 1.0, r));
  o = vec4(vC * min(a, 1.2) * vA, 1.0);
}"#;

/// 별 궤적: 별마다 띠 하나. 지금 자리에서 시간을 거슬러 간다.
pub const TRAIL_VS: &str = r#"
layout(location=0) in vec3 aDir; layout(location=1) in vec2 aMag;
uniform mat3 uPre, uEq; uniform mat4 uVP; uniform float uLimit, uPx, uTrail, uDim; uniform vec2 uView; uniform int uSeg;
out vec3 vC; out float vA; out float vE; out float vY;
vec4 at(float t){
  float a = uTrail * t, c = cos(a), s = sin(a);
  vec3 p = uPre * aDir;
  vec3 d = bend(uEq * vec3(c * p.x - s * p.y, s * p.x + c * p.y, p.z));
  vY = d.y;
  return uVP * vec4(d, 0.0);
}
void main(){
  float t = float(gl_VertexID / 2) / float(uSeg), side = float(gl_VertexID % 2) * 2.0 - 1.0;
  vec4 q = at(t + 0.5 / float(uSeg)), p = at(t);
  float k = uLimit - aMag.x;
  float w = (0.9 + 0.45 * clamp(k, 0.0, 5.0) * 0.5) * uPx;
  vec2 dir = (q.xy / q.w - p.xy / p.w) * uView;
  vec2 n = normalize(vec2(-dir.y, dir.x) + 1e-9);
  float bv = aMag.y;
  vC = bv < 0.4 ? mix(vec3(0.60, 0.75, 1.0), vec3(1.0), clamp((bv + 0.3) / 0.7, 0.0, 1.0)) : mix(vec3(1.0), vec3(1.0, 0.62, 0.35), clamp((bv - 0.4) / 1.2, 0.0, 1.0));
  vA = clamp(k * 0.22 + 0.10, 0.0, 0.85) * mix(1.0, 0.45, t) * uDim;
  vE = side;
  p.xy += n * side * w / uView * p.w;
  gl_Position = (k > 0.0 && p.w > 0.02 && q.w > 0.02) ? vec4(p.xy, 0.0, p.w) : vec4(2.0, 2.0, 2.0, 1.0);
}"#;

pub const TRAIL_FS: &str = r#"
in vec3 vC; in float vA; in float vE; in float vY; out vec4 o;
void main(){ o = vec4(vC * vA * (1.0 - vE * vE) * smoothstep(-0.004, 0.01, vY), 1.0); }"#;

/// 빛가루: 밝은 별이 지나간 자리에 일정한 간격으로 남는 알갱이. 한 바퀴를 1200칸으로 나눈 자리에 놓여서
/// 시간을 앞뒤로 움직여도 같은 자리의 알갱이는 같은 모습이다.
pub const DUST_VS: &str = r#"
layout(location=0) in vec3 aDir; layout(location=1) in vec2 aMag;
uniform mat3 uPre, uEq; uniform mat4 uVP; uniform float uLimit, uPx, uTrail, uGrid, uClock; uniform vec2 uView;
out vec3 vC; out float vA;
const float STEP = 6.2831853 / 1200.0;
float rnd(float a, float b){ return fract(sin(a * 12.9898 + b * 78.233) * 43758.5453); }
void main(){
  float cell = floor(uGrid) - float(gl_VertexID), star = float(gl_InstanceID) * 0.37 + 1.0;
  cell += cell < 0.0 ? 1200.0 : 0.0;
  float a = (float(gl_VertexID) + fract(uGrid)) * STEP, r1 = rnd(cell, star), r2 = rnd(star, cell + 3.0), r3 = rnd(cell + 7.0, star);
  // 알갱이마다 수명이 달라 머리 쪽은 빽빽하고 꼬리로 갈수록 성기다
  float age = a / (uTrail * (0.12 + 0.88 * r1 * r1)), k = uLimit - aMag.x;
  float c = cos(a), s = sin(a);
  vec3 p = uPre * aDir, d = bend(uEq * vec3(c * p.x - s * p.y, s * p.x + c * p.y, p.z));
  vec4 q = uVP * vec4(d, 0.0);
  float spread = (0.8 + 11.0 * min(age, 1.0)) * r2, t = r3 * 6.2831853 + uClock * (r1 - 0.5);
  q.xy += vec2(cos(t), sin(t)) * spread * uPx / uView * q.w;
  float bright = clamp(k * 0.24 + 0.2, 0.0, 1.0);
  float twinkle = 0.72 + 0.5 * sin(uClock * (1.5 + 3.0 * r2) + r3 * 40.0);
  vA = bright * twinkle * (1.0 - age) * smoothstep(-0.004, 0.02, d.y);
  float bv = aMag.y;
  vC = bv < 0.4 ? mix(vec3(0.55, 0.74, 1.0), vec3(0.95, 0.97, 1.0), clamp((bv + 0.3) / 0.7, 0.0, 1.0)) : mix(vec3(1.0, 0.95, 0.86), vec3(1.0, 0.58, 0.30), clamp((bv - 0.4) / 1.2, 0.0, 1.0));
  gl_PointSize = (1.6 + 4.6 * r3 * r3 * r3 + 2.2 * bright) * uPx;
  gl_Position = (k > 0.0 && age < 1.0 && a < uTrail && q.w > 0.02) ? vec4(q.xy, 0.0, q.w) : vec4(2.0, 2.0, 2.0, 1.0);
}"#;

/// 선분 여러 개를 굵기 있는 띠로
pub const LINE_VS: &str = r#"
layout(location=0) in vec3 aA; layout(location=1) in vec3 aB; layout(location=2) in vec4 aCol;
uniform mat3 uPre, uEq; uniform mat4 uVP; uniform vec2 uView; uniform float uWidth, uTrim; uniform bool uBend;
out vec4 vC; out float vE; out float vY;
void main(){
  vec3 a = uEq * (uPre * aA), b = uEq * (uPre * aB);
  float l = length(b - a), t = min(uTrim / max(l, 1e-5), 0.4);
  vec3 m = mix(a, b, t); b = normalize(mix(b, a, t)); a = normalize(m);
  if (uBend) { a = bend(a); b = bend(b); }
  vec4 p = uVP * vec4(a, 0.0), q = uVP * vec4(b, 0.0);
  float e = float(gl_VertexID / 2), side = float(gl_VertexID % 2) * 2.0 - 1.0;
  vec2 dir = (q.xy / q.w - p.xy / p.w) * uView;
  vec2 n = normalize(vec2(-dir.y, dir.x) + 1e-9);
  vec4 r = e < 0.5 ? p : q;
  vY = e < 0.5 ? a.y : b.y;
  r.xy += n * side * uWidth / uView * r.w;
  vC = aCol; vE = side;
  gl_Position = (p.w > 0.02 && q.w > 0.02) ? vec4(r.xy, 0.0, r.w) : vec4(2.0, 2.0, 2.0, 1.0);
}"#;

pub const LINE_FS: &str = r#"
in vec4 vC; in float vE; in float vY; out vec4 o;
void main(){ o = vec4(vC.rgb, vC.a * (1.0 - vE * vE * vE * vE) * smoothstep(-0.006, 0.0, vY)); }"#;

pub const MOON_VS: &str = r#"
uniform mat4 uVP; uniform vec3 uR, uU;
out vec2 vP; out vec3 vD;
void main(){
  vec2 p = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2.0 - 1.0;
  vP = p * 1.03;
  vD = uMoon + uR * vP.x + uU * vP.y;
  gl_Position = uVP * vec4(vD, 0.0);
  gl_Position.z = 0.0;
}"#;

pub const MOON_FS: &str = r#"
in vec2 vP; in vec3 vD; out vec4 o;
uniform sampler2D uFace; uniform vec3 uLight, uMoonT; uniform float uShine;
void main(){
  float r = length(vP), w = fwidth(r);
  float edge = 1.0 - smoothstep(1.0 - w, 1.0, r);
  if (edge <= 0.0) discard;
  vec3 n = vec3(vP, sqrt(max(0.0, 1.0 - r * r)));
  float face = texture(uFace, vec2(vP.x * 0.5 + 0.5, 0.5 - vP.y * 0.5)).r;
  float k = dot(n, uLight);
  // 달 표면은 가장자리까지 고르게 밝다
  float lit = smoothstep(-0.01, 0.10, k) * (0.72 + 0.28 * sqrt(max(k, 0.0)));
  vec3 c = skyColor(normalize(vD));
  c += uMoonT * vec3(1.0, 0.97, 0.90) * face * face * lit * uShine;
  c += vec3(0.5, 0.6, 0.8) * face * 0.006 * (1.0 - uAir * smoothstep(-0.2, 0.0, uSun.y));
  o = vec4(tone(c), edge);
}"#;

pub const FAR_VS: &str = r#"
layout(location=0) in vec3 aPos; layout(location=1) in vec4 aNrm; layout(location=2) in vec2 aUv;
uniform mat4 uVP; uniform vec2 uOff; uniform float uNear;
out vec3 vPos, vN; out vec2 vUv;
void main(){
  vec3 p = aPos;
  p.xz += uOff;
  // 가까운 땅이 따로 그려지는 자리는 땅속으로 내린다
  if (max(abs(p.x), abs(p.z)) < uNear) p.y -= 500.0;
  vPos = p; vN = aNrm.xyz; vUv = aUv; gl_Position = uVP * vec4(p, 1.0);
}"#;

/// 바다와 땅의 색. 가까운 땅도 같은 함수를 써서 이음새를 줄인다.
pub const SURFACE: &str = r#"
uniform vec3 uEye, uAmb, uHaze; uniform bool uPlain;
vec3 sea(vec3 pos){
  vec3 v = normalize(pos - uEye);
  float dist = distance(pos.xz, uEye.xz);
  float f = 0.03 + 0.97 * pow(1.0 - clamp(-v.y, 0.0, 1.0), 5.0);
  vec3 r = normalize(vec3(v.x, abs(v.y) + 0.06, v.z));
  vec3 c = lin(vec3(0.10, 0.26, 0.36)) * (uAmb * 0.7 + uNight * 2.0) + skyColor(r) * clamp(f, 0.0, 0.85);
  // 물결에 부서진 빛기둥
  vec2 h = normalize(v.xz);
  float near = clamp(900.0 / dist, 0.0, 1.0);
  float spark = 0.65 + 0.7 * noise(floor(vec2(atan(h.x, h.y) * 900.0, log(dist) * 90.0))) * near;
  float a = acos(clamp(dot(h, normalize(uSun.xz + 1e-6)), -1.0, 1.0)), wd = 0.022 + 0.10 * clamp(-v.y * 4.0, 0.0, 1.0);
  c += uSunT * uAir * exp(-a * a / (wd * wd)) * 0.55 * spark * smoothstep(-0.006, 0.01, uSun.y) * (1.0 - smoothstep(0.25, 0.6, uSun.y));
  float b = acos(clamp(dot(h, normalize(uMoon.xz + 1e-6)), -1.0, 1.0));
  c += vec3(0.9, 0.95, 1.0) * uMoonlight * exp(-b * b / (wd * wd)) * 0.05 * spark * smoothstep(0.0, 0.05, uMoon.y);
  return c;
}
vec3 haze(vec3 c, vec3 pos){
  vec3 v = pos - uEye;
  float d = length(v);
  return mix(c, skyColor(normalize(vec3(v.x, max(v.y, 0.0) + 0.004 * d, v.z))), 1.0 - exp(-d / 30000.0));
}
"#;

pub const FAR_FS: &str = r#"
in vec3 vPos, vN; in vec2 vUv; out vec4 o;
void main(){
  vec3 c;
  if (vUv.x < 0.6) c = sea(vPos);
  else {
    vec3 n = normalize(vN);
    vec3 base = lin(mix(vec3(0.40, 0.46, 0.33), vec3(0.34, 0.37, 0.31), smoothstep(50.0, 700.0, vUv.x)));
    base = mix(base, lin(vec3(0.55, 0.54, 0.50)), smoothstep(900.0, 1700.0, vUv.x) * 0.6);
    c = base * (uAmb * (0.6 + 0.4 * n.y) + uSunT * max(dot(n, uSun), 0.0) * 0.8 + uNight * 3.0 * (1.0 + 2.0 * uMoonlight));
  }
  o = vec4(tone(haze(c, vPos)), 1.0);
}"#;
