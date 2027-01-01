pub const DEPTH_VS: &str = r#"#version 300 es
layout(location=0) in vec3 aPos;
uniform mat4 uLight;
void main(){ gl_Position = uLight * vec4(aPos, 1.0); }"#;

pub const DEPTH_FS: &str = r#"#version 300 es
precision mediump float;
void main(){}"#;

pub const MAIN_VS: &str = r#"#version 300 es
layout(location=0) in vec3 aPos;
layout(location=1) in vec4 aNrm;
layout(location=2) in vec2 aUv;
layout(location=3) in float aId;
uniform mat4 uVP, uLight;
uniform float uTexel;
out vec3 vPos; out vec3 vNrm; out vec2 vUv; out vec4 vSh;
flat out float vId; flat out float vMargin;
void main(){
  vPos = aPos; vNrm = aNrm.xyz; vUv = aUv; vId = aId; vMargin = aNrm.w;
  // 그림자 얼룩을 막으려고 면에서 살짝 띄워 비교한다
  vSh = uLight * vec4(aPos + normalize(aNrm.xyz) * uTexel * 1.6, 1.0);
  gl_Position = uVP * vec4(aPos, 1.0);
}"#;

/// HEAD, COMMON, SURFACE 뒤에 붙는다
pub const MAIN_FS: &str = r#"
precision highp sampler2DShadow;
in vec3 vPos; in vec3 vNrm; in vec2 vUv; in vec4 vSh;
flat in float vId; flat in float vMargin;
uniform sampler2D uGround, uHeat;
uniform sampler2DShadow uShadow;
uniform float uDay, uHalf, uRadius, uSelected, uShadowPx;
uniform bool uShowShadow, uShowHeat, uSkyMode;
out vec4 outColor;

float hash(float n){ return fract(sin(n * 12.9898) * 43758.5453); }

float lit(){
  vec3 p = vSh.xyz / vSh.w * 0.5 + 0.5;
  if (any(lessThan(p, vec3(0.0))) || any(greaterThan(p, vec3(1.0)))) return 1.0;
  float s = 0.0;
  for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++)
    s += texture(uShadow, vec3(p.xy + vec2(x, y) * uShadowPx, p.z));
  return s / 9.0;
}

void main(){
  vec3 n = normalize(vNrm);
  bool wall = vId >= 0.0 && n.y < 0.5;
  bool top = n.y >= 0.5;
  if (uSkyMode && vId > -1.5 && vId < -0.5 && vPos.y < 0.25) { outColor = vec4(tone(haze(sea(vPos), vPos)), 1.0); return; }
  // 보여 줄 영역 밖(그림자 계산용 여유 구역)은 옅게
  float out01 = vId >= 0.0 ? vMargin : smoothstep(uRadius, uRadius + 6.0, max(abs(vPos.x), abs(vPos.z)));
  vec3 base;
  if (vId < -1.5) base = lin(vec3(0.62, 0.60, 0.56));
  else if (vId < -0.5) base = lin(texture(uGround, vUv).rgb);
  else {
    float r = hash(vId);
    base = lin(mix(vec3(0.93, 0.92, 0.90), vec3(0.83, 0.84, 0.85), r));
    if (wall) {
      // 층마다 창 띠. 멀어지면 평균색으로 바꿔 어른거림을 막는다
      float f = vUv.y / 3.3;
      float w = fwidth(f);
      float band = smoothstep(0.30, 0.30 + w, fract(f)) - smoothstep(0.78, 0.78 + w, fract(f));
      float u = vUv.x / 3.6; float wu = fwidth(u);
      float post = smoothstep(0.10, 0.10 + wu, fract(u));
      float win = mix(band * post, 0.43, smoothstep(0.25, 0.6, max(w, wu)));
      base = mix(base, base * vec3(0.55, 0.62, 0.70), win * 0.55);
    }
  }
  float gray = dot(base, vec3(0.3, 0.59, 0.11));
  if (!uSkyMode) base = mix(base, mix(vec3(gray), lin(vec3(0.86, 0.87, 0.87)), 0.55), out01 * 0.8);

  float ndl = max(dot(n, uSun), 0.0);
  float sh = uShowShadow && !uShowHeat && ndl > 0.0 ? lit() : 1.0;
  if (uSkyMode) {
    if (vId < -0.5) base *= 0.75; else base *= 0.62;
    vec3 k = base * (uAmb * (0.62 + 0.38 * n.y) + uSunT * ndl * sh * 0.8 + uNight * 5.0 * (1.0 + 2.5 * uMoonlight * (0.4 + 0.6 * max(dot(n, uMoon), 0.0))));
    if (wall) {
      // 밤이 되면 몇몇 창에 불이 켜진다
      vec2 cell = floor(vec2(vUv.x / 3.6, vUv.y / 3.3)), f = fract(vec2(vUv.x / 3.6, vUv.y / 3.3));
      float on = step(0.80, noise(cell + vId * 7.0)) * step(0.16, f.x) * step(0.34, f.y) * step(f.y, 0.76);
      float far = smoothstep(0.35, 0.9, max(fwidth(vUv.y / 3.3), fwidth(vUv.x / 3.6)));
      k += lin(vec3(1.0, 0.80, 0.50)) * mix(on, 0.05, far) * 0.28 * smoothstep(0.02, -0.10, uSun.y);
    }
    outColor = vec4(tone(haze(k, vPos)), 1.0);
    return;
  }
  vec3 sunC = mix(vec3(1.0, 0.58, 0.28), vec3(1.0, 0.93, 0.80), smoothstep(0.03, 0.45, uSun.y));
  vec3 sky = mix(vec3(0.20, 0.25, 0.38), vec3(0.33, 0.42, 0.58), uDay);
  vec3 amb = sky * (0.72 + 0.28 * n.y);
  vec3 c;
  if (uShowHeat) {
    c = base * (0.62 + 0.30 * n.y + 0.14 * n.x + 0.10 * n.z);
    if (top && vId > -1.5) {
      float shade = texture(uHeat, (vPos.xz + uHalf) / (2.0 * uHalf)).r;
      // 그늘이 길수록 진한 파랑
      vec3 blue = mix(lin(vec3(0.62, 0.76, 0.96)), lin(vec3(0.05, 0.16, 0.42)), shade);
      c = mix(c, blue, smoothstep(0.02, 0.30, shade) * 0.86 * (1.0 - out01 * 0.65));
    }
  } else {
    c = base * (amb + sunC * ndl * sh * 1.12 * uDay);
  }
  if (vId >= 0.0 && abs(vId - uSelected) < 0.5) c = mix(c, lin(vec3(1.0, 0.70, 0.0)), wall ? 0.62 : 0.78);
  float fog = smoothstep(uHalf * 3.0, uHalf * 9.0, distance(vPos, uEye));
  c = mix(c, sky, fog * 0.5);
  outColor = vec4(pow(c, vec3(1.0 / 2.2)), 1.0);
}"#;
