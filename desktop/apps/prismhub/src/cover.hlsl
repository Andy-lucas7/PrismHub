// Privacidade ao transmitir. Luzes: as gaussianas somadas sobre o preto da entrada do app.
// Mar de pixels: quadrados brancos que crescem e somem conforme as ondas, vistas de cima.

struct Light {
    float4 place; // centro a partir do meio do monitor, desvios (frações do menor lado)
    float4 turn;  // cosseno, seno
    float4 color; // cor, força
};

cbuffer Frame : register(b0) {
    float4 monitors[4]; // x, y, largura, altura no quadro reduzido
    Light lights[9];
    uint4 count;  // monitores, lado da célula do mar
    float4 time;  // fração da volta
};

float4 vertex(uint id : SV_VertexID) : SV_Position {
    return float4(float2((id << 1) & 2, id & 2) * float2(2, -2) + float2(-1, 1), 0, 1);
}

// Uma onda: direção e comprimento em células, voltas inteiras por volta do tempo (sem emenda).
float wave(float2 p, float2 k, float turns) {
    return sin(6.2831853 * (dot(p, k) - turns * time.x));
}

float3 sea(float2 at) {
    float size = count.y;
    float2 cell = floor(at / size);
    // O desvio lento curva as cristas, para não parecerem listras.
    float2 p = cell + 3.0 * float2(wave(cell, float2(0.011, 0.023), 2), wave(cell, float2(-0.027, 0.009), 3));
    float h = 0.45 * wave(p, float2(0.030, 0.038), 5)
        + 0.30 * wave(p, float2(-0.021, 0.055), 7)
        + 0.15 * wave(p, float2(0.083, 0.017), 9)
        + 0.10 * wave(p, float2(-0.064, -0.091), 13);
    h = pow(saturate(0.5 + 0.55 * h), 1.8);
    // Lado em passos de 2 px: o quadrado cresce por igual dos dois lados.
    float side = 2.0 * round(lerp(1.0, size * 0.5 - 1.0, h));
    float2 off = abs(at - (cell + 0.5) * size);
    float inside = all(off < side * 0.5);
    float3 night = float3(0.012, 0.016, 0.028);
    return lerp(night, float3(0.92, 0.95, 1.0), inside * (0.18 + 0.82 * h));
}

float4 main(float4 at : SV_Position) : SV_Target {
    if (count.y > 0) return float4(sea(at.xy), 1);
    float3 sum = 0;
    for (uint m = 0; m < count.x; m++) {
        float2 d = at.xy - monitors[m].xy;
        if (any(d < 0) || any(d >= monitors[m].zw)) continue;
        float side = min(monitors[m].z, monitors[m].w);
        float2 p = (d - monitors[m].zw * 0.5) / side;
        for (uint i = 0; i < 9; i++) {
            float2 o = p - lights[i].place.xy;
            float2 c = lights[i].turn.xy;
            float len = length(float2(dot(o, c), dot(o, float2(-c.y, c.x))) / lights[i].place.zw);
            // Gaussiana cortada em 3σ com borda suave, como a textura da entrada.
            sum += lights[i].color.rgb * lights[i].color.a * exp(-0.5 * len * len) * saturate((3.0 - len) / 0.45);
        }
        break;
    }
    // Um fio de ruído contra faixas no degradê.
    float noise = frac(52.9829189 * frac(dot(at.xy, float2(0.06711056, 0.00583715)))) - 0.5;
    return float4(saturate(sum + noise / 255.0), 1);
}
