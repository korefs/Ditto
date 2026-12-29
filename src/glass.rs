//! O vidro: entorta e borra o que está atrás, com um fio de luz na borda. Portado do LiquidGlass 1.0.3, de ybouane
//! (github.com/ybouane/liquidglass, MIT, ver `LICENSES.md`). O borrão aqui sai das reduções da própria placa de vídeo.
use ditado::behind::{Glass, Seen, Shot};
use eframe::egui::{PaintCallback, Rect, Ui};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    uv = vec2(p.x + 1.0, 1.0 - p.y) * 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}";

// tudo em pontos; `down` é quanto da janela fica acima da borda da tela, onde não há retrato
const FRAGMENT: &str = "#version 330
uniform sampler2D back;
uniform vec4 panel;
uniform vec2 size;
uniform float radius, down, px, blur, bend, tint, day, show;
in vec2 uv;
out vec4 color;
float box(vec2 p) {
    vec2 h = panel.zw * 0.5, q = abs(p) - h + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - radius;
}
const float ROUND = 24.0;
float bevel(vec2 p) { float d = clamp(-box(p), 0.0, ROUND); return sqrt(d * (2.0 * ROUND - d)); }
vec3 look(vec2 at, float lod) {
    vec2 real = vec2(size.x, size.y - down);
    at = clamp(at - vec2(0.0, down), vec2(0.5), real - 0.5);
    return textureLod(back, at / real, lod).rgb;
}
void main() {
    vec2 at = uv * size, p = at - panel.xy - panel.zw * 0.5;
    float d = box(p);
    float shade = 0.24 * exp(-pow(max(box(p - vec2(0.0, 2.0)), 0.0) / 9.0, 2.0) * 1.6);
    vec2 left = min(at, size - at);
    shade *= smoothstep(0.0, 12.0, min(left.x, size.y - at.y));
    if (d > 1.0) { color = vec4(0.0, 0.0, 0.0, shade * show); return; }
    float inside = max(-d, 0.0), least = min(panel.z, panel.w) * 0.5, edge = smoothstep(least * 0.35, 0.0, inside);
    vec2 slope = vec2(bevel(p + vec2(2.0, 0.0)) - bevel(p - vec2(2.0, 0.0)), bevel(p + vec2(0.0, 2.0)) - bevel(p - vec2(0.0, 2.0))) / 4.0;
    vec3 n = normalize(vec3(-slope, 1.0));
    // a luz dobra ao entrar e ao sair
    vec2 off = slope * (2.0 + bevel(p) / ROUND * 0.5) / 3.0 * bend * 34.0;
    vec2 split = n.xy * (edge * 0.7 + 0.3) * 5.0 * bend;
    float wide = 26.0 * pow(blur, 1.5) + 0.3, lod = max(0.0, log2(wide * px * 0.55));
    vec3 col = vec3(0.0);
    for (int i = 0; i < 16; i++) {
        float a = float(i) * 2.39996, r = sqrt((float(i) + 0.5) / 16.0) * wide;
        vec2 to = at + off + vec2(cos(a), sin(a)) * r;
        col += vec3(look(to + split, lod).r, look(to, lod).g, look(to - split, lod).b);
    }
    col /= 16.0;
    float grey = dot(col, vec3(0.299, 0.587, 0.114));
    col = clamp(mix(vec3(grey), col, 1.25), 0.0, 1.0);
    // escurece ou clareia, do lado contrário ao das letras
    col = mix(col, vec3(mix(0.03, 0.97, day)), tint * 0.85);
    float fres = pow(1.0 - n.z, 3.0);
    vec3 v = vec3(0.0, 0.0, 1.0);
    float shine = pow(max(dot(n, normalize(normalize(vec3(-0.4, -0.7, 1.0)) + v)), 0.0), 60.0) * 0.32 * edge
                + pow(max(dot(n, normalize(normalize(vec3(0.3, 0.6, 0.7)) + v)), 0.0), 50.0) * 0.18 * edge;
    shine *= smoothstep(9.0, 2.0, inside);
    float thread = smoothstep(-2.0, -1.0, d) * (1.0 - smoothstep(-0.8, 0.2, d));
    float lit = 0.35 + 0.65 * abs(dot(normalize(n.xy + 1e-4), normalize(vec2(-0.5, -0.85))));
    col += shine + thread * lit * 0.5 + fres * 0.08 + smoothstep(7.0, 0.0, inside) * 0.05;
    float mask = clamp(0.5 - d * px, 0.0, 1.0);
    color = vec4(min(col, 1.0) * mask, mask + shade * (1.0 - mask)) * show;
    // nesta janela, a cor exata (13, 11, 12) sai transparente e abre furinhos: usa a vizinha
    if (all(lessThan(abs(color.rgb * 255.0 - vec3(13.0, 11.0, 12.0)), vec3(0.6)))) color.g = 12.0 / 255.0;
}";

struct Gpu {
    program: glow::Program,
    array: glow::VertexArray,
    back: [(glow::Texture, u64); 2], // o da tela e o da amostra, com o número do último retrato
}

impl Gpu {
    /// Nada se a placa não aceitar: aí o fundo fica preto.
    fn new(gl: &glow::Context) -> Option<Gpu> {
        // SAFETY: chamadas comuns com o contexto que o egui deixou ativo.
        unsafe {
            let program = gl.create_program().ok()?;
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let s = gl.create_shader(kind).ok()?;
                gl.shader_source(s, source);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    eprintln!("vidro: {}", gl.get_shader_info_log(s));
                    return None;
                }
                gl.attach_shader(program, s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                eprintln!("vidro: {}", gl.get_program_info_log(program));
                return None;
            }
            Some(Gpu { program, array: gl.create_vertex_array().ok()?, back: [(gl.create_texture().ok()?, 0), (gl.create_texture().ok()?, 0)] })
        }
    }

    fn draw(&mut self, gl: &glow::Context, shot: &Shot, slot: usize, pane: &Pane, whole: Rect, px: f32) {
        let (tex, serial) = &mut self.back[slot];
        // SAFETY: os bytes batem com o tamanho declarado; o egui refaz o estado dele depois.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
            if *serial != shot.serial {
                *serial = shot.serial;
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, shot.size[0] as i32, shot.size[1] as i32, 0, glow::BGRA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&shot.pixels)));
                for (what, how) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, what, how as i32);
                }
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            let at = |n: &str| gl.get_uniform_location(self.program, n);
            gl.use_program(Some(self.program));
            gl.uniform_1_i32(at("back").as_ref(), 0);
            let r = pane.rect.translate(-whole.min.to_vec2());
            gl.uniform_4_f32(at("panel").as_ref(), r.left(), r.top(), r.width(), r.height());
            gl.uniform_2_f32(at("size").as_ref(), whole.width(), whole.height());
            for (n, v) in [("radius", pane.radius), ("down", pane.down), ("px", px), ("blur", pane.glass.blur), ("bend", pane.glass.bend), ("tint", pane.glass.tint), ("day", pane.day), ("show", pane.show)] {
                gl.uniform_1_f32(at(n).as_ref(), v);
            }
            gl.bind_vertex_array(Some(self.array));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

thread_local!(static GPU: RefCell<Option<Option<Gpu>>> = const { RefCell::new(None) });

#[derive(Clone, Copy)]
pub struct Pane {
    pub rect: Rect,
    pub radius: f32,
    pub down: f32, // quanto de `whole` fica acima do retrato
    pub glass: Glass,
    pub day: f32, // 0: letras claras, vidro mais escuro; 1: o contrário
    pub show: f32,
}

/// `seen` é o retrato do que está atrás de `whole`. `sample`: é a amostra das configurações, e não a tela.
pub fn paint(ui: &Ui, whole: Rect, pane: Pane, seen: &Seen, sample: bool) {
    let seen = seen.clone();
    let callback = CallbackFn::new(move |info, painter| {
        GPU.with_borrow_mut(|g| {
            if let (Some(g), Some(shot)) = (g.get_or_insert_with(|| Gpu::new(painter.gl())), &*seen.lock().unwrap()) {
                g.draw(painter.gl(), shot, sample as usize, &pane, whole, info.pixels_per_point);
            }
        });
    });
    ui.painter().add(PaintCallback { rect: whole, callback: Arc::new(callback) });
}

/// Uma paisagem de mentira, com linhas e cores, para ver o vidro trabalhar nas configurações.
pub fn sample() -> &'static Seen {
    static SAMPLE: OnceLock<Seen> = OnceLock::new();
    SAMPLE.get_or_init(|| Arc::new(Mutex::new(Some(scene(720, 246, false)))))
}

pub fn scene(w: usize, h: usize, bright: bool) -> Shot {
    let mut px = Vec::with_capacity(w * h * 4);
    let spots = [([0.12, 0.25], [255, 96, 120]), ([0.38, 0.9], [255, 190, 70]), ([0.62, 0.1], [70, 170, 255]), ([0.88, 0.7], [150, 90, 250]), ([0.5, 0.5], [60, 200, 160])];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = [0.0f32; 3];
            let mut all = 0.0;
            for (at, col) in spots {
                let d = ((u - at[0]) * 2.4f32).powi(2) + (v - at[1]).powi(2);
                let k = (-d * 7.0).exp() + 1e-4;
                all += k;
                for i in 0..3 {
                    c[i] += col[i] as f32 * k;
                }
            }
            c = c.map(|v| v / all);
            // linhas de texto de mentira
            let word = (x / 7 * 31 + y / 18 * 57) % 11;
            if y % 18 < 4 && word < 8 && (x / 180 + y / 72) % 3 != 1 {
                c = c.map(|v| v * 0.35);
            }
            if bright {
                c = c.map(|v| 255.0 - (255.0 - v) * 0.25);
            }
            px.extend([c[2] as u8, c[1] as u8, c[0] as u8, 255]);
        }
    }
    Shot::new([w, h], px)
}
