// Privacidade ao transmitir. Luzes: as gaussianas somadas sobre o preto da entrada do app.
// Mar de pontos: ondas vistas de cima. O desenho dos pontos segue o PatternWaves do React Bits (um
// disco por célula, do tamanho e brilho da onda, levantado pela altura): cristas longas avançando,
// espuma macia atrás, brilhos nas pontas e vales escuros.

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

// Uma célula do mar no instante `t`: quanto de branco ela tem e quanto a onda a levanta. `p` é em
// alturas de tela a partir do canto.
float2 sea(float2 p, int2 cell, float t) {
    float warp = noise(p * 1.4, t / 3, 12) - 0.5;
    float fine = noise(p * 6, t / 1.5, 24) - 0.5;
    float foam = 0, lips = 0, height = 0, face = 0;
    // A ondulação principal e uma cruzada, fraca: direção, cristas por altura de tela, força.
    static const float4 SWELL[2] = { float4(0.20, 0.98, 2.1, 1.0), float4(-0.42, 0.91, 3.3, 0.38) };
    static const int CYCLES[2] = { 6, 9 }; // cristas que passam por volta
    for (int k = 0; k < 2; k++) {
        float2 dir = SWELL[k].xy;
        float gain = SWELL[k].w;
        int cycles = CYCLES[k];
        float along = p.x * dir.y - p.y * dir.x;
        float s = dot(p, dir) * SWELL[k].z + warp * 0.70 + fine * 0.16 - cycles * t / LOOP + k * 0.37;
        float d = frac(-s); // 0 na crista, cresce para trás
        // Trechos da crista que ganham e perdem força.
        int key = ((int(floor(s + 0.5)) % cycles) + cycles) % cycles;
        float alive = smoothstep(0.12, 0.52, noise(float2(along * 1.7 + key * 7.3 + k * 40, key * 3.1), t / 2, 18));
        float lip = exp(-min(d / 0.10, (1 - d) / 0.035)) * (0.45 + 0.65 * alive);
        float patch = noise(p * 11 + float2(k * 5, 0), t, 36);
        float wash = exp(-d / 0.30) * smoothstep(0.02, 0.10, d) * alive * (0.20 + 1.15 * smoothstep(0.30, 0.72, patch));
        foam = max(foam, gain * max(lip, wash * 0.85));
        lips = max(lips, gain * lip);
        float c = cos(6.2831853 * s);
        height += gain * c;
        face += gain * (0.5 + 0.5 * c) * (0.5 + 0.5 * c);
    }
    // Água entre as cristas, quase apagada.
    float water = 0.05 + 0.13 * face * (0.7 + 0.6 * noise(float2(p.x * 9, p.y * 16), t, 36));
    // Brilhos que piscam nas pontas das ondas.
    float g = hash(cell.x, cell.y, 7);
    float glint = 0;
    [branch] if (g < 0.22) {
        float tw = pow(max(0, sin(6.2831853 * (hash(cell.x, cell.y, 9) + t * floor(18 + 30 * g) / LOOP))), 8);
        glint = tw * smoothstep(0.35, 0.8, lips);
    }
    return float2(saturate(max(foam * 0.92, max(water, glint * 1.2))), clamp(height * 0.22, -0.4, 0.4));
}

// Passo 1: um pixel por célula (a primeira fileira fica acima da tela).
float4 sea_field(float4 at : SV_Position) : SV_Target {
    float2 screen = monitors[count.z].zw;
    int2 cell = int2(at.xy) - int2(0, 1);
    float2 center = (cell + 0.5) * count.y;
    float2 look = sea(center / screen.y, cell, time.x * LOOP);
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
    o.look = float2(0.47 * size * max(sqrt(value.x), 0.14), fade * (0.22 + 0.78 * value.x));
    static const float2 CORNER[3] = { float2(0, -2), float2(1.732, 1), float2(-1.732, 1) };
    o.off = CORNER[id] * (o.look.x + 0.5);
    o.at = float4((center + o.off) / screen * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float4 dot_pixel(Dot i) : SV_Target {
    float white = saturate(i.look.x - length(i.off) + 0.5) * i.look.y;
    return float4(white, white, white, 1);
}
