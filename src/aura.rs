//! Pinta o anel de voz como luz, na placa de vídeo. As camadas são as do Voice Ring, de Jakub Antalik (MIT):
//! halo, brilho, franjas de cor, o fio de cada anel e um ponto de luz.
use ditado::ring::{Frame, RINGS, SEGS};
use eframe::egui::{PaintCallback, Rect, Ui};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::Arc;

/// O espectro em volta do anel, de 10 em 10 graus.
const COLORS: [[u8; 3]; 37] = [
    [255, 150, 90], [255, 146, 87], [255, 137, 94], [255, 124, 106], [255, 113, 117], [255, 104, 127], [255, 96, 137], [255, 88, 149], [255, 82, 161], [252, 80, 175],
    [244, 80, 191], [233, 80, 209], [221, 81, 226], [208, 80, 241], [195, 80, 252], [182, 80, 255], [167, 81, 255], [151, 83, 255], [134, 84, 255], [117, 86, 255],
    [102, 89, 255], [89, 92, 255], [76, 99, 255], [64, 108, 255], [52, 117, 255], [45, 125, 255], [50, 131, 255], [69, 131, 255], [105, 121, 255], [138, 105, 255],
    [165, 91, 255], [187, 90, 241], [210, 95, 212], [232, 100, 179], [246, 112, 150], [253, 137, 116], [255, 150, 90],
];

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    uv = vec2(p.x + 1.0, 1.0 - p.y) * 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}";

const FRAGMENT: &str = "#version 330
const int RINGS = 6, SEGS = 96;
uniform vec4 pts[RINGS * SEGS / 2];
uniform float alpha[RINGS];
uniform vec3 colors[37], outer, inner;
uniform float size, px, width, radius, angle, light, halo, fringe, show;
uniform vec4 spec;
in vec2 uv;
out vec4 color;
vec2 point(int i) { vec4 q = pts[i / 2]; return (i & 1) == 0 ? q.xy : q.zw; }
float away(vec2 p, vec2 a, vec2 b) {
    vec2 ab = b - a, d = p - a;
    d -= ab * clamp(dot(d, ab) / max(dot(ab, ab), 1e-9), 0.0, 1.0);
    return dot(d, d);
}
float erf(float x) { return sign(x) * sqrt(max(1e-7, 1.0 - exp(-1.2732 * x * x))); }
// um traço de largura w borrado em 3,7 pontos, a d do centro dele
float blurred(float w, float d) { const float s = 3.7 * 1.41421; return 0.5 * (erf((w * 0.5 - d) / s) + erf((w * 0.5 + d) / s)); }
float crisp(float w, float d) { return clamp((w * 0.5 - d) * px + 0.5, 0.0, 1.0) * min(1.0, w * px); }
void main() {
    vec2 p = uv * size, c = vec2(size * 0.5), v = p - c;
    float far = length(v);
    // some antes da borda, para o halo não terminar num corte
    float edge = 1.0 - smoothstep(size * 0.42, size * 0.5, far);
    if (edge <= 0.0) { color = vec4(0.0); return; }
    vec2 po = c + v / (1.0 + fringe), pi = c + v / (1.0 - fringe);
    float at = fract((atan(v.y, v.x) - angle) / 6.2831853) * 36.0;
    int i0 = int(at);
    vec3 hue = mix(colors[i0], colors[min(i0 + 1, 36)], at - float(i0));
    float s = length(p - spec.xy) / spec.z;
    float pool = s < 0.35 ? mix(1.0, 0.45, s / 0.35) : 0.45 * max(0.0, (1.0 - s) / 0.65);
    vec4 sum = vec4(0.0);
    for (int k = 0; k < RINGS; k++) {
        vec3 near = vec3(1e9);
        vec2 a = point(k * SEGS + SEGS - 1);
        for (int i = 0; i < SEGS; i++) {
            vec2 b = point(k * SEGS + i);
            near = min(near, vec3(away(p, a, b), away(po, a, b), away(pi, a, b)));
            a = b;
        }
        near = sqrt(near);
        float d = near.x, al = alpha[k];
        float hk = halo * light / float(RINGS), bk = light * 0.55 * al, w = width * 1.4;
        float glow = hk * (0.045 * blurred(radius * 0.7, d) + 0.075 * blurred(radius * 0.42, d) + 0.11 * blurred(radius * 0.24, d) + 0.16 * blurred(radius * 0.12, d))
                   + bk * (0.05 * blurred(16.0 * w, d) + 0.11 * blurred(8.0 * w, d) + 0.2 * blurred(4.0 * w, d));
        float core = 0.7 * al * (0.75 + 0.25 * light) * crisp(width, d);
        sum += vec4(hue, 1.0) * (glow + core);
        sum += vec4(outer, 1.0) * (0.16 * light * al * crisp(width * 1.4, near.y * (1.0 + fringe)));
        sum += vec4(inner, 1.0) * (0.22 * light * al * crisp(width * 1.4, near.z * (1.0 - fringe)));
        sum += vec4(min(1.0, spec.w * al) * pool * crisp(width * 2.2, d));
    }
    color = min(sum, 1.0) * edge * show;
    // nesta janela, a cor exata (13, 11, 12) sai transparente e abre furinhos: usa a vizinha
    if (all(lessThan(abs(color.rgb * 255.0 - vec3(13.0, 11.0, 12.0)), vec3(0.6)))) color.g = 12.0 / 255.0;
}";

struct Gpu {
    program: glow::Program,
    array: glow::VertexArray,
}

impl Gpu {
    /// Nada se a placa não aceitar: o ditado continua, só sem o anel.
    fn new(gl: &glow::Context) -> Option<Gpu> {
        // SAFETY: chamadas comuns com o contexto que o egui deixou ativo.
        unsafe {
            let program = gl.create_program().ok()?;
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let s = gl.create_shader(kind).ok()?;
                gl.shader_source(s, source);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    eprintln!("anel: {}", gl.get_shader_info_log(s));
                    return None;
                }
                gl.attach_shader(program, s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                eprintln!("anel: {}", gl.get_program_info_log(program));
                return None;
            }
            Some(Gpu { program, array: gl.create_vertex_array().ok()? })
        }
    }

    fn draw(&self, gl: &glow::Context, f: &Frame, wheel: &[[f32; 3]; 37], [outer, inner]: [[f32; 3]; 2], size: f32, px: f32, show: f32) {
        let points: Vec<f32> = f.points.iter().flatten().copied().collect();
        // SAFETY: os tamanhos batem com os declarados no shader; o egui refaz o estado dele depois.
        unsafe {
            let at = |n: &str| gl.get_uniform_location(self.program, n);
            gl.use_program(Some(self.program));
            gl.uniform_4_f32_slice(at("pts").as_ref(), &points);
            gl.uniform_1_f32_slice(at("alpha").as_ref(), &f.alpha);
            gl.uniform_3_f32_slice(at("colors").as_ref(), wheel.as_flattened());
            gl.uniform_3_f32_slice(at("outer").as_ref(), &outer);
            gl.uniform_3_f32_slice(at("inner").as_ref(), &inner);
            gl.uniform_4_f32_slice(at("spec").as_ref(), &f.spec);
            for (n, v) in [("size", size), ("px", px), ("width", f.width), ("radius", f.radius), ("angle", f.angle), ("light", f.intensity), ("halo", f.halo), ("fringe", f.fringe), ("show", show)] {
                gl.uniform_1_f32(at(n).as_ref(), v);
            }
            gl.bind_vertex_array(Some(self.array));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

thread_local!(static GPU: RefCell<Option<Option<Gpu>>> = const { RefCell::new(None) });

/// `wheel`: outras cores em volta dele. `show`: de 0 (invisível) a 1.
pub fn paint(ui: &Ui, rect: Rect, frame: Frame, wheel: Option<[[f32; 3]; 37]>, show: f32) {
    const { assert!(RINGS == 6 && SEGS == 96) }; // os mesmos do shader
    let size = rect.width();
    let part = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
    let edges = wheel.map_or([part([120, 232, 214]), part([64, 72, 255])], |w| [w[12], w[24]]);
    let wheel = wheel.unwrap_or(COLORS.map(part));
    let callback = CallbackFn::new(move |info, painter| {
        GPU.with_borrow_mut(|g| {
            if let Some(g) = g.get_or_insert_with(|| Gpu::new(painter.gl())) {
                g.draw(painter.gl(), &frame, &wheel, edges, size, info.pixels_per_point, show);
            }
        });
    });
    ui.painter().add(PaintCallback { rect, callback: Arc::new(callback) });
}
