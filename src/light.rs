//! Pinta o que desce do alto da tela, na placa de vídeo. As outras animações estão em `falls.glsl`; as camadas da luz são as do Voice Glow, de Jakub Antalik (MIT):
//! a luz de dentro, o fio na borda, o brilho largo e o arco branco com franjas. `dots` troca tudo por pontinhos quadrados.
use ditado::glow::{Frame, LOBES};
use ditado::ring::Style;
use eframe::egui::{self, PaintCallback, Rect, Ui};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::Arc;

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    uv = vec2(p.x + 1.0, 1.0 - p.y) * 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}";

const FRAGMENT: &str = "#version 330
uniform vec3 lobes[7];
uniform vec3 colors[7];
uniform vec3 fringes[3];
uniform vec2 size;
uniform vec4 hole;
uniform vec2 soft;
uniform float shade, edge, low, scale, px, h, w, lift, glow, bend, level, dots, show;
in vec2 uv;
out vec4 color;
vec4 over(vec4 a, vec4 b) { return a + b * (1.0 - a.a); }
// 1 no meio, 0 na borda; quanto maior `n`, mais cedo cai.
float range(vec2 p, vec2 r, float n) { vec2 q = p / r; return pow(clamp(1.0 - dot(q, q), 1e-4, 1.0), n); }
vec4 stack(vec2 p, vec2 by, float a, float fade) {
    vec4 sum = vec4(0.0);
    for (int i = 6; i >= 0; i--) {
        vec2 q = (p - vec2(lobes[i].x, 0.0)) / (lobes[i].yz * by);
        float k = clamp(1.0 - dot(q, q) / (fade * fade), 0.0, 1.0);
        // o original borra esta camada: aqui a rampa já nasce macia
        k = k * k;
        sum = over(vec4(colors[i], 1.0) * (a * k), sum);
    }
    return sum;
}
// o arco: um sino que desce com a voz e volta para trás da borda nas pontas
float bell(float x) {
    float t = clamp(x / (127.5 * w), -1.0, 1.0);
    float s = 0.87 * (t < 0.0 ? 0.88 : 1.12);
    float end = exp(-pow(1.0 / s, 1.75));
    float v = max(0.0, (exp(-pow(abs(t) / s, 1.75)) - end) / (1.0 - end));
    return -27.0 + (64.0 * h + lift) * 0.35 * v;
}
float away(vec2 p, vec2 by) {
    vec2 q = p - by;
    float slope = (bell(q.x + 1.0) - bell(q.x - 1.0)) * 0.5;
    return (q.y - bell(q.x)) * inversesqrt(1.0 + slope * slope);
}
float ends(float x) { return clamp((1.0 - abs(x) / (127.5 * w)) / 0.36, 0.0, 1.0); }
float erf(float x) { x = clamp(x, -3.0, 3.0); return tanh(x * (1.1284 + 0.1009 * x * x)); }
float line(float wide, float blur, float d) { float s = blur * 1.41421; return 0.5 * (erf((wide * 0.5 - d) / s) + erf((wide * 0.5 + d) / s)); }
float ridge(float d) {
    float wide = 30.1 * (1.0 + 0.35 * level);
    return 0.16 * line(wide, 3.76, d) + 0.2 * line(wide * 0.72, 3.76, d) + 0.26 * line(wide * 0.46, 3.76, d) + 0.34 * line(wide * 0.22, 3.76, d);
}
vec4 smooth_light(vec2 p, float bloom) {
    float base = glow;
    vec4 inner = stack(p, vec2(0.585, 1.125), 0.46, 0.75) * range(p, vec2(127.5 * w, 64.0 * h + lift), 1.5) * max(0.0, 1.0 - p.y / 28.0) * min(1.0, base * 0.47);
    vec4 wide = stack(p, vec2(0.7475, 1.875), 0.9, 0.77) * range(p, vec2(150.0 * w, 130.0 * h + lift), 4.5) * min(1.0, base * bloom);
    return over(wide, inner);
}
vec4 arc(vec2 p) {
    float a = 0.42 * min(1.0, 0.93 * bend) * ends(p.x);
    float split = 0.89 * (0.35 + 0.65 * level);
    vec2 by = vec2(4.0 * split, 4.0 + 12.0 * split);
    vec4 sum = vec4(1.0) * (a * 0.3 * line(66.0 * (1.0 + 0.35 * level), 11.3, away(p, vec2(0.0))));
    sum = over(vec4(fringes[0], 1.0) * (a * ridge(away(p, by))), sum);
    sum = over(vec4(fringes[1], 1.0) * (a * 0.55 * ridge(away(p, by * 0.35))), sum);
    sum = over(vec4(fringes[2], 1.0) * (a * ridge(away(p, -by))), sum);
    return over(vec4(1.0) * (a * 0.9 * ridge(away(p, vec2(0.0)))), sum);
}
const float BAYER[16] = float[](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
vec4 pixels(vec2 at) {
    // a grade é em pontos inteiros da tela, para todos os quadradinhos saírem iguais
    float cell = max(3.0, floor(3.6 * px * max(scale, 0.7) + 0.5)), big = max(1.0, cell - max(1.0, floor(cell * 0.25)));
    vec2 q = at * px, id = floor(q / cell), mid = (id + 0.5) * cell;
    vec2 p = mid / px / scale;
    float dark = 1.0, sum = 0.0;
    vec3 hue = vec3(0.0);
    for (int i = 0; i < 7; i++) {
        vec2 e = (p - vec2(lobes[i].x, 0.0)) / (lobes[i].yz * vec2(0.7475, 1.875));
        float d2 = dot(e, e), k = exp(-d2 / 0.3844);
        dark *= 1.0 - 0.92 * pow(clamp(1.0 - d2 / 0.5625, 0.0, 1.0), 1.7);
        hue += colors[i] * k;
        sum += k;
    }
    float field = (1.0 - dark) * range(p, vec2(127.5 * w, 64.0 * h + lift), 3.0);
    float s = 3.225 * (1.0 + 0.35 * level), dy = (4.0 + 12.0 * 0.89 * (0.35 + 0.65 * level)) * 0.55, d = away(p, vec2(0.0));
    vec3 near = vec3(exp(-d * d / (s * s)), 0.6 * exp(-(d - dy) * (d - dy) / (s * s)), 0.6 * exp(-(d + dy) * (d + dy) / (s * s))) * (min(1.0, 0.93 * bend) * 0.85 * ends(p.x));
    float band = min(1.0, near.x + near.y + near.z);
    float raw = 1.0 - (1.0 - field * min(1.0, glow * 1.15)) * (1.0 - band);
    float v = min(1.0, pow(raw, 0.65) * 1.15), t = (BAYER[int(mod(id.y, 4.0)) * 4 + int(mod(id.x, 4.0))] + 0.5) / 16.0;
    if (raw <= 0.004 || sum + band < 0.001) return vec4(0.0);
    bool on = v >= t * 0.92 + 0.03;
    if (!on && v < 0.06) return vec4(0.0);
    hue = (hue + 2.5 * (vec3(near.x) + fringes[0] * near.y + fringes[2] * near.z)) / (sum + 2.5 * band);
    float grey = dot(hue, vec3(0.299, 0.587, 0.114));
    hue = clamp(grey + (hue - grey) * 1.35, 0.0, 1.0);
    hue += (1.0 - hue) * max(0.0, v - 0.7) / 0.3 * 0.6;
    hue = min(vec3(5.0), floor(hue * 5.0 + t)) / 5.0;
    float side = on ? min(cell, big * (1.0 + 0.6 * band)) : big * 0.42;
    vec2 off = abs(q - mid);
    return max(off.x, off.y) <= side * 0.5 ? vec4(hue, 1.0) * (on ? 1.0 : 0.16) : vec4(0.0);
}
";

const MAIN: &str = "
void main() {
    vec2 at = uv * size - vec2(size.x * 0.5, edge), p = at / scale;
    if (p.y < 0.0) { color = vec4(0.0); return; }
    vec4 sum;
    if (kind > 0.5) sum = falls(p);
    else if (dots > 0.5) sum = over(pixels(at), smooth_light(p, 0.4));
    else {
        sum = smooth_light(p, 0.89);
        float thread = clamp((1.5 - at.y) * px + 0.5, 0.0, 1.0);
        if (thread > 0.0) sum = over(stack(p, vec2(0.65, 1.25), 1.0, 0.75) * (range(p, vec2(127.5 * w, 64.0 * h + lift), 3.0) * min(1.0, glow * 1.16) * thread), sum);
        sum = over(arc(p), sum);
    }
    // some antes do fim do quadro, para nunca terminar num corte
    vec2 left = min(uv, 1.0 - uv) * size;
    // atrás das letras ela fica fraca, para dar para ler
    vec2 far = abs(uv * size - hole.xy) - hole.zw + 18.0;
    float away_ = min(max(far.x, far.y), 0.0) + length(max(far, 0.0)) - 18.0;
    if (soft.x < soft.y) sum *= mix(0.22, 1.0, smoothstep(soft.x, soft.y, away_));
    // e não passa do fim do vidro
    sum *= smoothstep(low, low - 18.0, uv.y * size.y);
    color = min(sum, 1.0) * smoothstep(0.0, 24.0 * scale, left.x) * smoothstep(0.0, 24.0 * scale, size.y - uv.y * size.y) * show;
    // a sombra entra aqui, e não por cima depois, para a conta de baixo valer para a cor final
    color = over(vec4(0.0, 0.0, 0.0, shade * (1.0 - smoothstep(-13.0, 17.0, away_))), color);
    // nesta janela, a cor exata (13, 11, 12) sai transparente e abre furinhos: usa a vizinha
    if (all(lessThan(abs(color.rgb * 255.0 - vec3(13.0, 11.0, 12.0)), vec3(0.6)))) color.g = 12.0 / 255.0;
}";

struct Gpu {
    program: glow::Program,
    array: glow::VertexArray,
}

impl Gpu {
    /// Nada se a placa não aceitar: o ditado continua, só sem a luz.
    fn new(gl: &glow::Context) -> Option<Gpu> {
        // SAFETY: chamadas comuns com o contexto que o egui deixou ativo.
        unsafe {
            let program = gl.create_program().ok()?;
            let fragment = [FRAGMENT, include_str!("falls.glsl"), MAIN].concat();
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, &fragment)] {
                let s = gl.create_shader(kind).ok()?;
                gl.shader_source(s, source);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    eprintln!("luz: {}", gl.get_shader_info_log(s));
                    return None;
                }
                gl.attach_shader(program, s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                eprintln!("luz: {}", gl.get_program_info_log(program));
                return None;
            }
            Some(Gpu { program, array: gl.create_vertex_array().ok()? })
        }
    }

    fn draw(&self, gl: &glow::Context, f: &Frame, size: [f32; 2], room: Room, scale: f32, px: f32, show: f32) {
        // SAFETY: os tamanhos batem com os declarados no shader; o egui refaz o estado dele depois.
        unsafe {
            let at = |n: &str| gl.get_uniform_location(self.program, n);
            gl.use_program(Some(self.program));
            gl.uniform_3_f32_slice(at("lobes").as_ref(), f.lobes.as_flattened());
            gl.uniform_3_f32_slice(at("colors").as_ref(), f.colors.as_flattened());
            gl.uniform_3_f32_slice(at("fringes").as_ref(), f.fringes.as_flattened());
            gl.uniform_3_f32_slice(at("bands").as_ref(), &f.bands);
            gl.uniform_2_f32(at("size").as_ref(), size[0], size[1]);
            let (mid, half) = (room.hole.center(), room.hole.size() * 0.5);
            gl.uniform_4_f32(at("hole").as_ref(), mid.x, mid.y, half.x, half.y);
            gl.uniform_2_f32(at("soft").as_ref(), room.soft[0], room.soft[1]);
            let kind = [Style::Light, Style::Ribbons, Style::Bars, Style::Drops, Style::Aurora, Style::Sparks].iter().position(|&s| s == f.style).unwrap_or(0);
            for (n, v) in [("edge", room.edge), ("shade", room.shade), ("low", room.low), ("scale", scale), ("px", px), ("h", f.h), ("w", f.w), ("lift", f.lift), ("glow", f.glow), ("bend", f.bend), ("level", f.level), ("dots", f.dots as u8 as f32), ("show", show), ("run", f.run), ("kind", kind as f32)] {
                gl.uniform_1_f32(at(n).as_ref(), v);
            }
            gl.bind_vertex_array(Some(self.array));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

thread_local!(static GPU: RefCell<Option<Option<Gpu>>> = const { RefCell::new(None) });

/// Por onde a animação passa: desce de `edge`, some em `low` e enfraquece dentro de `hole`, onde há letras, na faixa `soft` em volta da borda dele.
#[derive(Clone, Copy)]
pub struct Room {
    pub edge: f32,
    pub low: f32,
    pub hole: Rect,
    pub soft: [f32; 2], // os dois iguais: não enfraquece
    pub shade: f32, // a sombra atrás das letras, de 0 a 1
}

impl Room {
    /// Sem letras no caminho.
    pub fn free(edge: f32) -> Room {
        Room { edge, low: 1e5, hole: Rect::from_center_size(egui::pos2(-1e4, -1e4), egui::Vec2::ZERO), soft: [0.0; 2], shade: 0.0 }
    }
}

/// A animação desce de `room.edge` abaixo do alto de `rect`, no meio dele. `show`: de 0 (invisível) a 1.
pub fn paint(ui: &Ui, rect: Rect, frame: Frame, room: Room, scale: f32, show: f32) {
    const { assert!(LOBES == 7) }; // os mesmos do shader
    let size = [rect.width(), rect.height()];
    let room = Room { hole: room.hole.translate(-rect.min.to_vec2()), ..room };
    let callback = CallbackFn::new(move |info, painter| {
        GPU.with_borrow_mut(|g| {
            if let Some(g) = g.get_or_insert_with(|| Gpu::new(painter.gl())) {
                g.draw(painter.gl(), &frame, size, room, scale, info.pixels_per_point, show);
            }
        });
    });
    ui.painter().add(PaintCallback { rect, callback: Arc::new(callback) });
}
