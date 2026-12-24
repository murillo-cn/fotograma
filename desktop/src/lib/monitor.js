// Desenho do preview e ferramentas de monitoração. Tudo aqui acontece depois
// do sinal da webcam: nada desta etapa volta para a saída.

const FRAG = `#version 300 es
precision highp float;
uniform sampler2D uY, uC; uniform vec2 uPx; uniform vec4 uOn; uniform vec3 uPeak; uniform vec2 uZebra; uniform float uPeakGain, uTime;
in vec2 uv; out vec4 o;
float Y(vec2 p){ return (texture(uY,p).r*255.-16.)/219.; }
vec3 rgb(vec2 p){ float y=Y(p); vec2 c=(texture(uC,p).rg*255.-128.)/224.; float r=y+1.5748*c.y,b=y+1.8556*c.x; return vec3(r,(y-.2126*r-.0722*b)/.7152,b); }
// Faixas em IRE, na convenção usual de false color.
vec3 falseColor(float y){
  float i=y*100.; vec3 g=vec3(clamp(y,0.,1.));
  if(i<2.) return vec3(.42,.14,.62); if(i<8.) return vec3(.12,.27,.78); if(i<15.) return vec3(.2,.55,.75);
  if(i>=40.&&i<46.) return vec3(.3,.68,.3); if(i>=52.&&i<58.) return vec3(.93,.6,.68);
  if(i>=98.) return vec3(.87,.16,.14); if(i>=92.) return vec3(.93,.52,.15); if(i>=84.) return vec3(.94,.86,.3);
  return g; }
void main(){
  vec3 c=rgb(uv); float y=Y(uv);
  if(uOn.x>.5) c=falseColor(y);
  if(uOn.y>.5 && y>=uZebra.x && y<=uZebra.y && mod(gl_FragCoord.x+gl_FragCoord.y+uTime*20.,12.)<5.) c=mix(c,vec3(y>.5?.05:.95),.85);
  if(uOn.w>.5){ if(max(c.r,max(c.g,c.b))>=.996) c=vec3(.95,.1,.1); else if(y<=.004) c=vec3(.1,.25,.95); }
  if(uOn.z>.5){
    vec2 d=uPx; float gx=Y(uv+vec2(d.x,0))-Y(uv-vec2(d.x,0)), gy=Y(uv+vec2(0,d.y))-Y(uv-vec2(0,d.y));
    float l=4.*y-Y(uv+vec2(d.x,0))-Y(uv-vec2(d.x,0))-Y(uv+vec2(0,d.y))-Y(uv-vec2(0,d.y));
    float e=abs(l)*1.6+length(vec2(gx,gy))*.35; c=mix(c,uPeak,smoothstep(.5,.75,e*uPeakGain)); }
  o=vec4(clamp(c,0.,1.),1.);
}`;

export class Monitor {
  constructor(canvas) {
    this.canvas = canvas;
    const g = (this.gl = canvas.getContext("webgl2", { alpha: false, antialias: false, desynchronized: true, preserveDrawingBuffer: true }));
    const sh = (t, s) => { const x = g.createShader(t); g.shaderSource(x, s); g.compileShader(x); if (!g.getShaderParameter(x, g.COMPILE_STATUS)) throw g.getShaderInfoLog(x); return x; };
    const p = (this.p = g.createProgram());
    g.attachShader(p, sh(g.VERTEX_SHADER, `#version 300 es
out vec2 uv; void main(){ vec2 p=vec2(gl_VertexID&1,gl_VertexID>>1)*2.; uv=vec2(p.x,1.-p.y); gl_Position=vec4(p*2.-1.,0,1); }`));
    g.attachShader(p, sh(g.FRAGMENT_SHADER, FRAG));
    g.linkProgram(p); g.useProgram(p);
    this.u = Object.fromEntries(["uY", "uC", "uPx", "uOn", "uPeak", "uZebra", "uPeakGain", "uTime"].map((n) => [n, g.getUniformLocation(p, n)]));
    this.tex = [0, 1].map((i) => {
      const t = g.createTexture(); g.activeTexture(g.TEXTURE0 + i); g.bindTexture(g.TEXTURE_2D, t);
      for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v);
      return t;
    });
    g.uniform1i(this.u.uY, 0); g.uniform1i(this.u.uC, 1); g.pixelStorei(g.UNPACK_ALIGNMENT, 1);
  }
  draw(f, m) {
    const g = this.gl, { w, h, data } = f;
    if (this.canvas.width !== w || this.canvas.height !== h) { this.canvas.width = w; this.canvas.height = h; }
    g.viewport(0, 0, w, h);
    g.activeTexture(g.TEXTURE0); g.texImage2D(g.TEXTURE_2D, 0, g.R8, w, h, 0, g.RED, g.UNSIGNED_BYTE, data);
    g.activeTexture(g.TEXTURE1); g.texImage2D(g.TEXTURE_2D, 0, g.RG8, w >> 1, h >> 1, 0, g.RG, g.UNSIGNED_BYTE, data, w * h);
    const on = (b) => (b ? 1 : 0), n = parseInt(m.peakColor.slice(1), 16);
    g.uniform2f(this.u.uPx, 1 / w, 1 / h);
    g.uniform4f(this.u.uOn, on(m.falseColor), on(m.zebra), on(m.peaking), on(m.clipping));
    g.uniform3f(this.u.uPeak, (n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255);
    g.uniform2f(this.u.uZebra, m.zebraLow / 100, m.zebraHigh >= 100 ? 9 : m.zebraHigh / 100);
    g.uniform1f(this.u.uPeakGain, 1 + m.peakGain * 14); g.uniform1f(this.u.uTime, (performance.now() / 1000) % 600);
    g.drawArrays(g.TRIANGLES, 0, 3);
  }
}

const W = 256, H = 128;
const acc = new Float32Array(3 * W * H);
/** Desenha um scope em um canvas 256x128 (vetorscópio: 128x128). */
export function scope(kind, canvas, f) {
  const cw = kind === "vector" ? H : W;
  if (canvas.width !== cw || canvas.height !== H) { canvas.width = cw; canvas.height = H; }
  const c = canvas.getContext("2d"), { w, h, data } = f, uv = w * h;
  const sy = Math.max(1, Math.round(h / 240)), cols = kind === "parade" ? 252 : 256; // colunas exatas: sem faixas vazias
  acc.fill(0);
  const each = (fn) => {
    for (let y = 0; y < h; y += sy) {
      const row = y * w, cr = uv + (y >> 1) * w;
      for (let i = 0; i < cols; i++) {
        const x = ((i + 0.5) * w / cols) | 0;
        const l = (data[row + x] - 16) * 1.164384, u = (data[cr + (x & ~1)] - 128) * 1.138393, v = (data[cr + (x & ~1) + 1] - 128) * 1.138393;
        fn(x, l, l + 1.5748 * v, l - 0.187324 * u - 0.468124 * v, l + 1.8556 * u, u, v);
      }
    }
  };
  const q = (v) => (v <= 0 ? 0 : v >= 255 ? 255 : v | 0);
  if (kind === "histogram") {
    const b = [0, 1, 2, 3].map(() => new Float32Array(256));
    each((x, l, r, g, bl) => { b[0][q(r)]++; b[1][q(g)]++; b[2][q(bl)]++; b[3][q(l)]++; });
    // 219 códigos viram 256 posições: a média de três evita dentes falsos.
    for (const a of b) { let p = a[0]; for (let i = 1; i < 255; i++) { const v = (p + a[i] + a[i + 1]) / 3; p = a[i]; a[i] = v; } }
    c.clearRect(0, 0, W, H);
    // Os extremos concentram pixels clipados e achatariam o resto do gráfico.
    const top = Math.max(1, ...b.map((a) => Math.max(...a.subarray(2, 253)))) * 1.05;
    c.globalCompositeOperation = "lighter";
    ["#a33c36", "#3d8a48", "#3a5fae"].forEach((col, k) => {
      c.fillStyle = col; c.beginPath(); c.moveTo(0, H);
      for (let i = 0; i < 256; i++) c.lineTo(i, H - Math.min(1, b[k][i] / top) * (H - 2));
      c.lineTo(255, H); c.fill();
    });
    c.globalCompositeOperation = "source-over"; c.strokeStyle = "#e4e4e1"; c.beginPath();
    for (let i = 0; i < 256; i++) c.lineTo(i + 0.5, H - Math.min(1, b[3][i] / top) * (H - 2));
    c.stroke();
    return;
  }
  let n = 0; const y128 = (v) => H - 1 - (q(v + ((n = (n * 5 + 3) & 15) / 8 - 1)) >> 1);
  if (kind === "waveform") each((x, l) => { acc[(y128(l) * W + ((x * W) / w | 0)) * 3 + 1]++; });
  if (kind === "parade") each((x, l, r, g, b) => { const p = (x * 84) / w | 0; acc[(y128(r) * W + p) * 3]++; acc[(y128(g) * W + 86 + p) * 3 + 1]++; acc[(y128(b) * W + 172 + p) * 3 + 2]++; });
  if (kind === "vector") each((x, l, r, g, b, u, v) => { const i = (Math.max(0, Math.min(127, 64 - v / 2 | 0)) * W + Math.max(0, Math.min(127, 64 + u / 2 | 0))) * 3; acc[i]++; });
  const img = c.createImageData(cw, H), gain = kind === "vector" ? 44 : kind === "parade" ? 30 : 36;
  for (let y = 0; y < H; y++) for (let x = 0; x < cw; x++) {
    const i = (y * W + x) * 3, o = (y * cw + x) * 4, s = (v) => (v ? Math.min(255, 46 + Math.sqrt(v) * gain) : 0);
    if (kind === "waveform") { const v = s(acc[i + 1]); img.data[o] = v * 0.86; img.data[o + 1] = v; img.data[o + 2] = v * 0.88; }
    else if (kind === "vector") { const v = s(acc[i]), U = (x - 64) * 2, V = (64 - y) * 2; img.data[o] = v * (0.6 + V / 300); img.data[o + 1] = v * (0.6 - (U + V) / 600); img.data[o + 2] = v * (0.6 + U / 300); }
    else { img.data[o] = s(acc[i]) + s(acc[i + 2]) * 0.3; img.data[o + 1] = s(acc[i + 1]) + s(acc[i + 2]) * 0.45; img.data[o + 2] = s(acc[i + 2]); }
    img.data[o + 3] = 255;
  }
  c.putImageData(img, 0, 0);
}
