//! Mezcla de vídeo en la tarjeta gráfica: imagen de cada plato, transición con el crossfader y efectos en cadena.
use crate::film::{H, Picture, W};
use eframe::{egui, glow::{self, HasContext, PixelUnpackData}};
use std::collections::HashMap;
type Item = (&'static str, &'static str);
/// Disponible en cada efecto: src(p) imagen, old(p) cuadro anterior, amt 0-1, time, beat (fase 0-1), level, hash(p).
pub const EFFECTS: [Item; 18] = [
    ("Mosaico", "float n=mix(160.,14.,amt)*(1.-.3*(1.-beat));vec2 g=vec2(n,n*.5625);return src((floor(p*g)+.5)/g);"),
    ("Espejo", "vec2 q=vec2(p.x>.5?1.-p.x:p.x,p.y);return mix(src(p),src(q),step(.01,amt)*min(1.,amt*2.));"),
    ("Caleidoscopio", "vec2 c=(p-.5)*vec2(1.777,1.);float n=3.+floor(amt*7.),s=6.28318/n,a=atan(c.y,c.x)+time*.15;a=abs(mod(a,s)-s*.5);return src(fract(vec2(cos(a),sin(a))*length(c)*vec2(.5625,1.)+.5));"),
    ("Color partido", "float d=amt*.05*(.3+(1.-beat));return vec3(src(p+vec2(d,0)).r,src(p).g,src(p-vec2(d,0)).b);"),
    ("Oleaje", "return src(p+amt*.05*vec2(sin(p.y*18.+time*2.),cos(p.x*14.+time*1.6)));"),
    ("Zoom al pulso", "float z=1.-amt*.35*pow(1.-beat,2.);return src((p-.5)*z+.5);"),
    ("Destello", "return src(p)+vec3(amt*.7*pow(1.-beat,4.));"),
    ("Estela", "return max(src(p),old((p-.5)*.985+.5)*(.55+.42*amt));"),
    ("Negativo", "vec3 c=src(p);return mix(c,1.-c,amt);"),
    ("Giro de color", "vec3 c=src(p),k=vec3(.57735);float a=time*.6+amt*6.283;return c*cos(a)+cross(k,c)*sin(a)+k*dot(k,c)*(1.-cos(a));"),
    ("Blanco y negro", "vec3 c=src(p);float g=dot(c,vec3(.3,.59,.11));return mix(c,vec3(smoothstep(.08,.85,g)),amt);"),
    ("Contornos", "vec2 e=1./res;vec3 a=abs(src(p+vec2(e.x,0))-src(p-vec2(e.x,0)))+abs(src(p+vec2(0,e.y))-src(p-vec2(0,e.y)));return mix(src(p),a*3.,amt);"),
    ("Televisor viejo", "vec2 c=p-.5;c*=1.+amt*.45*dot(c,c);vec2 q=c+.5;vec3 k=src(q)*(1.-.45*amt*step(.5,fract(q.y*res.y/4.)));k*=1.-1.6*amt*dot(c,c);return k*step(0.,q.x)*step(q.x,1.)*step(0.,q.y)*step(q.y,1.);"),
    ("Señal rota", "float r=floor(p.y*24.),h=hash(vec2(r,floor(time*7.)));float d=step(1.-amt*.6,h)*(h-.5)*.35*(1.-beat);return vec3(src(p+vec2(d,0)).r,src(p+vec2(d*.6,0)).g,src(p-vec2(d,0)).b);"),
    ("Túnel", "vec2 c=(p-.5)*vec2(1.777,1.);float r=length(c);vec2 q=vec2(atan(c.y,c.x)/6.28318+.5,.12/max(r,.02)+time*.25);return mix(src(p),src(abs(fract(q)*2.-1.))*smoothstep(0.,.25,r),amt);"),
    ("Serigrafía", "vec3 c=src(p);float n=mix(16.,3.,amt);return floor(c*n+.5)/n;"),
    ("Trama", "float n=mix(150.,45.,amt);vec2 g=p*vec2(n,n*.5625),q=(floor(g)+.5)/vec2(n,n*.5625);vec3 c=src(q);float l=dot(c,vec3(.333));return c*1.5*smoothstep(.08,-.08,length(fract(g)-.5)-sqrt(l)*.68);"),
    ("Muro de pantallas", "float n=1.+floor(amt*4.);vec2 g=p*n,f=fract(g);float b=mod(floor(g.x)+floor(g.y),2.);vec3 c=src(f);return n>1.?mix(c,c.gbr,b*.6):c;"),
];
/// Lo que se ve cuando la canción no tiene vídeo.
pub const VISUALS: [Item; 4] = [
    ("Marea", "vec3 c=tint*.10;for(int i=0;i<7;i++){float f=float(i);float y=.12+f*.11+.05*sin(p.x*(4.+f)+time*(.5+f*.12)+f*2.)*(1.+level*2.);c=mix(tint*(.22+f*.13),c,smoothstep(y-.004,y+.004,p.y)*1.);if(p.y<y)break;}return c;"),
    ("Órbitas", "vec2 q=(p-.5)*vec2(1.777,1.);vec3 c=tint*.08;for(int i=0;i<18;i++){float f=float(i);float r=.08+f*.024+.05*level;float a=time*(1.3-f*.05)+f*2.4;float d=length(q-r*vec2(cos(a),sin(a)));c+=mix(tint,vec3(1),f/30.)*.0035/(d*d*9.+.004)*(.4+.6*(1.-beat))*.25;}return c;"),
    ("Azulejos", "vec2 g=p*vec2(16.,9.),i=floor(g),f=abs(fract(g)-.5);float h=hash(i+floor(time*2.)),o=step(.62-.4*level,h);float m=smoothstep(.46,.42,max(f.x,f.y));return tint*(.12+o*(.4+.6*(1.-beat)))*m*(.6+.5*h);"),
    ("Amanecer", "vec2 q=(p-vec2(.5,.18))*vec2(1.777,1.);float a=atan(q.y,q.x),r=length(q),s=smoothstep(-.1,.1,sin(a*18.+time*.7));vec3 c=mix(tint*.18,tint*.6,s)*(1.-r*.55);float R=.2+.05*level;return p.y<.18?tint*.07:mix(vec3(1.,.93,.82),c,smoothstep(R-.004,R+.004,r));"),
];
pub const TRANSITIONS: [Item; 6] = [
    ("Fundido", "return mix(src(p),old(p),k);"),
    ("Cortina", "return mix(src(p),old(p),smoothstep(-.03,.03,k*1.06-.03-p.x));"),
    ("Iris", "float d=length((p-.5)*vec2(1.777,1.));return mix(old(p),src(p),smoothstep(-.02,.02,d-k*1.06+.02));"),
    ("Empuje", "return p.x+k<1.?src(p+vec2(k,0.)):old(p+vec2(k-1.,0.));"),
    ("Arena", "float h=hash(floor(p*vec2(120.,68.)));return h<k?old(p):src(p);"),
    ("Persiana", "return fract(p.y*10.)<k?old(p):src(p);"),
];
/// Los que se instalan desde la Tienda, con su explicación. Los doce primeros de EFFECTS vienen puestos.
pub const MORE: [(&str, &str, &str); 8] = [
    ("Acuarela", "Manchas suaves, como pintura mojada", "vec2 e=(2.+amt*10.)/res;vec3 a=vec3(9.);float m=9.;for(int i=0;i<4;i++){vec2 o=vec2(i==0||i==3?-1.:1.,i<2?-1.:1.)*e;vec3 c=(src(p)+src(p+o)+src(p+o*vec2(1.,0.))+src(p+o*vec2(0.,1.)))*.25;vec3 d=abs(src(p+o)-c)+abs(src(p+o*vec2(1.,0.))-c);float v=d.r+d.g+d.b;if(v<m){m=v;a=c;}}return a;"),
    ("Visión nocturna", "Verde, con grano y borde oscuro", "vec3 c=src(p);float g=dot(c,vec3(.3,.59,.11))*1.4+(hash(floor(p*res*.5)+fract(time)*91.)-.5)*.25;float d=1.-smoothstep(.3,.62,length((p-.5)*vec2(1.2,1.)));return mix(c,vec3(.12,1.,.3)*g*d,amt);"),
    ("Remolino", "La imagen gira hacia el centro", "vec2 c=(p-.5)*vec2(1.777,1.);float r=length(c),a=atan(c.y,c.x)+amt*5.*smoothstep(.6,0.,r)*(1.+.25*sin(time));return src(vec2(cos(a),sin(a))*r*vec2(.5625,1.)+.5);"),
    ("Cristal roto", "Trozos que se separan con el golpe", "vec2 g=p*vec2(9.,5.),i=floor(g);float m=9.;vec2 k=i;for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){vec2 c=i+vec2(float(x),float(y));vec2 o=c+vec2(hash(c),hash(c+7.))-g;float d=dot(o,o);if(d<m){m=d;k=c;}}vec2 s=vec2(hash(k+3.),hash(k+5.))-.5;return src(p+s*amt*.16*(.35+.65*(1.-beat)));"),
    ("Neón", "Bordes brillantes sobre negro", "vec2 e=1.5/res;vec3 a=abs(src(p+vec2(e.x,0.))-src(p-vec2(e.x,0.)))+abs(src(p+vec2(0.,e.y))-src(p-vec2(0.,e.y)));float g=a.r+a.g+a.b;vec3 n=.5+.5*cos(time*.8+p.x*5.+vec3(0.,2.1,4.2));return mix(src(p),n*g*1.6*(.7+.5*(1.-beat)),amt);"),
    ("Cinta de vídeo", "Rayas y color corrido de una cinta vieja", "float l=floor(p.y*res.y*.5);float j=(hash(vec2(l,floor(time*24.)))-.5)*.012*amt;float b=smoothstep(.06,0.,abs(fract(p.y+time*.13)-.5));vec2 q=p+vec2(j+b*.05*amt*sin(p.y*90.),0.);float d=.01*amt;vec3 c=vec3(src(q+vec2(d,0.)).r,src(q).g,src(q-vec2(d,0.)).b);return c+b*.18*amt*hash(vec2(l,time));"),
    ("Cuatro colores", "Cuatro copias teñidas, como un cartel pop", "vec2 g=p*2.,f=fract(g);float n=mod(floor(g.x)+floor(g.y)*2.,4.);float l=dot(src(f),vec3(.3,.59,.11));vec3 a=n<1.?vec3(1.,.35,.25):n<2.?vec3(.2,.75,1.):n<3.?vec3(1.,.8,.15):vec3(.45,1.,.5);return mix(src(p),mix(a*.15,a,smoothstep(.15,.8,l)),step(.02,amt));"),
    ("Latido", "La imagen se infla y brilla en cada golpe", "float k=pow(1.-beat,3.)*amt;vec2 c=p-.5;float z=1.-k*.25*(1.-dot(c,c)*2.);vec3 v=src(c*z+.5);return v*(1.+k*.6);"),
];
/// Todo lo que ya trae la app, por nombre.
pub fn effect(name: &str) -> Option<&'static str> { EFFECTS.iter().find(|e| e.0 == name).map(|e| e.1).or_else(|| MORE.iter().find(|e| e.0 == name).map(|e| e.2)) }
/// Los que no necesitan instalarse.
pub const BASE: usize = 12;
/// Un efecto listo para usar: uno o varios pasos, cada uno con su fuerza.
pub type Steps = Vec<(std::rc::Rc<str>, f32)>;
const COPY: &str = "return src(p);";
const FILM: &str = "vec2 q=vec2(p.x,1.-p.y);float y=(texture(tex,q).r-.0627)*1.164,u=texture(tex2,q).r-.5,v=texture(tex3,q).r-.5;return vec3(y+1.793*v,y-.213*u-.533*v,y+2.112*u);";
const HEAD: &str = "in vec2 uv;out vec4 color;uniform sampler2D tex,tex2,tex3;uniform float amt,time,beat,level,k;uniform vec2 res;uniform vec3 tint;
vec3 src(vec2 p){return texture(tex,clamp(p,0.,1.)).rgb;}vec3 old(vec2 p){return texture(tex2,clamp(p,0.,1.)).rgb;}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}\n";
#[derive(Clone, Copy, Default)]
pub struct Mood { pub time: f32, pub beat: f32, pub level: f32, pub tint: [f32; 3] }
/// Lo que muestra un plato: su vídeo o un visual, y el efecto que le toque.
pub struct Side { pub film: Option<Picture>, pub visual: usize, pub fx: Steps, pub mood: Mood }
#[derive(Clone, Copy)]
struct Target { t: glow::Texture, f: glow::Framebuffer }
type Uniforms = [Option<glow::UniformLocation>; 10];
const NAMES: [&str; 10] = ["tex", "tex2", "tex3", "amt", "time", "beat", "level", "k", "res", "tint"];
pub struct Gpu { gl: std::sync::Arc<glow::Context>, head: String, vao: glow::VertexArray, progs: HashMap<String, (glow::Program, Uniforms)>, film: [[glow::Texture; 3]; 2], seen: [Option<(i64, usize)>; 2], src: [Target; 2], ping: Target, pong: Target, prev: Target, screen: Target, /// Plato A, plato B y salida.
    pub ids: [egui::TextureId; 3], /// Programas que esta tarjeta no pudo preparar.
    pub bad: Vec<String>, warm: usize }
impl Gpu {
    pub fn new(frame: &mut eframe::Frame) -> Result<Self, String> {
        let gl = frame.gl().ok_or("este equipo no ofrece OpenGL")?.clone(); let v = gl.version().clone(); if v.major < 3 { return Err("hace falta OpenGL 3 o más nuevo".into()); }
        let head = if v.is_embedded { "#version 300 es\nprecision highp float;\n" } else if v.major > 3 || v.minor >= 2 { "#version 150\n" } else { "#version 140\n" }.to_string();
        // SAFETY: egui deja activo este mismo contexto mientras se dibuja la interfaz.
        unsafe {
            let vao = gl.create_vertex_array()?; let film = [[texture(&gl)?, texture(&gl)?, texture(&gl)?], [texture(&gl)?, texture(&gl)?, texture(&gl)?]];
            for t in &film { for (i, t) in t.iter().enumerate() { let (w, h) = plane(i); gl.bind_texture(glow::TEXTURE_2D, Some(*t)); gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, w, h, 0, glow::RED, glow::UNSIGNED_BYTE, PixelUnpackData::Slice(None)); } }
            let (src, ping, pong, prev, screen) = ([target(&gl)?, target(&gl)?], target(&gl)?, target(&gl)?, target(&gl)?, target(&gl)?); gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let ids = [src[0].t, src[1].t, screen.t].map(|t| frame.register_native_glow_texture(t)); let mut g = Self { gl, head, vao, progs: HashMap::new(), film, seen: [None; 2], src, ping, pong, prev, screen, ids, bad: vec![], warm: 0 }; g.program(COPY)?; Ok(g)
        }
    }
    unsafe fn program(&mut self, body: &str) -> Result<(glow::Program, Uniforms), String> {
        if let Some(p) = self.progs.get(body) { return Ok(p.clone()); } let gl = &self.gl;
        unsafe {
            let sh = |kind, code: String| { let s = gl.create_shader(kind)?; gl.shader_source(s, &code); gl.compile_shader(s); if gl.get_shader_compile_status(s) { Ok(s) } else { Err(gl.get_shader_info_log(s)) } };
            let v = sh(glow::VERTEX_SHADER, format!("{}out vec2 uv;void main(){{vec2 a=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);uv=a*.5+.5;gl_Position=vec4(a,0.,1.);}}", self.head))?; let f = sh(glow::FRAGMENT_SHADER, format!("{}{HEAD}vec3 fx(vec2 p){{{body}}}\nvoid main(){{color=vec4(clamp(fx(uv),0.,1.),1.);}}", self.head))?;
            let p = gl.create_program()?; gl.attach_shader(p, v); gl.attach_shader(p, f); gl.link_program(p); let ok = gl.get_program_link_status(p); gl.delete_shader(v); gl.delete_shader(f); if !ok { return Err(gl.get_program_info_log(p)); }
            let u = NAMES.map(|n| gl.get_uniform_location(p, n)); self.progs.insert(body.to_string(), (p, u.clone())); Ok((p, u))
        }
    }
    /// Prepara un programa por cuadro, para que ningún efecto dé un tirón la primera vez.
    unsafe fn prepare(&mut self) { let all = EFFECTS.iter().chain(&VISUALS).chain(&TRANSITIONS).copied().chain(MORE.iter().map(|m| (m.0, m.2))); if let Some((n, b)) = all.into_iter().nth(self.warm) { self.warm += 1; if let Err(e) = unsafe { self.program(b) } { eprintln!("vídeo: {n}: {e}"); self.bad.push(n.into()); } } }
    /// Comprueba un efecto que trae el usuario antes de aceptarlo.
    pub fn test(&mut self, body: &str) -> Result<(), String> { /* SAFETY: como en `render`. */ unsafe { self.program(body).map(|_| ()) } }
    pub fn warmed(&self) -> usize { self.warm }
    unsafe fn pass(&mut self, body: &str, out: Target, tex: [glow::Texture; 3], m: Mood, amt: f32, k: f32) -> Result<(), String> { unsafe {
        let (p, u) = self.program(body)?; let gl = &self.gl; gl.bind_framebuffer(glow::FRAMEBUFFER, Some(out.f)); gl.use_program(Some(p));
        for (i, t) in tex.iter().enumerate() { gl.active_texture(glow::TEXTURE0 + i as u32); gl.bind_texture(glow::TEXTURE_2D, Some(*t)); gl.uniform_1_i32(u[i].as_ref(), i as i32); }
        for (i, v) in [amt, m.time, m.beat, m.level, k].into_iter().enumerate() { gl.uniform_1_f32(u[3 + i].as_ref(), v); } gl.uniform_2_f32(u[8].as_ref(), W as f32, H as f32); gl.uniform_3_f32(u[9].as_ref(), m.tint[0], m.tint[1], m.tint[2]); gl.draw_arrays(glow::TRIANGLES, 0, 3); Ok(())
    } }
    pub fn render(&mut self, sides: [Side; 2], trans: usize, k: f32, fx: &Steps) -> Result<(), String> {
        // SAFETY: mismo contexto que en `new`; al acabar se deja como lo espera egui, que vuelve a fijar el resto de su estado.
        unsafe {
            let gl = self.gl.clone(); for c in [glow::BLEND, glow::SCISSOR_TEST, glow::DEPTH_TEST, glow::CULL_FACE] { gl.disable(c); } gl.color_mask(true, true, true, true); gl.bind_vertex_array(Some(self.vao)); gl.viewport(0, 0, W as i32, H as i32); self.prepare(); let r = self.paint(sides, trans, k, fx);
            gl.bind_vertex_array(None); gl.use_program(None); gl.bind_framebuffer(glow::FRAMEBUFFER, None); for i in (0..3).rev() { gl.active_texture(glow::TEXTURE0 + i); gl.bind_texture(glow::TEXTURE_2D, None); } r
        }
    }
    unsafe fn paint(&mut self, sides: [Side; 2], trans: usize, k: f32, fx: &Steps) -> Result<(), String> { unsafe {
        let lead = sides[(k > 0.5) as usize].mood;
        for (d, s) in sides.into_iter().enumerate() {
            let out = if s.fx.is_empty() { self.src[d] } else { self.ping }; let f = self.film[d];
            if let Some((i, b)) = &s.film {
                let key = (*i, b.as_ptr() as usize); if self.seen[d] != Some(key) { self.seen[d] = Some(key); let gl = &self.gl; gl.active_texture(glow::TEXTURE0); gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1); let mut at = 0; for (i, t) in f.iter().enumerate() { let (w, h) = plane(i); let n = (w * h) as usize; gl.bind_texture(glow::TEXTURE_2D, Some(*t)); gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, glow::RED, glow::UNSIGNED_BYTE, PixelUnpackData::Slice(Some(&b[at..at + n]))); at += n; } }
                self.pass(FILM, out, f, s.mood, 0.0, 0.0)?;
            } else { self.pass(VISUALS[s.visual % VISUALS.len()].1, out, f, s.mood, 0.0, 0.0)?; }
            // El cuadro anterior del plato es el que se está viendo: se copia al final, para no leer y escribir la misma textura.
            for (b, amt) in &s.fx { self.pass(b, self.pong, [self.ping.t, self.src[d].t, f[0]], s.mood, *amt, 0.0)?; std::mem::swap(&mut self.ping, &mut self.pong); }
            if !s.fx.is_empty() { self.pass(COPY, self.src[d], [self.ping.t; 3], s.mood, 0.0, 0.0)?; }
        }
        self.pass(TRANSITIONS[trans % TRANSITIONS.len()].1, self.ping, [self.src[0].t, self.src[1].t, self.film[0][0]], lead, 0.0, k)?;
        for (b, amt) in fx { self.pass(b, self.pong, [self.ping.t, self.prev.t, self.film[0][0]], lead, *amt, 0.0)?; std::mem::swap(&mut self.ping, &mut self.pong); }
        self.pass(COPY, self.screen, [self.ping.t; 3], lead, 0.0, 0.0)?; std::mem::swap(&mut self.prev, &mut self.ping); Ok(())
    } }
}
fn plane(i: usize) -> (i32, i32) { if i == 0 { (W as i32, H as i32) } else { (W as i32 / 2, H as i32 / 2) } }
unsafe fn texture(gl: &glow::Context) -> Result<glow::Texture, String> { unsafe { let t = gl.create_texture()?; gl.bind_texture(glow::TEXTURE_2D, Some(t)); for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); } Ok(t) } }
unsafe fn target(gl: &glow::Context) -> Result<Target, String> { unsafe {
    let t = texture(gl)?; gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, W as i32, H as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, PixelUnpackData::Slice(None)); let f = gl.create_framebuffer()?; gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f)); gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
    if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE { return Err("la tarjeta gráfica no admite el vídeo".into()); } gl.clear_color(0.0, 0.0, 0.0, 1.0); gl.clear(glow::COLOR_BUFFER_BIT); Ok(Target { t, f })
} }
