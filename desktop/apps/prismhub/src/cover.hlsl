// Privacidade ao transmitir. Luzes: as gaussianas somadas sobre o preto da entrada do app.
// Mar de pontos: o mar visto de cima, um disco por célula. Cristas finas que se cruzam, espuma em
// renda que se desfaz atrás delas e brilhos soltos; o resto quase apagado.

struct Light {
    float4 place; // centro a partir do meio do monitor, desvios (frações do menor lado)
    float4 turn;  // cosseno, seno
    float4 color; // cor, força
};

cbuffer Frame : register(b0) {
    float4 monitors[4]; // x, y, largura, altura no quadro reduzido
    Light lights[9];
    uint4 count;  // monitores, lado da célula do mar, monitor deste desenho
    float4 time;  // fração da volta
};

float4 vertex(uint id : SV_VertexID) : SV_Position {
    return float4(float2((id << 1) & 2, id & 2) * float2(2, -2) + float2(-1, 1), 0, 1);
}

float4 main(float4 at : SV_Position) : SV_Target {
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

static const float LOOP = 36.0; // segundos; tudo abaixo fecha a volta sem emenda

float hash(int x, int y, int z) {
    uint n = (uint(x) * 1597334673u) ^ (uint(y) * 3812015801u) ^ (uint(z) * 2798796415u);
    n = (n ^ (n >> 15)) * 2246822519u;
    n ^= n >> 13;
    return (n >> 8) / 16777216.0;
}

// Ruído de valor em 3D; o terceiro eixo é o tempo e se repete a cada `period`.
float noise(float2 p, float z, int period) {
    float3 i = floor(float3(p, z));
    float3 u = float3(p, z) - i;
    u = u * u * (3 - 2 * u);
    int x = int(i.x), y = int(i.y);
    int a = int(i.z) % period, b = (a + 1) % period;
    float near = lerp(lerp(hash(x, y, a), hash(x + 1, y, a), u.x), lerp(hash(x, y + 1, a), hash(x + 1, y + 1, a), u.x), u.y);
    float far = lerp(lerp(hash(x, y, b), hash(x + 1, y, b), u.x), lerp(hash(x, y + 1, b), hash(x + 1, y + 1, b), u.x), u.y);
    return lerp(near, far, u.z);
}

// Distância entre os dois pontos mais próximos (bordas de Voronoi): a renda da espuma.
float lace(float2 p, float t) {
    int2 i = int2(floor(p));
    float f1 = 9, f2 = 9;
    for (int dy = -1; dy <= 1; dy++) {
        for (int dx = -1; dx <= 1; dx++) {
            int2 c = i + int2(dx, dy);
            float turns = hash(c.x, c.y, 303) < 0.5 ? 3 : 4;
            float ang = 6.2831853 * (hash(c.x, c.y, 101) + turns * t / LOOP);
            float2 q = c + 0.5 + 0.38 * float2(cos(ang), sin(ang + 6.28 * hash(c.x, c.y, 202)));
            float d = length(p - q);
            f2 = min(f2, max(f1, d));
            f1 = min(f1, d);
        }
    }
    return f2 - f1;
}

// Quanto de branco há na célula (0..1), em `p` (alturas de tela) no instante `t`.
float sea(float2 p, int2 cell, float t) {
    float2 warp = float2(noise(p * 2.3, t / 3, 12), noise(p * 2.3 + float2(31, 17), t / 3, 12)) - 0.5;
    float2 fine = float2(noise(p * 9, t / 1.5, 24), noise(p * 9 + float2(5, 9), t / 1.5, 24)) - 0.5;
    float grain = noise(p * 38, t * 2, 72);
    float v = 0, swell = 0;
    // Duas ondulações cruzadas: direção, cristas por altura de tela, cristas que passam por volta, força.
    static const float4 SHAPE[2] = { float4(0.34, 0.94, 2.3, 1.0), float4(-0.50, 0.87, 3.4, 0.62) };
    static const int CYCLES[2] = { 5, 8 };
    for (int k = 0; k < 2; k++) {
        float2 dir = SHAPE[k].xy;
        float gain = SHAPE[k].w;
        int cycles = CYCLES[k];
        float along = p.x * dir.y - p.y * dir.x;
        float s = dot(p, dir) * SHAPE[k].z + warp.x * 0.95 + fine.x * 0.16 - cycles * t / LOOP;
        float d = frac(-s); // atrás da crista
        swell += gain * cos(6.2831853 * s);
        // Trechos de crista que nascem e se desfazem.
        int key = ((int(floor(s + 0.5)) % cycles) + cycles) % cycles;
        float life = noise(float2(along * 2.6 + key * 7.3 + k * 40, key * 3.1), t / 2, 18);
        float alive = smoothstep(0.34, 0.64, life);
        float lip = exp(-min(d, (1 - d) * 4) / 0.035) * alive;
        float churn = exp(-d / 0.06) * alive * smoothstep(0.35, 0.75, grain);
        float foam = 0;
        float trail = exp(-d / 0.34) * smoothstep(0.0, 0.05, d) * smoothstep(0.24, 0.55, life);
        [branch] if (trail > 0.02) {
            float2 at = (p + fine * 0.10 + warp * 0.06) * 15;
            float width = 0.06 + 0.30 * exp(-d / 0.20);
            float net = 1 - smoothstep(width * 0.35, width, lace(at + float2(k * 11, 0), t));
            foam = trail * net * (0.45 + 0.75 * grain);
        }
        v = max(v, gain * max(lip * (0.65 + 0.45 * grain), max(churn, foam * 1.1)));
    }
    // Água: quase apagada, com o volume das ondas.
    float water = 0.04 + 0.11 * smoothstep(0.2, 1.5, swell) * noise(float2(p.x * 14, p.y * 30) + fine * 3, t, 36);
    // Brilhos pontuais nas faces das ondas.
    float g = hash(cell.x, cell.y, 7);
    float glint = 0;
    [branch] if (g < 0.11) {
        float tw = pow(max(0, sin(6.2831853 * (hash(cell.x, cell.y, 9) + t * floor(18 + 30 * g) / LOOP))), 14);
        float face = smoothstep(0.45, 0.8, noise(float2(p.x * 5, p.y * 7) + warp * 2, t / 2, 18)) * smoothstep(-0.2, 0.9, swell);
        glint = tw * face;
    }
    return saturate(max(v, max(water, glint)));
}

struct Dot {
    float4 at : SV_Position;
    float2 off : TEXCOORD0;    // px a partir do centro da célula
    nointerpolation float2 look : TEXCOORD1; // raio, opacidade
};

Dot dot_vertex(uint id : SV_VertexID, uint instance : SV_InstanceID) {
    float2 screen = monitors[count.z].zw;
    float size = count.y;
    uint cols = uint(ceil(screen.x / size));
    int2 cell = int2(instance % cols, instance / cols);
    float2 center = (cell + 0.5) * size;
    float v = sea(center / min(screen.x, screen.y), cell, time.x * LOOP);
    Dot o;
    o.look = float2((0.8 + (size - 0.8) * sqrt(v)) * 0.5, saturate(v * 1.35));
    o.off = (float2(id & 1, id >> 1) * 2 - 1) * min(o.look.x + 0.5, size * 0.5);
    o.at = float4((center + o.off) / screen * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float4 dot_pixel(Dot i) : SV_Target {
    float cover = saturate(i.look.x - length(i.off) + 0.5) * i.look.y;
    return float4(lerp(float3(3, 7, 14), float3(236, 244, 255), cover) / 255.0, 1);
}
