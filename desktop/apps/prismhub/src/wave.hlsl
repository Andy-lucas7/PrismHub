// A onda da transmissão no PC. Mesma onda e mesma luz do Android (`Transfer.kt`), nascendo na borda de
// baixo (o celular fica embaixo do monitor), e o card do jogo em vidro muito desfocado.

Texture2D source : register(t0);   // a tela, ou o passo anterior do desfoque
Texture2D soft : register(t1);     // a tela desfocada
Texture2D cover_art : register(t2);
Texture2D words : register(t3);    // nome e aviso, BGRA pré-multiplicado
SamplerState linear_clamp : register(s0);

cbuffer Frame : register(b0) {
    float2 size;
    float time;        // segundos desde que a onda saiu
    float card_on;
    float4 card;       // centro, metade
    float4 cover_box;  // x, y, largura, altura
    float4 text_box;
    float radius;
    float cover_radius;
    float text_alpha;
    float unit_px;     // um pixel de desenho neste monitor
    float2 blur_step;
    float2 pad;
};

struct Pixel { float4 position : SV_Position; float2 uv : TEXCOORD0; };

Pixel vertex(uint id : SV_VertexID) {
    Pixel o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.position = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float4 shrink(Pixel i) : SV_Target {
    float w, h;
    source.GetDimensions(w, h);
    float2 t = 1.0 / float2(w, h);
    return 0.25 * (source.Sample(linear_clamp, i.uv + t * float2(-1, -1)) + source.Sample(linear_clamp, i.uv + t * float2(1, -1))
        + source.Sample(linear_clamp, i.uv + t * float2(-1, 1)) + source.Sample(linear_clamp, i.uv + t * float2(1, 1)));
}

float4 blur(Pixel i) : SV_Target {
    static const float weight[7] = { 0.1438, 0.1351, 0.1118, 0.0815, 0.0524, 0.0297, 0.0176 };
    float4 sum = source.Sample(linear_clamp, i.uv) * weight[0];
    for (int k = 1; k < 7; k++) {
        float2 d = blur_step * (k * 1.5);
        sum += (source.Sample(linear_clamp, i.uv + d) + source.Sample(linear_clamp, i.uv - d)) * weight[k];
    }
    return float4(sum.rgb / 1.0000, 1);
}

float rounded(float2 p, float2 half_size, float r) {
    float2 q = abs(p) - half_size + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float hash(float2 p) {
    return frac(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453);
}

// Ruído liso: valores sorteados numa grade, misturados entre os vizinhos.
float wavy(float2 p) {
    float2 cell = floor(p), f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    return lerp(lerp(hash(cell), hash(cell + float2(1, 0)), f.x), lerp(hash(cell + float2(0, 1)), hash(cell + float2(1, 1)), f.x), f.y);
}

float3 spectrum(float x) {
    return saturate(0.74 + 0.26 * cos(6.2831 * (x + float3(0.0, 0.67, 0.33))));
}

float4 main(Pixel i) : SV_Target {
    float2 p = i.position.xy;
    float unit = max(size.x, size.y) * 0.5;
    float2 v = p - float2(size.x * 0.5, size.y);
    float d = max(length(v), 1.0);
    float T = max(time, 0.0);
    float reach = exp(-d / (unit * 0.29));
    float fade = 1.0 - smoothstep(1.4, 2.1, time);

    float h = 0.0;
    for (int k = 0; k < 3; k++) {
        float t = time - k * 0.20;
        if (t > 0.0) {
            float x = (d - t * unit * 1.15) / (unit * (0.075 + t * 0.07));
            h += exp(-x * x) * sin(x * 3.1) / (1.0 + k * 0.8);
        }
    }
    h *= 4.0 * reach * exp(-T * 0.55) * fade;

    // Ondulação suave e sem separar as cores: a tela do PC se mexe, sem parecer quebrada
    float2 off = v / d * h * unit * 0.06;
    float3 c = source.SampleLevel(linear_clamp, (p - off) / size, 0).rgb;

    float gather = smoothstep(-0.32, 0.0, time) * fade;
    float spread = unit * (0.075 + T * 0.80);
    float diffuse = exp(-(v.x * v.x) / (spread * spread * 2.0) - (v.y * v.y) / (spread * spread * 0.8))
        * pow(unit * 0.075 / spread, 0.35) * exp(-T * 0.9);
    float dot_light = exp(-(v.x * v.x) / (unit * unit * 0.012) - (v.y * v.y) / (unit * unit * 0.004)) * exp(-T * 4.0);
    float x = (d - T * unit * 1.15) / (unit * (0.10 + T * 0.08));
    float front = exp(-x * x) * reach * 2.6 * step(0.0, time);
    float3 tint = spectrum(v.x / unit + d / (unit * 0.8) - T * 0.5);
    float3 light = saturate((dot_light * 1.2 + diffuse * 0.85 + tint * (diffuse * 0.75 + front * 0.75)) * gather);

    c = 1.0 - (1.0 - c) * (1.0 - light);
    c += max(h, 0.0) * 0.06 * reach;
    // A cópia capturada (um quadro atrasada) só entra onde a onda de fato desloca a tela. No resto fica a
    // tela de verdade, ao vivo, só com a luz por cima: sem rastro nem imagem dobrada.
    float bent = smoothstep(0.35, 1.6, length(off));
    float glow = max(light.r, max(light.g, light.b));
    float4 result = lerp(float4(light, glow), float4(saturate(c), 1.0), bent);

    if (card_on > 0.0) {
        float edge = rounded(p - card.xy, card.zw, radius);
        float inside = saturate(0.5 - edge);
        float shadow = 0.42 * exp(-max(edge, 0.0) / (24.0 * unit_px)) * (1.0 - inside) * card_on;
        result = float4(result.rgb * (1.0 - shadow), result.a + shadow * (1.0 - result.a));
        if (inside > 0.0) {
            // Vidro fosco: as cores de trás, muito espalhadas e mais vivas, só um pouco escurecidas (o
            // bastante para o texto branco se ler sobre uma tela clara), sem borda. O que se vê através
            // dele vem levemente torto: curva perto da beirada, como vidro grosso, e ondula devagar.
            float2 from = p - card.xy;
            float2 q = abs(from) - card.zw + radius;
            float2 normal = sign(from) * (max(q.x, q.y) > 0.0 ? normalize(max(q, 0.0)) : (q.x > q.y ? float2(1, 0) : float2(0, 1)));
            float depth = saturate(-edge / (38.0 * unit_px));
            float2 warp = float2(wavy(p / (46.0 * unit_px)), wavy(p / (46.0 * unit_px) + 19.3)) - 0.5;
            float2 seen = p - normal * (1.0 - depth) * (1.0 - depth) * 58.0 * unit_px + warp * 34.0 * unit_px;
            float3 glass = soft.SampleLevel(linear_clamp, seen / size, 0).rgb;
            float luma = dot(glass, float3(0.299, 0.587, 0.114));
            glass = saturate(lerp(luma.xxx, glass, 1.35));
            glass *= 1.0 - 0.45 * smoothstep(0.25, 0.85, luma);
            glass = lerp(glass, float3(0.05, 0.055, 0.065), 0.14);
            glass = 1.0 - (1.0 - glass) * (1.0 - light * 0.45);
            glass += (hash(p) - 0.5) * 0.018;
            float2 half_cover = cover_box.zw * 0.5;
            float art = saturate(0.5 - rounded(p - cover_box.xy - half_cover, half_cover, cover_radius));
            float4 picture = cover_art.SampleLevel(linear_clamp, (p - cover_box.xy) / max(cover_box.zw, 1.0), 0);
            glass = lerp(glass, picture.rgb + glass * (1.0 - picture.a), art);
            float2 at = (p - text_box.xy) / text_box.zw;
            if (all(at >= 0.0) && all(at <= 1.0)) {
                float4 ink = words.SampleLevel(linear_clamp, at, 0) * text_alpha;
                glass = ink.rgb + glass * (1.0 - ink.a);
            }
            float cover_card = inside * card_on;
            result = float4(glass, 1.0) * cover_card + result * (1.0 - cover_card);
        }
    }
    return result;
}
