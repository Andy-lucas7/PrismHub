// Privacidade ao transmitir. Luzes: as gaussianas somadas sobre o preto da entrada do app.
// Mar de pontos: o mar visto de cima. A luz e os pontos seguem o PatternWaves do React Bits (um
// disco por célula, do tamanho e brilho da luz na onda, levantado pela altura), com cristas finas,
// espuma em renda e brilhos soltos por cima.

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

// Uma célula do mar no instante `t`: quanto de branco ela tem e quanto a onda a levanta. `p` é em
// alturas de tela a partir do canto, `q` em unidades de onda a partir do meio.
float2 sea(float2 p, float2 q, int2 cell, float t) {
    float2 warp = float2(noise(p * 2.3, t / 3, 12), noise(p * 2.3 + float2(31, 17), t / 3, 12)) - 0.5;
    float2 fine = float2(noise(p * 9, t / 1.5, 24), noise(p * 9 + float2(5, 9), t / 1.5, 24)) - 0.5;
    float grain = noise(p * 38, t * 2, 72);
    float foam = 0, swell = 0, height = 0;
    float2 slope = 0;
    // Duas ondulações cruzadas: direção, cristas por altura de tela, força da espuma, altura.
    static const float4 SHAPE[2] = { float4(0.34, 0.94, 1.9, 1.0), float4(-0.50, 0.87, 2.7, 0.62) };
    static const float TALL[2] = { 0.55, 0.34 };
    static const int CYCLES[2] = { 4, 6 };
    for (int k = 0; k < 2; k++) {
        float2 dir = SHAPE[k].xy;
        float gain = SHAPE[k].w;
        int cycles = CYCLES[k];
        float along = p.x * dir.y - p.y * dir.x;
        float s = dot(p, dir) * SHAPE[k].z + warp.x * 0.95 + fine.x * 0.16 - cycles * t / LOOP;
        float ph = 6.2831853 * s;
        float d = frac(-s); // atrás da crista
        swell += gain * cos(ph);
        height += TALL[k] * (cos(ph) + 0.25 * cos(2 * ph));
        slope -= TALL[k] * (sin(ph) + 0.5 * sin(2 * ph)) * 6.2831853 * SHAPE[k].z * 0.48 * dir;
        // Trechos de crista que nascem e se desfazem.
        int key = ((int(floor(s + 0.5)) % cycles) + cycles) % cycles;
        float life = noise(float2(along * 2.6 + key * 7.3 + k * 40, key * 3.1), t / 2, 18);
        float alive = smoothstep(0.34, 0.64, life);
        float lip = exp(-min(d, (1 - d) * 4) / 0.035) * alive;
        float churn = exp(-d / 0.06) * alive * smoothstep(0.35, 0.75, grain);
        float net = 0;
        float trail = exp(-d / 0.34) * smoothstep(0.0, 0.05, d) * smoothstep(0.24, 0.55, life);
        [branch] if (trail > 0.02) {
            float2 at = (p + fine * 0.10 + warp * 0.06) * 8.5;
            float width = 0.07 + 0.30 * exp(-d / 0.20);
            net = 1 - smoothstep(width * 0.35, width, lace(at + float2(k * 11, 0), t));
        }
        foam = max(foam, gain * max(lip * (0.65 + 0.45 * grain), max(churn, trail * net * (0.45 + 0.75 * grain) * 1.1 * (1 - 0.45 * smoothstep(0.09, 0.24, d)))));
    }
    // Marolas em cima, para o mar não ficar liso entre as cristas: direção, comprimento, altura.
    static const float4 SMALL[2] = { float4(0.342, 0.940, 0.30, 0.13), float4(-0.469, 0.883, 0.21, 0.10) };
    static const int PASSES[2] = { 11, 15 };
    for (int i = 0; i < 2; i++) {
        float2 dir = SMALL[i].xy;
        float n = 6.2831853 / SMALL[i].z;
        float group = noise(q * (1.4 + 0.5 * i) + float2(i * 13, i * 7), t / 2, 18);
        float a = SMALL[i].w * (0.2 + 1.6 * smoothstep(0.2, 0.8, group));
        float ph = dot(q, dir) * n + warp.x * 5 + fine.x * 1.5 - 6.2831853 * PASSES[i] * t / LOOP + i * 1.7;
        height += a * sin(ph);
        slope += a * cos(ph) * n * dir;
    }
    // Luz vinda do alto da tela.
    float3 normal = normalize(float3(-slope * 0.168, 1));
    float3 light = float3(0.13545, -0.76815, 0.62);
    float spec = pow(saturate(dot(normal, normalize(light + float3(0, 0, 1)))), 90) * 1.15;
    float hollow = 0.7 + 0.3 * saturate(height * 0.5 + 0.5);
    float tone = saturate(saturate(dot(normal, light)) * hollow * 0.78 + spec);
    tone = saturate((tone - 0.42) * 1.2 + 0.42);
    // Água sem espuma e brilhos pontuais.
    float water = 0.04 + 0.11 * smoothstep(0.2, 1.5, swell) * noise(float2(p.x * 14, p.y * 30) + fine * 3, t, 36);
    float g = hash(cell.x, cell.y, 7);
    float glint = 0;
    [branch] if (g < 0.11) {
        float tw = pow(max(0, sin(6.2831853 * (hash(cell.x, cell.y, 9) + t * floor(18 + 30 * g) / LOOP))), 14);
        float face = smoothstep(0.45, 0.8, noise(float2(p.x * 5, p.y * 7) + warp * 2, t / 2, 18)) * smoothstep(-0.2, 0.9, swell);
        glint = tw * face;
    }
    float white = saturate(max(foam, max(water, glint)) * 1.2);
    return float2(max(pow(tone, 2.2) * 0.36, white), clamp(height * 0.1764, -0.48, 0.48));
}

// Passo 1: um pixel por célula (a primeira fileira fica acima da tela).
float4 sea_field(float4 at : SV_Position) : SV_Target {
    float2 screen = monitors[count.z].zw;
    int2 cell = int2(at.xy) - int2(0, 1);
    float2 center = (cell + 0.5) * count.y;
    float2 look = sea(center / screen.y, (center - screen * 0.5) / (0.48 * screen.y), cell, time.x * LOOP);
    return float4(look.x, look.y + 0.5, 0, 1);
}

Texture2D<float4> cells : register(t0);

struct Dot {
    float4 at : SV_Position;
    float2 off : TEXCOORD0; // px a partir do centro do ponto
    nointerpolation float2 look : TEXCOORD1; // raio, opacidade
};

// Passo 2: um triângulo que envolve o disco de cada célula.
Dot dot_vertex(uint id : SV_VertexID, uint instance : SV_InstanceID) {
    float2 screen = monitors[count.z].zw;
    float size = count.y;
    uint cols = uint(ceil(screen.x / size));
    int2 texel = int2(instance % cols, instance / cols);
    float2 value = cells.Load(int3(texel, 0)).xy;
    float2 center = (texel - int2(0, 1) + 0.5) * size;
    // Véu nas bordas.
    float fade = 1 - smoothstep(0.8, 1.45, length(center / screen * 2 - 1));
    center.y += (value.y - 0.5) * size;
    Dot o;
    o.look = float2(0.45 * size * max(sqrt(value.x), 0.14), fade * (0.22 + 0.78 * value.x));
    static const float2 CORNER[3] = { float2(0, -2), float2(1.732, 1), float2(-1.732, 1) };
    o.off = CORNER[id] * (o.look.x + 0.5);
    o.at = float4((center + o.off) / screen * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float4 dot_pixel(Dot i) : SV_Target {
    float white = saturate(i.look.x - length(i.off) + 0.5) * i.look.y;
    return float4(white, white, white, 1);
}
