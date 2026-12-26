// Catálogo de 404 Hz. Todo es contenido propio: efectos y visuales en GLSL, packs sintetizados y temas.
// Para publicar algo nuevo basta con añadir una entrada aquí. `base: true` viene ya instalado.
const Store = (() => {
  const TAU = 2 * Math.PI, rnd = () => Math.random() * 2 - 1, sin = (f, s) => Math.sin(TAU * f * s), sq = (f, s) => Math.sign(sin(f, s)) * 0.3;
  const drum = (f, drop, dec) => (s) => Math.sin(TAU * (f * s + drop * (1 - Math.exp(-s * 40)))) * Math.exp(-s * dec);
  // GLSL disponible: src(p) imagen, old(p) cuadro anterior, amt 0-1, time, beat (fase 0-1), level, hash(p)
  const vfx = (id, name, desc, glsl, base) => ({ id, kind: 'videofx', name, desc, glsl, base });
  const items = [
    vfx('pixel', 'Mosaico', 'Bloques grandes que late con el pulso', 'float n=mix(160.,14.,amt)*(1.-.3*(1.-beat));vec2 g=vec2(n,n*.5625);return src((floor(p*g)+.5)/g);', true),
    vfx('mirror', 'Espejo', 'Refleja la mitad izquierda', 'vec2 q=vec2(p.x>.5?1.-p.x:p.x,p.y);return mix(src(p),src(q),step(.01,amt)*min(1.,amt*2.));', true),
    vfx('kaleido', 'Caleidoscopio', 'Gajos simétricos que giran despacio', 'vec2 c=(p-.5)*vec2(1.777,1.);float n=3.+floor(amt*7.),s=6.28318/n,a=atan(c.y,c.x)+time*.15;a=abs(mod(a,s)-s*.5);return src(fract(vec2(cos(a),sin(a))*length(c)*vec2(.5625,1.)+.5));', true),
    vfx('split', 'Color partido', 'Separa los canales con cada golpe', 'float d=amt*.05*(.3+(1.-beat));return vec3(src(p+vec2(d,0)).r,src(p).g,src(p-vec2(d,0)).b);', true),
    vfx('wave', 'Oleaje', 'Ondula la imagen', 'return src(p+amt*.05*vec2(sin(p.y*18.+time*2.),cos(p.x*14.+time*1.6)));', true),
    vfx('zoom', 'Zoom al pulso', 'Se acerca en cada golpe', 'float z=1.-amt*.35*pow(1.-beat,2.);return src((p-.5)*z+.5);', true),
    vfx('flash', 'Destello', 'Un destello suave por pulso', 'return src(p)+vec3(amt*.7*pow(1.-beat,4.));', true),
    vfx('trail', 'Estela', 'Los cuadros anteriores se quedan flotando', 'return max(src(p),old((p-.5)*.985+.5)*(.55+.42*amt));', true),
    vfx('invert', 'Negativo', 'Invierte la luz', 'vec3 c=src(p);return mix(c,1.-c,amt);', true),
    vfx('hue', 'Giro de color', 'Recorre todos los tonos', 'vec3 c=src(p),k=vec3(.57735);float a=time*.6+amt*6.283;return c*cos(a)+cross(k,c)*sin(a)+k*dot(k,c)*(1.-cos(a));', true),
    vfx('mono', 'Blanco y negro', 'Quita el color y sube el contraste', 'vec3 c=src(p);float g=dot(c,vec3(.3,.59,.11));return mix(c,vec3(smoothstep(.08,.85,g)),amt);', true),
    vfx('edges', 'Contornos', 'Solo quedan las líneas', 'vec2 e=1./res;vec3 a=abs(src(p+vec2(e.x,0))-src(p-vec2(e.x,0)))+abs(src(p+vec2(0,e.y))-src(p-vec2(0,e.y)));return mix(src(p),a*3.,amt);', true),
    vfx('tube', 'Televisor viejo', 'Curva, líneas y bordes oscuros', 'vec2 c=p-.5;c*=1.+amt*.45*dot(c,c);vec2 q=c+.5;vec3 k=src(q)*(1.-.45*amt*step(.5,fract(q.y*res.y/4.)));k*=1.-1.6*amt*dot(c,c);return k*step(0.,q.x)*step(q.x,1.)*step(0.,q.y)*step(q.y,1.);'),
    vfx('tear', 'Señal rota', 'Franjas que saltan con el bombo', 'float r=floor(p.y*24.),h=hash(vec2(r,floor(time*7.)));float d=step(1.-amt*.6,h)*(h-.5)*.35*(1.-beat);return vec3(src(p+vec2(d,0)).r,src(p+vec2(d*.6,0)).g,src(p-vec2(d,0)).b);'),
    vfx('tunnel', 'Túnel', 'Convierte la imagen en un pasillo sin fin', 'vec2 c=(p-.5)*vec2(1.777,1.);float r=length(c);vec2 q=vec2(atan(c.y,c.x)/6.28318+.5,.12/max(r,.02)+time*.25);return mix(src(p),src(abs(fract(q)*2.-1.))*smoothstep(0.,.25,r),amt);'),
    vfx('poster', 'Serigrafía', 'Pocas tintas planas', 'vec3 c=src(p);float n=mix(16.,3.,amt);return floor(c*n+.5)/n;'),
    vfx('dots', 'Trama', 'Puntos de imprenta', 'float n=mix(150.,45.,amt);vec2 g=p*vec2(n,n*.5625),q=(floor(g)+.5)/vec2(n,n*.5625);vec3 c=src(q);float l=dot(c,vec3(.333));return c*1.5*smoothstep(.08,-.08,length(fract(g)-.5)-sqrt(l)*.68);'),
    vfx('grid', 'Muro de pantallas', 'Repite la imagen en una cuadrícula', 'float n=1.+floor(amt*4.);vec2 g=p*n,f=fract(g);float b=mod(floor(g.x)+floor(g.y),2.);vec3 c=src(f);return n>1.?mix(c,c.gbr,b*.6):c;'),
    // Visuales: col(k) da el color del plato; bandas low, level
    { id: 'v.swell', kind: 'visual', base: true, name: 'Marea', desc: 'Capas de olas que suben con los graves', glsl: 'vec3 c=tint*.10;for(int i=0;i<7;i++){float f=float(i);float y=.12+f*.11+.05*sin(p.x*(4.+f)+time*(.5+f*.12)+f*2.)*(1.+level*2.);c=mix(tint*(.22+f*.13),c,smoothstep(y-.004,y+.004,p.y)*1.);if(p.y<y)break;}return c;' },
    { id: 'v.orbit', kind: 'visual', base: true, name: 'Órbitas', desc: 'Puntos que giran alrededor del pulso', glsl: 'vec2 q=(p-.5)*vec2(1.777,1.);vec3 c=tint*.08;for(int i=0;i<18;i++){float f=float(i);float r=.08+f*.024+.05*level;float a=time*(1.3-f*.05)+f*2.4;float d=length(q-r*vec2(cos(a),sin(a)));c+=mix(tint,vec3(1),f/30.)*.0035/(d*d*9.+.004)*(.4+.6*(1.-beat))*.25;}return c;' },
    { id: 'v.tiles', kind: 'visual', name: 'Azulejos', desc: 'Una pared que se enciende por casillas', glsl: 'vec2 g=p*vec2(16.,9.),i=floor(g),f=abs(fract(g)-.5);float h=hash(i+floor(time*2.)),o=step(.62-.4*level,h);float m=smoothstep(.46,.42,max(f.x,f.y));return tint*(.12+o*(.4+.6*(1.-beat)))*m*(.6+.5*h);' },
    { id: 'v.rays', kind: 'visual', name: 'Amanecer', desc: 'Rayos anchos desde el horizonte', glsl: 'vec2 q=(p-vec2(.5,.18))*vec2(1.777,1.);float a=atan(q.y,q.x),r=length(q),s=smoothstep(-.1,.1,sin(a*18.+time*.7));vec3 c=mix(tint*.18,tint*.6,s)*(1.-r*.55);float R=.2+.05*level;return p.y<.18?tint*.07:mix(vec3(1.,.93,.82),c,smoothstep(R-.004,R+.004,r));' },
    { id: 's.base', kind: 'samples', base: true, name: 'Cabina', desc: 'Golpes y efectos para cualquier sesión', pads: Engine.PADS },
    { id: 's.barrio', kind: 'samples', name: 'Barrio', desc: 'Percusión latina: congas, cencerro, güiro y clave', pads: [
      ['Conga', 0.4, (s) => 0.8 * drum(190, 0.6, 11)(s)], ['Tumba', 0.5, (s) => 0.9 * drum(125, 0.7, 9)(s)], ['Slap', 0.2, (s) => (0.5 * rnd() + 0.6 * sin(310, s)) * Math.exp(-s * 32)],
      ['Timbal', 0.45, (s) => (0.12 * rnd() + 0.6 * sin(265, s) + 0.3 * sin(431, s)) * Math.exp(-s * 12)], ['Cencerro', 0.4, (s) => (sq(562, s) + sq(845, s)) * 0.9 * Math.exp(-s * 13)],
      ['Clave', 0.14, (s) => 0.8 * sin(2480, s) * Math.exp(-s * 38)], ['Güiro', 0.42, (s) => 0.5 * rnd() * ((s * 62) % 1 < 0.35 ? 1 : 0.05) * Math.min(1, s * 12) * Math.min(1, (0.42 - s) * 12)], ['Maraca', 0.12, (s) => 0.45 * rnd() * Math.exp(-(((s - 0.03) * 45) ** 2))]] },
    { id: 's.arcade', kind: 'samples', name: 'Recreativa', desc: 'Pitidos cuadrados de ocho bits', pads: [
      ['Moneda', 0.45, (s) => sq(s < 0.08 ? 880 : 1318, s) * Math.exp(-s * 5)], ['Salto', 0.25, (s) => sq(260 + 1100 * s, s) * (1 - s * 4)], ['Golpe', 0.3, (s) => 0.6 * Math.sign(rnd()) * Math.exp(-s * 14)], ['Explosión', 1, (s) => 0.6 * rnd() * Math.exp(-s * 4)],
      ['Arpegio', 0.7, (s) => sq([392, 494, 587, 784][Math.floor(s * 16) % 4], s) * (1 - s / 0.7)], ['Alarma', 0.9, (s) => sq((s * 6) % 1 < 0.5 ? 620 : 830, s)], ['Caída', 0.9, (s) => sq(900 - 420 * s, s) * (1 - s / 0.9)], ['Energía', 1.2, (s) => sq(150 + 380 * s, s) * Math.min(1, s * 3)]] },
    { id: 't.base', kind: 'theme', base: true, name: 'Grafito', desc: 'Grafito con acentos coral y menta', css: { bg: '#171619', panel: '#222125', well: '#111013' }, a: '#ff9577', b: '#8bd8bd' },
    { id: 't.harbor', kind: 'theme', name: 'Puerto', desc: 'Azul marino, boya amarilla y rojo casco', css: { bg: '#16232f', panel: '#20313f', well: '#0e1822' }, a: '#f2c14e', b: '#f0716b' },
    { id: 't.forest', kind: 'theme', name: 'Monte', desc: 'Verde hondo con lila y musgo', css: { bg: '#1c2621', panel: '#28352e', well: '#121a16' }, a: '#c5a3f2', b: '#b5d66b' },
    { id: 't.clay', kind: 'theme', name: 'Barro', desc: 'Tierra cocida, cielo y arena', css: { bg: '#2c201c', panel: '#3a2c26', well: '#1d1411' }, a: '#8cc6ee', b: '#f0b37a' },
  ];
  const KEY = 'hz404.store', got = new Set(JSON.parse(localStorage.getItem(KEY) || '[]'));
  const listeners = [], has = (i) => i.base || got.has(i.id);
  return {
    items, has, get: (id) => items.find((i) => i.id === id), installed: (kind) => items.filter((i) => i.kind === kind && has(i)),
    toggle(i) { got.has(i.id) ? got.delete(i.id) : got.add(i.id); localStorage.setItem(KEY, JSON.stringify([...got])); listeners.forEach((f) => f(i)); }, onchange: (f) => listeners.push(f),
  };
})();
