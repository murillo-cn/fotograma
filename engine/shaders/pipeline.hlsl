// Fotograma: pipeline de imagem. Um único shader produz a saída da webcam, o
// preview e a gravação, então os três são sempre idênticos.
//
//   YUV -> sinal R'G'B' -> luz linear -> exposição e balanço -> tone mapping
//       -> Rec.709 (gama 2.4) -> tom, curvas, cor -> LUT criativa -> vinheta
//
// Tudo em ponto flutuante de 32 bits; os alvos intermediários são RGBA16F.

cbuffer Params : register(b0)
{
    float4 geo0;     // m00 m01 cx  -
    float4 geo1;     // m10 m11 cy  -
    float4 srcTexel; // 1/w 1/h (luma)  1/w 1/h (croma)
    float4 yuv;      // offset e escala de Y, offset e escala de C
    float4 matrixK;  // Kr Kb  transfer(0 SDR,1 HLG,2 Apple Log)  primaries(0 709,1 2020)
    float4 mode;     // conversão automática, LUT técnica, bypass, aspecto da saída
    float4 light;    // exposição EV, temperatura, tint, contraste
    float4 tone;     // brilho, saturação, vibrance, gamma
    float4 zones;    // highlights, shadows, whites, blacks
    float4 detail;   // nitidez, redução de ruído, vinheta, suavidade da vinheta
    float4 lut;      // intensidade criativa, N técnica, N criativa, curvas ligadas
    float4 misc;     // dither, semente, HSL ligado, -
    float4 hsl[8];   // matiz, saturação, luminância por faixa
};

Texture2D<float>  texY    : register(t0);
Texture2D<float2> texC    : register(t1);
Texture2D<float4> curves  : register(t2);
Texture3D<float4> lutTech : register(t3);
Texture3D<float4> lutLook : register(t4);
SamplerState linearClamp  : register(s0);

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

V vs_main(uint id : SV_VertexID)
{
    V o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float3 spow(float3 v, float g) { return sign(v) * pow(abs(v) + 1e-12, g); }

float3 hlgToLinear(float3 v)
{
    v = max(v, 0);
    float3 lo = v * v / 3.0;
    float3 hi = (exp((v - 0.55991073) / 0.17883277) + 0.28466892) / 12.0;
    float3 e = float3(v.r <= 0.5 ? lo.r : hi.r, v.g <= 0.5 ? lo.g : hi.g, v.b <= 0.5 ? lo.b : hi.b);
    float y = dot(e, float3(0.2627, 0.6780, 0.0593));
    // OOTF de 1,2 e branco de referência (75% HLG, BT.2408) em 1,0.
    return e * pow(max(y, 1e-6), 0.2) / 0.2031;
}

float appleLogChannel(float p)
{
    const float R0 = -0.05641088, Rt = 0.01, c = 47.28711236, B = 0.00964052, G = 0.08550479, D = 0.69336945;
    float pt = c * (Rt - R0) * (Rt - R0);
    if (p >= pt) return exp2((p - D) / G) - B;
    return p > 0 ? sqrt(p / c) + R0 : R0;
}

float3 bt2020to709(float3 c)
{
    return float3(dot(c, float3( 1.660491, -0.587641, -0.072850)),
                  dot(c, float3(-0.124550,  1.132900, -0.008349)),
                  dot(c, float3(-0.018151, -0.100579,  1.118730)));
}

// Joelho contínuo (valor e inclinação) acima de k; o pico p chega a 1.
float3 toneMap(float3 c, float p)
{
    const float k = 0.7;
    float m = max(max(c.r, c.g), c.b);
    if (m <= k || p <= 1.0) return c;
    float t = min((m - k) / (p - k), 1.0);
    float s = (1.0 - k) / (p - 1.0);
    float y = k + (1.0 - k) * t * (1.0 + s) / (t + s);
    float3 r = c * (y / m);
    // Realces extremos caminham para o branco, como em filme.
    return lerp(r, y.xxx, 0.35 * t * t);
}

// Interpolação tetraédrica: sem os desvios de cor da trilinear no eixo neutro.
float3 lutTetra(Texture3D<float4> t, float n, float3 c)
{
    float3 p = saturate(c) * (n - 1);
    float3 b = min(floor(p), n - 2);
    float3 f = p - b;
    int3 i = int3(b);
    float3 c0 = t.Load(int4(i, 0)).rgb;
    float3 c1 = t.Load(int4(i + int3(1, 1, 1), 0)).rgb;
    int3 a1, a2;
    float w1, w2, w3;
    if (f.r > f.g) {
        if (f.g > f.b)      { a1 = int3(1, 0, 0); a2 = int3(1, 1, 0); w1 = f.r; w2 = f.g; w3 = f.b; }
        else if (f.r > f.b) { a1 = int3(1, 0, 0); a2 = int3(1, 0, 1); w1 = f.r; w2 = f.b; w3 = f.g; }
        else                { a1 = int3(0, 0, 1); a2 = int3(1, 0, 1); w1 = f.b; w2 = f.r; w3 = f.g; }
    } else {
        if (f.b > f.g)      { a1 = int3(0, 0, 1); a2 = int3(0, 1, 1); w1 = f.b; w2 = f.g; w3 = f.r; }
        else if (f.b > f.r) { a1 = int3(0, 1, 0); a2 = int3(0, 1, 1); w1 = f.g; w2 = f.b; w3 = f.r; }
        else                { a1 = int3(0, 1, 0); a2 = int3(1, 1, 0); w1 = f.g; w2 = f.r; w3 = f.b; }
    }
    float3 ca = t.Load(int4(i + a1, 0)).rgb;
    float3 cb = t.Load(int4(i + a2, 0)).rgb;
    return c0 * (1 - w1) + ca * (w1 - w2) + cb * (w2 - w3) + c1 * w3;
}

float3 rgb2hsv(float3 c)
{
    float mx = max(max(c.r, c.g), c.b), mn = min(min(c.r, c.g), c.b), d = mx - mn;
    float h = 0;
    if (d > 1e-5) {
        if (mx == c.r) h = (c.g - c.b) / d;
        else if (mx == c.g) h = 2 + (c.b - c.r) / d;
        else h = 4 + (c.r - c.g) / d;
        h = frac(h / 6 + 1);
    }
    return float3(h, mx > 1e-5 ? d / mx : 0, mx);
}

float3 hsv2rgb(float3 c)
{
    float3 p = abs(frac(c.xxx + float3(1, 2.0 / 3, 1.0 / 3)) * 6 - 3);
    return c.z * lerp(float3(1, 1, 1), saturate(p - 1), c.y);
}

float3 applyHsl(float3 v)
{
    // Vermelho, laranja, amarelo, verde, ciano, azul, roxo, magenta.
    const float centers[9] = { 0, 30, 60, 120, 180, 240, 275, 320, 360 };
    float3 h = rgb2hsv(max(v, 0));
    float deg = h.x * 360;
    float3 adj = 0;
    [unroll] for (int i = 0; i < 8; i++) {
        float lo = centers[i], hi = centers[i + 1];
        if (deg >= lo && deg < hi) {
            float t = smoothstep(0, 1, (deg - lo) / (hi - lo));
            adj = lerp(hsl[i].xyz, hsl[(i + 1) % 8].xyz, t);
        }
    }
    float w = smoothstep(0.02, 0.25, h.y); // cinzas não têm matiz: ficam de fora
    h.x = frac(h.x + adj.x * w / 12 + 1);
    h.y = saturate(h.y * (1 + adj.y * w));
    float3 o = hsv2rgb(h);
    float l = dot(o, LUMA);
    return o * (1 + adj.z * w * 0.5 * (1 - l * 0.5));
}

float luma(float2 uv) { return texY.SampleLevel(linearClamp, uv, 0); }

float3 sampleYuv(float2 uv)
{
    float y = luma(uv);
    float2 c = texC.SampleLevel(linearClamp, uv, 0);
    float2 e = srcTexel.xy;
    if (detail.y > 0) {
        // Bilateral: luma em 12 vizinhos, croma mais aberto (o ruído de cor é grosso).
        static const float2 taps[12] = { float2(1,0), float2(-1,0), float2(0,1), float2(0,-1), float2(1,1), float2(-1,1),
                                         float2(1,-1), float2(-1,-1), float2(2,0), float2(-2,0), float2(0,2), float2(0,-2) };
        float sigma = 0.012 + 0.05 * detail.y;
        float sum = y, w = 1;
        float2 cs = c; float cw = 1;
        [unroll] for (int i = 0; i < 12; i++) {
            float n = luma(uv + taps[i] * e);
            float d = (n - y) / sigma;
            float k = exp(-d * d * 0.5) * (i < 8 ? 0.8 : 0.45) * detail.y;
            sum += n * k; w += k;
            float2 cn = texC.SampleLevel(linearClamp, uv + taps[i] * srcTexel.zw * 1.5, 0);
            float2 cd = (cn - c) / (sigma * 1.5);
            float ck = exp(-dot(cd, cd) * 0.5) * detail.y;
            cs += cn * ck; cw += ck;
        }
        y = sum / w; c = cs / cw;
    }
    if (detail.x > 0) {
        float cross4 = luma(uv + float2(e.x, 0)) + luma(uv - float2(e.x, 0)) + luma(uv + float2(0, e.y)) + luma(uv - float2(0, e.y));
        float diag4 = luma(uv + e) + luma(uv - e) + luma(uv + float2(e.x, -e.y)) + luma(uv + float2(-e.x, e.y));
        float blur = (cross4 * 2 + diag4 + y * 4) / 16;
        float hp = y - blur;
        // Limite: realça textura sem criar halos em bordas fortes nem ruído em áreas lisas.
        hp = sign(hp) * max(abs(hp) - 0.002, 0);
        y += clamp(hp * detail.x * 2.5, -0.09, 0.09);
    }
    return float3(y, c);
}

float3 yuvToRgb(float3 s)
{
    float y = (s.x - yuv.x) * yuv.y;
    float2 c = (s.yz - yuv.z) * yuv.w;
    float kr = matrixK.x, kb = matrixK.y, kg = 1 - kr - kb;
    float r = y + 2 * (1 - kr) * c.y;
    float b = y + 2 * (1 - kb) * c.x;
    return float3(r, (y - kr * r - kb * b) / kg, b);
}

float hash(float2 p) { return frac(sin(dot(p, float2(12.9898, 78.233)) + misc.y) * 43758.5453); }

float4 ps_develop(V i) : SV_Target
{
    float2 p = i.uv - 0.5;
    float2 uv = float2(dot(p, geo0.xy) + geo0.z, dot(p, geo1.xy) + geo1.z);
    if (any(uv < 0) || any(uv > 1)) return float4(0, 0, 0, 1);

    bool bypass = mode.z > 0.5;
    float3 s = float3(luma(uv), texC.SampleLevel(linearClamp, uv, 0));
    if (!bypass && (detail.x > 0 || detail.y > 0)) s = sampleYuv(uv);
    float3 sig = yuvToRgb(s);

    float peak = 1;
    float3 lin;
    bool convert = mode.x > 0.5 && matrixK.z > 0.5;
    if (mode.y > 0.5 && !bypass) {
        lin = spow(lutTetra(lutTech, lut.y, sig), 2.4);
    } else if (convert) {
        if (matrixK.z < 1.5) { lin = hlgToLinear(sig); peak = 4.92; }
        else { lin = float3(appleLogChannel(sig.r), appleLogChannel(sig.g), appleLogChannel(sig.b)); peak = 12; }
        if (matrixK.w > 0.5) lin = bt2020to709(lin);
    } else {
        lin = spow(sig, 2.4);
    }

    if (!bypass) {
        float3 wb = exp2(float3(light.y * 0.6, -light.z * 0.45, -light.y * 0.6) + float3(light.z, 0, light.z) * 0.15);
        wb /= dot(wb, LUMA);
        float gain = exp2(light.x);
        lin *= wb * gain;
        if (peak > 1) peak = max(peak * gain, 1.0);
    }
    lin = toneMap(lin, peak);
    float3 v = spow(lin, 1 / 2.4);

    if (!bypass) {
        v = (v - 0.435) * exp2(light.w) + 0.435 + tone.x * 0.25;
        float black = -zones.w * 0.12, white = 1 - zones.z * 0.18;
        v = (v - black) / (white - black);

        // Preservam as extremidades: x(1-x)^3 age nas sombras, x^3(1-x) nas altas.
        float l = saturate(dot(v, LUMA));
        float ks = zones.y > 0 ? zones.y * 2 : zones.y;
        float kh = zones.x < 0 ? zones.x * 2 : zones.x;
        v += ks * l * pow(1 - l, 3) + kh * l * l * l * (1 - l);
        v = spow(v, 1 / tone.w);

        if (lut.w > 0.5) {
            float3 x = (saturate(v) * 1023 + 0.5) / 1024;
            v = float3(curves.SampleLevel(linearClamp, float2(x.r, 0.5), 0).r,
                       curves.SampleLevel(linearClamp, float2(x.g, 0.5), 0).g,
                       curves.SampleLevel(linearClamp, float2(x.b, 0.5), 0).b);
        }
        if (misc.z > 0.5) v = applyHsl(v);

        l = dot(v, LUMA);
        float mx = max(max(v.r, v.g), v.b), mn = min(min(v.r, v.g), v.b);
        float chroma = saturate((mx - mn) / max(mx, 1e-3));
        v = l + (v - l) * tone.y * (1 + tone.z * (1 - chroma));

        if (lut.x > 0) v = lerp(v, lutTetra(lutLook, lut.z, v), lut.x);

        if (detail.z != 0) {
            float2 q = p * float2(mode.w, 1) / length(float2(mode.w, 1)) * 2;
            float r = smoothstep(1 - max(detail.w, 0.05), 1.05, length(q));
            v *= 1 - detail.z * r;
        }
    }
    // Dither triangular de 1 LSB: evita faixas ao sair de 10 bits/float para 8 bits.
    if (misc.x > 0.5) v += (hash(i.pos.xy) + hash(i.pos.xy + 17.3) - 1) / 255;
    return float4(saturate(v), 1);
}

// ---- Saída: RGB -> NV12 Rec.709 limitado, com divisão antes/depois ----
cbuffer Out : register(b1) { float4 split; } // posição (0 = só A), nível de mip, -, -
Texture2D<float4> imgA : register(t0);
Texture2D<float4> imgB : register(t1);
SamplerState mip : register(s1);

float3 pick(float2 uv)
{
    float3 a = imgA.SampleLevel(mip, uv, split.y).rgb, b = imgB.SampleLevel(mip, uv, split.y).rgb;
    return uv.x < split.x ? b : a;
}
float ps_y(V i) : SV_Target
{
    return (16 + 219 * dot(pick(i.uv), LUMA)) / 255;
}
float2 ps_uv(V i) : SV_Target
{
    float3 c = pick(i.uv);
    float y = dot(c, LUMA);
    return (128 + 224 * float2((c.b - y) / 1.8556, (c.r - y) / 1.5748)) / 255;
}
