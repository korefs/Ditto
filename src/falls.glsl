// As outras animações que descem do alto da tela. `p` é em pontos, a partir do meio da borda.
uniform float kind, run;
uniform vec3 bands;
float hash(float n) { return fract(sin(n * 127.1) * 43758.5453); }
float noise(float x) { float i = floor(x), f = x - i; f = f * f * (3.0 - 2.0 * f); return mix(hash(i), hash(i + 1.0), f); }
vec3 hue(float x) { x = fract(x) * 7.0; int i = int(x); return mix(colors[i % 7], colors[(i + 1) % 7], smoothstep(0.0, 1.0, x - float(i))); }
float hump(float x, float wide) { float q = clamp(1.0 - x * x / (wide * wide), 0.0, 1.0); return q * q; }
float crisp(float d) { return clamp(0.5 - d * px * scale, 0.0, 1.0); }
float smin(float a, float b, float k) { float t = max(k - abs(a - b), 0.0) / k; return min(a, b) - t * t * k * 0.25; }

// fitas de cor que ondulam, uma por cima da outra
vec4 ribbons(vec2 p, float W, float H) {
    vec4 sum = vec4(0.0);
    float e = hump(p.x, W), seen = smoothstep(0.0, 0.2, e) * (0.6 + 0.4 * bend);
    for (int i = 0; i < 5; i++) {
        float k = float(i), way = i % 2 == 0 ? 1.0 : -1.0;
        float a = 0.019 + 0.005 * k, b = 0.043, u = p.x * a + run * way * (1.2 + 0.3 * k) + k * 1.9, v = p.x * b - run * (0.9 + 0.2 * k) + k * 2.7;
        float big = 0.08 + 0.3 * bands[i % 3] + 0.22 * level;
        float y = e * H * (0.4 + 0.12 * k + big * (0.65 * sin(u) + 0.3 * sin(v)));
        float slope = e * H * big * (0.65 * a * cos(u) * 1.0 + 0.3 * b * cos(v)) - 4.0 * p.x / (W * W) * sqrt(e) * y / max(e, 0.05);
        float d = (p.y - y) * inversesqrt(1.0 + slope * slope), deep = clamp(p.y / max(y, 1.0), 0.0, 1.0);
        float body = crisp(d) * (0.1 + 0.55 * deep * deep * deep);
        float light = 0.95 * exp(-d * d / 2.0) + 0.28 * exp(-abs(d) / 6.0);
        sum = over(vec4(mix(hue(k * 0.19 + p.x / (5.0 * W) + run * 0.03), vec3(1.0), 0.35 * exp(-d * d / 1.2)), 1.0) * (min(1.0, body + light) * seen), sum);
    }
    return sum;
}

// barrinhas penduradas, cada uma no seu ritmo
vec4 bars(vec2 p, float W, float H) {
    const float step_ = 12.5;
    vec4 sum = vec4(0.0);
    float here = floor(p.x / step_ + 0.5);
    for (int j = -2; j <= 2; j++) {
        float n = here + float(j), m = abs(n) / 11.0;
        if (m > 1.0) continue;
        float b = m < 0.5 ? mix(bands.x, bands.y, m * 2.0) : mix(bands.y, bands.z, m * 2.0 - 1.0);
        float v = bend * (0.45 + 0.55 * b) * (0.3 + 0.7 * noise(run * 3.4 + hash(n + 40.0) * 50.0)) * (1.0 - 0.72 * m * m);
        float tall = 1.0 + H * 1.55 * v, r = 3.7;
        float d = length(vec2(p.x - n * step_, p.y - clamp(p.y, 5.0 + r, 5.0 + r + tall))) - r;
        vec3 c = hue(n / 23.0 + run * 0.035);
        c = mix(c, vec3(1.0), 0.4 * smoothstep(0.35, 1.0, (p.y - 5.0) / (tall + 2.0 * r)));
        sum = over(vec4(c, 1.0) * crisp(d), sum + vec4(c, 1.0) * (0.4 * (0.25 + v) * exp(-max(d, 0.0) / 6.5)) * (1.0 - sum.a));
    }
    return sum;
}

// um líquido que escorre da borda, junta e separa
float liquid(vec2 p, float W, float H, out vec3 c) {
    float d = p.y - hump(p.x, W * 1.05) * (5.0 + 10.0 * bend), all = exp(-max(d, 0.0) * 0.12);
    c = hue(p.x / (2.6 * W) + run * 0.02) * all;
    for (int i = 0; i < 7; i++) {
        float k = float(i), x = (k - 3.0) * W * 0.235 + 7.0 * sin(run * 0.6 + k * 2.1), e = sqrt(hump(x, W * 1.1));
        float y = e * H * (0.12 + 0.95 * bend) * (0.55 + 0.45 * sin(run * (0.9 + 0.5 * hash(k + 3.0)) + k * 2.4)) - 3.0;
        float r = (6.0 + 4.5 * hash(k + 9.0) + 5.0 * bands[i % 3]) * (0.55 + 0.45 * e);
        float q = length(p - vec2(x, y)) - r, near = 1.6 * exp(-max(q, -8.0) * 0.12);
        d = smin(d, q, 20.0);
        c += hue(k / 7.0 + run * 0.02) * near;
        all += near;
    }
    c /= all;
    return d;
}
vec4 drops(vec2 p, float W, float H) {
    vec3 c, no;
    float d = liquid(p, W, H, c), seen = smoothstep(0.0, 0.12, hump(p.x, W * 1.05));
    vec2 g = vec2(liquid(p + vec2(1.0, 0.0), W, H, no), liquid(p + vec2(0.0, 1.0), W, H, no)) - d;
    float deep = clamp(-d / 9.0, 0.0, 1.0);
    vec3 n = normalize(vec3(g * (1.0 - deep), 0.3 + deep));
    vec3 body = c * (0.7 + 0.35 * deep) + vec3(1.0) * (0.75 * pow(max(dot(n, normalize(vec3(-0.45, -0.5, 0.75))), 0.0), 26.0) * step(d, 0.0) + 0.3 * pow(max(dot(n, normalize(vec3(0.5, 0.75, 0.35))), 0.0), 8.0));
    float halo = 0.32 * exp(-max(d, 0.0) / 8.0);
    return over(vec4(min(body, 1.0), 1.0) * crisp(d), vec4(c, 1.0) * halo) * seen;
}

// cortinas de luz, como as do céu do norte
vec4 aurora(vec2 p, float W, float H) {
    vec4 sum = vec4(0.0);
    float e = hump(p.x, W * 1.1);
    for (int i = 0; i < 4; i++) {
        float k = float(i), x = p.x + 17.0 * sin(p.x * 0.018 + run * 0.5 + k * 2.0) + 8.0 * sin(p.x * 0.045 - run * 0.8 + k);
        float low = max(1.0, sqrt(e) * H * (0.72 + 0.16 * k + 0.24 * sin(p.x * 0.024 + run * 0.7 + k * 2.4) + 0.4 * bands[i % 3]));
        float ray = 0.6 * noise(x * 0.10 + k * 17.0 + run * 0.3) + 0.4 * noise(x * 0.29 - run * 0.5 + k * 9.0), v = p.y / low;
        float a = (0.35 + 0.65 * v * v) * smoothstep(1.0, 0.62, v) * (0.18 + 0.95 * ray * ray * 1.4) * (0.5 + 0.4 * bend) * smoothstep(0.0, 0.3, e);
        sum = over(vec4(hue(k * 0.23 + v * 0.3 + run * 0.02), 1.0) * min(1.0, a), sum);
    }
    return sum;
}

// pontinhos de luz que caem e piscam
vec4 sparks(vec2 p, float W, float H) {
    float e = hump(p.x, W * 1.1), far = H * 1.5;
    vec4 sum = vec4(hue(p.x / (2.6 * W) + run * 0.03), 1.0) * (min(1.0, 0.3 + 0.6 * bend) * e * exp(-p.y / (5.0 + 11.0 * bend)));
    for (int i = 0; i < 4; i++) {
        float k = float(i), s = 12.0 + 4.0 * k;
        vec2 q = vec2(p.x + 5.0 * sin(run * 0.4 + k * 2.0), p.y - run * (15.0 + 8.0 * k)), id = floor(q / s), f = q - (id + 0.5) * s;
        float seed = hash(id.x * 1.73 + id.y * 9.17 + k * 0.7), more = hash(seed * 7.3 + 1.0), last = hash(seed * 3.1 + 2.0);
        float d = length(f - (vec2(more, last) - 0.5) * 0.5 * s), r = 0.9 + 1.5 * last;
        float on = smoothstep(0.0, 0.2, seed - (0.8 - 0.62 * bend)) * (0.45 + 0.55 * sin(run * 4.0 + seed * 60.0));
        float keep = sqrt(e) * clamp(1.0 - p.y / far, 0.0, 1.0) * smoothstep(s * 0.5, s * 0.32, max(abs(f.x), abs(f.y)));
        float a = max(0.0, on) * keep * min(1.0, smoothstep(r + 0.7, r - 0.5, d) + 0.45 * exp(-d / 2.6)) * 1.5;
        vec3 c = mix(hue(seed * 3.0 + run * 0.02), vec3(1.0), 0.45 * smoothstep(r, 0.0, d));
        sum = over(vec4(c, 1.0) * min(1.0, a), sum);
    }
    return sum;
}

vec4 falls(vec2 p) {
    float W = 104.0 * w, H = 54.0 * h;
    if (kind < 1.5) return ribbons(p, W, H);
    if (kind < 2.5) return bars(p, W, H);
    if (kind < 3.5) return drops(p, W, H);
    if (kind < 4.5) return aurora(p, W, H);
    return sparks(p, W, H);
}
