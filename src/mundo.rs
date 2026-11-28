//! Simulación: dos bases destructibles (rejilla de celdas), misiles balísticos que cruzan
//! las pantallas, interceptores con un 70 % de acierto, explosiones, fuego y escombros.
//! Todo va en coordenadas lógicas globales (las de Hyprland), así que un misil que sale
//! de la pantalla de la izquierda aparece en la del centro y cae en la de la derecha.

pub const C: f64 = 2.0; // lado de una celda, en píxeles lógicos
pub const U: f64 = 5.0; // unidad de diseño de las estructuras
pub const FILAS: usize = 260;
pub const ACIERTO: f64 = 0.85;
const ACIERTO_SIN_RADAR: f64 = 0.55;

pub struct Rng(u64);
impl Rng {
    pub fn new(s: u64) -> Self {
        Rng(s | 1)
    }
    pub fn f(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn r(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
    pub fn i(&mut self, n: usize) -> usize {
        ((self.f() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Silo,
    Bateria,
    Radar,
    Mando,
    Deposito,
}

pub struct Estructura {
    pub tipo: Tipo,
    pub total: u32,
    pub vivas: u32,
    pub boca: (f64, f64),
    pub centro: (f64, f64),
    pub ancho: f64,
    pub caida: bool,
}
impl Estructura {
    pub fn viva(&self) -> bool {
        self.vivas as f64 > self.total as f64 * 0.45
    }
}

pub struct Base {
    pub nombre: &'static str,
    pub color: (f64, f64, f64),
    pub dir: f64,
    pub x0: f64,
    pub y0: f64,
    pub cols: usize,
    pub mat: Vec<u8>,
    pub est: Vec<u8>,
    pub tono: Vec<u8>,
    pub quem: Vec<u8>,
    pub luz: Vec<u8>,
    pub estructuras: Vec<Estructura>,
    pub sucio: bool,
    pub version: u64,
    pub proximo: f64,
    pub mon: usize,
}

impl Base {
    fn idx(&self, c: i64, f: i64) -> Option<usize> {
        (c >= 0 && f >= 0 && (c as usize) < self.cols && (f as usize) < FILAS).then(|| f as usize * self.cols + c as usize)
    }
    fn poner(&mut self, c: i64, f: i64, m: u8, e: u8) {
        if let Some(i) = self.idx(c, f) {
            self.mat[i] = m;
            self.est[i] = e;
        }
    }
    pub fn solida(&self, x: f64, y: f64) -> bool {
        let c = ((x - self.x0) / C).floor() as i64;
        let f = ((y - self.y0) / C).floor() as i64;
        self.idx(c, f).is_some_and(|i| self.mat[i] != 0)
    }
    /// Altura (y mundial) de la superficie en una x
    pub fn superficie(&self, x: f64) -> f64 {
        let c = ((x - self.x0) / C).floor() as i64;
        for f in 0..FILAS as i64 {
            if let Some(i) = self.idx(c, f) {
                if self.mat[i] != 0 {
                    return self.y0 + f as f64 * C;
                }
            }
        }
        self.y0 + FILAS as f64 * C
    }
    pub fn integridad(&self) -> f64 {
        let (t, v) = self.estructuras.iter().fold((0, 0), |(t, v), e| (t + e.total, v + e.vivas));
        if t == 0 { 0.0 } else { v as f64 / t as f64 }
    }
    pub fn silos_vivos(&self) -> usize {
        self.estructuras.iter().filter(|e| e.tipo == Tipo::Silo && e.viva()).count()
    }

    pub fn nueva(nombre: &'static str, color: (f64, f64, f64), dir: f64, x0: f64, ancho: f64, y_fondo: f64, mon: usize, rng: &mut Rng) -> Base {
        let cols = (ancho / C) as usize;
        let n = cols * FILAS;
        let mut b = Base {
            nombre,
            color,
            dir,
            x0,
            y0: y_fondo - FILAS as f64 * C,
            cols,
            mat: vec![0; n],
            est: vec![255; n],
            tono: (0..n).map(|_| (rng.f() * 255.0) as u8).collect(),
            quem: vec![0; n],
            luz: vec![160; n],
            estructuras: vec![],
            sucio: true,
            version: 0,
            proximo: rng.r(1.5, 4.0),
            mon,
        };
        // Terreno con colinas suaves (alturas en celdas)
        let ph = rng.r(0.0, 6.28);
        let alto: Vec<i64> = (0..cols)
            .map(|c| {
                let u = c as f64 * C / U;
                ((17.0 + 4.0 * (u * 0.035 + ph).sin() + 2.0 * (u * 0.11 + ph * 2.0).sin() + 0.8 * (u * 0.31).sin() + 0.25 * (u * 1.7).sin()) * U / C) as i64
            })
            .collect();
        for c in 0..cols {
            for f in FILAS as i64 - alto[c]..FILAS as i64 {
                b.poner(c as i64, f, 1, 255);
            }
        }
        let plano = [
            (Tipo::Mando, 0.10),
            (Tipo::Bateria, 0.22),
            (Tipo::Silo, 0.33),
            (Tipo::Deposito, 0.45),
            (Tipo::Silo, 0.56),
            (Tipo::Radar, 0.67),
            (Tipo::Bateria, 0.78),
            (Tipo::Silo, 0.89),
        ];
        let semilla = rng.f();
        for (tipo, frac) in plano {
            let frac = if dir > 0.0 { frac } else { 1.0 - frac };
            let id = b.estructuras.len() as u8;
            b.construir(tipo, frac, id, &alto, semilla);
        }
        for (i, e) in b.estructuras.iter_mut().enumerate() {
            e.total = b.est.iter().filter(|&&x| x as usize == i).count() as u32;
            e.vivas = e.total;
        }
        b.iluminar();
        b
    }

    /// Material de una estructura en el punto (x, y) en unidades de diseño (y hacia arriba).
    fn forma(tipo: Tipo, x: f64, y: f64, w: f64, d: f64, semilla: f64) -> u8 {
        let dentro = |a: f64, v: f64, b: f64| v >= a && v < b;
        match tipo {
            Tipo::Silo => {
                if y < 9.0 && x >= y / 2.0 && x < w - y / 2.0 {
                    return if dentro(2.0, y, 6.0) && dentro(3.0, x, 6.0) { 5 } else { 2 };
                }
                if dentro(9.0, y, 27.0) && dentro(7.0, x, 13.0) {
                    return if dentro(19.0, y, 20.6) { 9 } else if x < 7.5 || x > 12.5 { 5 } else { 3 };
                }
                if dentro(27.0, y, 31.0) {
                    let t = (y - 27.0) / 4.0;
                    if (x - 10.0).abs() < 2.6 * (1.0 - t * t).max(0.0).sqrt() {
                        return 8;
                    }
                }
                0
            }
            Tipo::Bateria => {
                if y < 4.0 {
                    return 2;
                }
                if dentro(4.0, y, 7.0) && dentro(6.0, x, 12.0) {
                    return 5;
                }
                let a = 50f64.to_radians();
                let (ux, uy) = (d * a.cos(), a.sin());
                let (px, py) = (x - 9.0, y - 6.5);
                let s = px * ux + py * uy;
                let q = px * uy - py * ux;
                if dentro(0.0, s, 14.0) && q.abs() < 2.2 {
                    return if dentro(10.5, s, 11.8) { 9 } else if q.abs() > 1.7 { 5 } else { 3 };
                }
                0
            }
            Tipo::Radar => {
                if y < 3.0 && dentro(4.0, x, 14.0) {
                    return 2;
                }
                if dentro(3.0, y, 14.0) && dentro(8.0, x, 10.0) {
                    return 3;
                }
                let r = ((x - 9.0).powi(2) + (y - 19.0).powi(2)).sqrt();
                if r < 6.0 {
                    return 7;
                }
                if r < 7.0 {
                    return 3;
                }
                if dentro(8.5, x, 9.5) && dentro(26.0, y, 27.2) {
                    return 6;
                }
                0
            }
            Tipo::Mando => {
                if y < 21.0 {
                    if dentro(15.0, y, 16.0) {
                        return 9;
                    }
                    let ventana = dentro(1.0, x % 4.0, 3.0) && dentro(2.0, y % 5.0, 4.0) && y < 19.0 && x > 1.0 && x < w - 1.0;
                    if ventana {
                        let h = (((x / 4.0).floor() * 12.9898 + (y / 5.0).floor() * 78.233 + semilla * 100.0).sin() * 43758.5453).fract().abs();
                        return if h < 0.72 { 4 } else { 5 };
                    }
                    return 2;
                }
                if dentro(21.0, y, 23.0) && dentro(1.5, x, w - 1.5) {
                    return 5;
                }
                let ax = if d > 0.0 { 26.0 } else { 7.0 };
                if dentro(ax, x, ax + 0.8) && dentro(23.0, y, 30.0) {
                    return 3;
                }
                if dentro(ax - 0.2, x, ax + 1.0) && dentro(30.0, y, 31.0) {
                    return 6;
                }
                0
            }
            Tipo::Deposito => {
                if y < 1.0 {
                    return 2;
                }
                for (cx, rx) in [(6.0, 6.0), (17.5, 5.5)] {
                    let (dx, dy) = ((x - cx) / rx, (y - 7.0) / 6.5);
                    if dx * dx + dy * dy < 1.0 {
                        return if dentro(7.0, y, 8.0) { 9 } else { 8 };
                    }
                }
                0
            }
        }
    }

    fn construir(&mut self, tipo: Tipo, frac: f64, id: u8, alto: &[i64], semilla: f64) {
        let (w, h): (f64, f64) = match tipo {
            Tipo::Silo => (20.0, 31.0),
            Tipo::Bateria => (18.0, 18.0),
            Tipo::Radar => (18.0, 28.0),
            Tipo::Mando => (34.0, 31.0),
            Tipo::Deposito => (24.0, 14.0),
        };
        let k = U / C; // celdas por unidad
        let (wc, hc) = ((w * k).ceil() as i64, (h * k).ceil() as i64);
        let c0 = ((frac * self.cols as f64) as i64 - wc / 2).clamp(0, self.cols as i64 - wc - 1);
        let centro = ((c0 + wc / 2) as usize).min(alto.len() - 1);
        let suelo = FILAS as i64 - alto[centro];
        // Allanar el terreno bajo la estructura
        let m = (2.0 * k) as i64;
        for c in c0 - m..c0 + wc + m {
            for f in 0..FILAS as i64 {
                if f < suelo {
                    self.poner(c, f, 0, 255);
                } else if let Some(i) = self.idx(c, f) {
                    if self.mat[i] == 0 {
                        self.mat[i] = 1;
                    }
                }
            }
        }
        let fb = suelo - 1;
        for f in fb - hc..=fb {
            for c in c0..c0 + wc {
                let x = (c - c0) as f64 / k + 0.5 / k;
                let y = (fb - f) as f64 / k + 0.5 / k;
                let mat = Self::forma(tipo, x, y, w, self.dir, semilla);
                if mat != 0 {
                    self.poner(c, f, mat, id);
                }
            }
        }
        let mundo = |x: f64, y: f64| (self.x0 + c0 as f64 * C + x * U, self.y0 + (fb + 1) as f64 * C - y * U);
        let boca = match tipo {
            Tipo::Silo => mundo(10.0, 31.0),
            Tipo::Bateria => {
                let a = 50f64.to_radians();
                mundo(9.0 + self.dir * a.cos() * 14.0, 6.5 + a.sin() * 14.0)
            }
            _ => mundo(w / 2.0, h),
        };
        self.estructuras.push(Estructura {
            tipo,
            total: 0,
            vivas: 0,
            boca,
            centro: mundo(w / 2.0, h / 2.0),
            ancho: w * U,
            caida: false,
        });
    }

    /// Sombreado: normal aproximada a partir de la ocupación suavizada, con la luz de la luna
    /// llegando desde el centro de la pantalla.
    pub fn iluminar(&mut self) {
        let (w, h) = (self.cols, FILAS);
        let occ: Vec<f32> = self.mat.iter().map(|&m| if m != 0 { 1.0 } else { 0.0 }).collect();
        let r = 3i64;
        let mut tmp = vec![0f32; w * h];
        for f in 0..h {
            let mut acc = 0f32;
            for c in -r..w as i64 + r {
                let add = if c + r < w as i64 && c + r >= 0 { occ[f * w + (c + r) as usize] } else { 0.0 };
                let sub = if c - r - 1 >= 0 && c - r - 1 < w as i64 { occ[f * w + (c - r - 1) as usize] } else { 0.0 };
                acc += add - sub;
                if c >= 0 && c < w as i64 {
                    tmp[f * w + c as usize] = acc;
                }
            }
        }
        let mut bl = vec![0f32; w * h];
        let n = ((2 * r + 1) * (2 * r + 1)) as f32;
        for c in 0..w {
            let mut acc = 0f32;
            for f in -r..h as i64 + r {
                // fuera por abajo cuenta como lleno (terreno)
                let get = |ff: i64| if ff >= h as i64 { 1.0 } else if ff < 0 { 0.0 } else { tmp[ff as usize * w + c] / (2 * r + 1) as f32 };
                acc += get(f + r) - get(f - r - 1);
                if f >= 0 && f < h as i64 {
                    bl[f as usize * w + c] = acc / (2 * r + 1) as f32;
                }
            }
        }
        let _ = n;
        let (lx, ly) = (0.55 * self.dir as f32, -0.83f32);
        for f in 0..h {
            for c in 0..w {
                let i = f * w + c;
                if self.mat[i] == 0 {
                    continue;
                }
                let g = |cc: usize, ff: usize| bl[ff * w + cc];
                let gx = g((c + 1).min(w - 1), f) - g(c.saturating_sub(1), f);
                let gy = g(c, (f + 1).min(h - 1)) - g(c, f.saturating_sub(1));
                let (nx, ny) = (-gx, -gy);
                let len = (nx * nx + ny * ny).sqrt();
                let borde = (len * 2.5).min(1.0);
                let dif = if len > 1e-4 { ((nx * lx + ny * ly) / len).max(-1.0) } else { 0.0 };
                let ao = 1.0 - 0.18 * (bl[i] - 0.5).max(0.0) * 2.0;
                let s = (0.78 + borde * (dif * 0.55)) * ao;
                self.luz[i] = (s.clamp(0.25, 1.6) * 160.0) as u8;
            }
        }
    }

    /// Cráter de radio `r` (px) en (x, y). Devuelve celdas arrancadas como escombros (x, y, material).
    pub fn crater(&mut self, x: f64, y: f64, r: f64, rng: &mut Rng) -> Vec<(f64, f64, u8, u8)> {
        let mut trozos = vec![];
        let (cx, cy) = ((x - self.x0) / C, (y - self.y0) / C);
        let rc = r / C;
        let ext = (rc * 1.7).ceil() as i64;
        for f in cy as i64 - ext..=cy as i64 + ext {
            for c in cx as i64 - ext..=cx as i64 + ext {
                let Some(i) = self.idx(c, f) else { continue };
                if self.mat[i] == 0 {
                    continue;
                }
                let d = ((c as f64 + 0.5 - cx).powi(2) + (f as f64 + 0.5 - cy).powi(2)).sqrt();
                let borde = rc * (0.85 + 0.3 * rng.f());
                if d < borde {
                    if rng.f() < 0.035 {
                        trozos.push((self.x0 + c as f64 * C, self.y0 + f as f64 * C, self.mat[i], self.tono[i]));
                    }
                    let e = self.est[i];
                    if (e as usize) < self.estructuras.len() {
                        self.estructuras[e as usize].vivas -= 1;
                    }
                    self.mat[i] = 0;
                    self.est[i] = 255;
                    self.quem[i] = 0;
                } else if d < rc * 1.7 {
                    let q = (1.0 - (d - rc) / (rc * 0.7)).clamp(0.0, 1.0);
                    self.quem[i] = self.quem[i].saturating_add((q * 200.0) as u8);
                    if self.mat[i] == 4 && q > 0.3 {
                        self.mat[i] = 5; // ventanas apagadas
                    }
                }
            }
        }
        self.derrumbar(rng, &mut trozos);
        self.iluminar();
        self.sucio = true;
        self.version += 1;
        trozos
    }

    /// Las estructuras que caen por debajo del umbral se derrumban: sus celdas sueltas caen.
    fn derrumbar(&mut self, rng: &mut Rng, trozos: &mut Vec<(f64, f64, u8, u8)>) {
        for id in 0..self.estructuras.len() {
            if self.estructuras[id].caida || self.estructuras[id].viva() {
                continue;
            }
            self.estructuras[id].caida = true;
            for i in 0..self.mat.len() {
                if self.est[i] as usize == id && rng.f() < 0.55 {
                    let (c, f) = (i % self.cols, i / self.cols);
                    if rng.f() < 0.06 {
                        trozos.push((self.x0 + c as f64 * C, self.y0 + f as f64 * C, self.mat[i], self.tono[i]));
                    }
                    self.mat[i] = 0;
                    self.est[i] = 255;
                    self.estructuras[id].vivas = self.estructuras[id].vivas.saturating_sub(1);
                } else if self.est[i] as usize == id {
                    self.quem[i] = self.quem[i].saturating_add(150);
                    if self.mat[i] == 4 {
                        self.mat[i] = 5;
                    }
                }
            }
        }
    }

    /// Píxeles RGBA (una celda = un píxel)
    pub fn rgba(&self) -> Vec<u8> {
        let w = self.cols;
        let mut v = vec![0u8; w * FILAS * 4];
        let mut techo = vec![FILAS; w];
        for c in 0..w {
            for f in 0..FILAS {
                if self.mat[f * w + c] == 1 {
                    techo[c] = f;
                    break;
                }
            }
        }
        for i in 0..self.mat.len() {
            let m = self.mat[i];
            if m == 0 {
                continue;
            }
            let (c, f) = (i % w, i / w);
            let tono = self.tono[i] as f64 / 255.0;
            let (mut r, mut g, mut b) = if m == 1 {
                // Estratos: costra, tierra y roca, según la profundidad bajo la superficie
                let d = f.saturating_sub(techo[c]) as f64 * C;
                if d < 4.0 {
                    (92.0, 74.0, 108.0)
                } else if tono > 0.93 {
                    (30.0, 26.0, 40.0)
                } else {
                    let k = (d / 60.0).min(1.0);
                    (64.0 - 26.0 * k, 48.0 - 20.0 * k, 78.0 - 30.0 * k)
                }
            } else {
                color_material(m, self.color)
            };
            if m == 3 && f % 5 == 0 {
                (r, g, b) = (r * 0.8, g * 0.8, b * 0.8); // juntas de chapa
            }
            let var = 0.92 + tono * 0.16;
            let luz = self.luz[i] as f64 / 160.0;
            let sombra = match m {
                4 | 6 => 1.0,
                9 => 0.55 + 0.45 * luz,
                _ => luz,
            };
            let q = 1.0 - self.quem[i] as f64 / 255.0 * 0.8;
            let k = var * sombra * q;
            v[i * 4] = (r * k).min(255.0) as u8;
            v[i * 4 + 1] = (g * k).min(255.0) as u8;
            v[i * 4 + 2] = (b * k).min(255.0) as u8;
            v[i * 4 + 3] = 255;
        }
        v
    }
}

pub fn color_material(m: u8, acento: (f64, f64, f64)) -> (f64, f64, f64) {
    match m {
        1 => (40.0, 30.0, 52.0),
        10 => (74.0, 56.0, 92.0),
        2 => (92.0, 96.0, 118.0),
        3 => (66.0, 78.0, 104.0),
        4 => (255.0, 208.0, 125.0),
        5 => (30.0, 32.0, 48.0),
        6 => (255.0, 70.0, 95.0),
        7 => (90.0, 200.0, 228.0),
        8 => (176.0, 182.0, 200.0),
        9 => (acento.0 * 255.0, acento.1 * 255.0, acento.2 * 255.0),
        _ => (128.0, 128.0, 128.0),
    }
}

pub struct Misil {
    pub id: u64,
    pub de: usize,
    pub p0: (f64, f64),
    pub v0: (f64, f64),
    pub g: f64,
    pub t: f64,
    pub tf: f64,
    pub vivo: bool,
    pub defendido: bool,
    pub humo: f64,
}
impl Misil {
    pub fn pos(&self, t: f64) -> (f64, f64) {
        (self.p0.0 + self.v0.0 * t, self.p0.1 + self.v0.1 * t + 0.5 * self.g * t * t)
    }
    pub fn vel(&self, t: f64) -> (f64, f64) {
        (self.v0.0, self.v0.1 + self.g * t)
    }
}

pub struct Interceptor {
    pub de: usize,
    pub a: (f64, f64),
    pub ctrl: (f64, f64),
    pub b: (f64, f64),
    pub t: f64,
    pub ti: f64,
    pub acierta: bool,
    pub misil: u64,
    pub humo: f64,
}
impl Interceptor {
    pub fn u(&self, t: f64) -> f64 {
        let u = (t / self.ti).clamp(0.0, 1.0);
        u * u * (1.6 - 0.6 * u) // acelera al principio
    }
    pub fn pos(&self, t: f64) -> (f64, f64) {
        let u = self.u(t);
        let k = 1.0 - u;
        (
            k * k * self.a.0 + 2.0 * k * u * self.ctrl.0 + u * u * self.b.0,
            k * k * self.a.1 + 2.0 * k * u * self.ctrl.1 + u * u * self.b.1,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Clase {
    Humo,
    Fuego,
    Chispa,
    Trozo,
}

pub struct Particula {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub vida: f64,
    pub max: f64,
    pub t0: f64,
    pub t1: f64,
    pub col: (f64, f64, f64),
    pub a: f64,
    pub grav: f64,
    pub clase: Clase,
}

pub struct Explosion {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub dur: f64,
    pub r: f64,
    pub tinte: (f64, f64, f64),
}

pub struct Fuego {
    pub base: usize,
    pub x: f64,
    pub y: f64,
    pub resto: f64,
    pub acc: f64,
}

pub struct Texto {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub s: String,
    pub col: (f64, f64, f64),
}

pub struct Estrella {
    pub x: f64,
    pub y: f64,
    pub tam: f64,
    pub fase: f64,
}

pub struct Mundo {
    pub mons: Vec<(f64, f64, f64, f64)>,
    pub izq: (f64, f64),
    pub der: (f64, f64),
    pub techo: f64,
    pub bases: Vec<Base>,
    pub misiles: Vec<Misil>,
    pub inters: Vec<Interceptor>,
    pub parts: Vec<Particula>,
    pub expls: Vec<Explosion>,
    pub fuegos: Vec<Fuego>,
    pub textos: Vec<Texto>,
    pub estrellas: Vec<Estrella>,
    pub temblor: Vec<f64>,
    pub destello: Vec<f64>,
    pub marcador: [u32; 2],
    pub fin: Option<(f64, usize)>,
    pub reloj: f64,
    pub centro: usize,
    pub stats: [u32; 2], // interceptados, impactos
    rng: Rng,
    sig_id: u64,
}

impl Mundo {
    pub fn new(mut mons: Vec<(f64, f64, f64, f64)>, semilla: u64) -> Mundo {
        mons.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let izq = mons.iter().fold(f64::MAX, |a, m| a.min(m.0));
        let der = mons.iter().fold(f64::MIN, |a, m| a.max(m.0 + m.2));
        let techo = mons.iter().fold(f64::MAX, |a, m| a.min(m.1));
        let mut rng = Rng::new(semilla);
        let mut estrellas = vec![];
        for m in &mons {
            let n = (m.2 * m.3 / 2600.0) as usize;
            for _ in 0..n {
                estrellas.push(Estrella {
                    x: m.0 + rng.f() * m.2,
                    y: m.1 + (rng.f().powf(1.5)) * m.3 * 0.75,
                    tam: if rng.f() < 0.06 { rng.r(1.8, 2.6) } else { rng.r(0.7, 1.5) },
                    fase: rng.r(0.0, 6.28),
                });
            }
        }
        let cx = (izq + der) / 2.0;
        let centro = (0..mons.len())
            .min_by(|&a, &b| {
                let da = (mons[a].0 + mons[a].2 / 2.0 - cx).abs();
                let db = (mons[b].0 + mons[b].2 / 2.0 - cx).abs();
                da.partial_cmp(&db).unwrap()
            })
            .unwrap_or(0);
        let n = mons.len();
        let mut m = Mundo {
            mons,
            izq: (izq, 0.0),
            der: (der, 0.0),
            techo,
            bases: vec![],
            misiles: vec![],
            inters: vec![],
            parts: vec![],
            expls: vec![],
            fuegos: vec![],
            textos: vec![],
            estrellas,
            temblor: vec![0.0; n],
            destello: vec![0.0; n],
            marcador: [0, 0],
            fin: None,
            reloj: 0.0,
            centro,
            stats: [0, 0],
            rng,
            sig_id: 1,
        };
        m.construir_bases();
        m
    }

    fn construir_bases(&mut self) {
        let n = self.mons.len();
        let (a, b) = (self.mons[0], self.mons[n - 1]);
        let teal = (0.24, 0.90, 0.76);
        let coral = (1.0, 0.48, 0.38);
        self.bases = if n == 1 {
            vec![
                Base::nueva("ALFA", teal, 1.0, a.0, a.2 * 0.36, a.1 + a.3, 0, &mut self.rng),
                Base::nueva("OMEGA", coral, -1.0, a.0 + a.2 * 0.64, a.2 * 0.36, a.1 + a.3, 0, &mut self.rng),
            ]
        } else {
            vec![
                Base::nueva("ALFA", teal, 1.0, a.0, a.2, a.1 + a.3, 0, &mut self.rng),
                Base::nueva("OMEGA", coral, -1.0, b.0, b.2, b.1 + b.3, n - 1, &mut self.rng),
            ]
        };
    }

    pub fn mon_de(&self, x: f64, y: f64) -> Option<usize> {
        self.mons.iter().position(|m| x >= m.0 && x < m.0 + m.2 && y >= m.1 - 400.0 && y < m.1 + m.3)
    }

    fn lanzar(&mut self, de: usize) {
        let rng = &mut self.rng;
        let silos: Vec<usize> = self.bases[de].estructuras.iter().enumerate().filter(|(_, e)| e.tipo == Tipo::Silo && e.viva()).map(|(i, _)| i).collect();
        if silos.is_empty() {
            return;
        }
        let s = &self.bases[de].estructuras[silos[rng.i(silos.len())]];
        let p0 = s.boca;
        let en = 1 - de;
        let vivas: Vec<&Estructura> = self.bases[en].estructuras.iter().filter(|e| !e.caida).collect();
        let (tx, ty) = if !vivas.is_empty() && rng.f() < 0.85 {
            let e = vivas[rng.i(vivas.len())];
            let x = e.centro.0 + rng.r(-0.45, 0.45) * e.ancho;
            (x, self.bases[en].superficie(x))
        } else {
            let b = &self.bases[en];
            let x = b.x0 + rng.r(0.05, 0.95) * b.cols as f64 * C;
            (x, b.superficie(x))
        };
        let dist = (tx - p0.0).abs();
        let tf = (dist / rng.r(380.0, 480.0)).max(3.5);
        let apex = self.techo + rng.r(70.0, 220.0);
        let caida = p0.1.max(ty) - apex;
        let g = 8.0 * caida / (tf * tf);
        let v0 = ((tx - p0.0) / tf, (ty - p0.1 - 0.5 * g * tf * tf) / tf);
        let id = self.sig_id;
        self.sig_id += 1;
        self.misiles.push(Misil { id, de, p0, v0, g, t: 0.0, tf, vivo: true, defendido: false, humo: 0.0 });
        // Humo del lanzamiento
        for _ in 0..40 {
            let a = rng.r(0.0, std::f64::consts::TAU);
            let v = rng.r(20.0, 120.0);
            self.parts.push(Particula {
                x: p0.0,
                y: p0.1 + 10.0,
                vx: a.cos() * v,
                vy: a.sin() * v * 0.4 - 10.0,
                vida: 0.0,
                max: rng.r(1.2, 2.6),
                t0: 8.0,
                t1: rng.r(26.0, 44.0),
                col: (0.55, 0.52, 0.60),
                a: 0.35,
                grav: -6.0,
                clase: Clase::Humo,
            });
        }
        self.expls.push(Explosion { x: p0.0, y: p0.1, t: 0.0, dur: 0.35, r: 22.0, tinte: (1.0, 0.75, 0.4) });
    }

    fn defender(&mut self, mi: usize) {
        let m = &self.misiles[mi];
        let en = 1 - m.de;
        let base = &self.bases[en];
        let bats: Vec<(f64, f64)> = base.estructuras.iter().filter(|e| e.tipo == Tipo::Bateria && e.viva()).map(|e| e.boca).collect();
        if bats.is_empty() {
            return;
        }
        let radar = base.estructuras.iter().any(|e| e.tipo == Tipo::Radar && e.viva());
        let rng = &mut self.rng;
        let ti = rng.r(1.3, 1.7);
        let objetivo = m.pos(m.t + ti);
        let a = *bats.iter().min_by(|p, q| ((p.0 - objetivo.0).abs()).partial_cmp(&(q.0 - objetivo.0).abs()).unwrap()).unwrap();
        let acierta = rng.f() < if radar { ACIERTO } else { ACIERTO_SIN_RADAR };
        let b = if acierta { objetivo } else { (objetivo.0 + rng.r(-1.0, 1.0) * 60.0 + m.v0.0.signum() * -50.0, objetivo.1 + rng.r(40.0, 80.0)) };
        let ctrl = (a.0 + (b.0 - a.0) * 0.15, a.1.min(b.1) - rng.r(80.0, 200.0));
        self.inters.push(Interceptor { de: en, a, ctrl, b, t: 0.0, ti, acierta, misil: m.id, humo: 0.0 });
    }

    fn explotar(&mut self, x: f64, y: f64, r: f64, tinte: (f64, f64, f64), chispas: usize) {
        self.expls.push(Explosion { x, y, t: 0.0, dur: 0.9 + r / 80.0, r, tinte });
        let rng = &mut self.rng;
        for _ in 0..chispas {
            let a = rng.r(0.0, std::f64::consts::TAU);
            let v = rng.r(80.0, 420.0) * (r / 40.0).sqrt();
            self.parts.push(Particula {
                x,
                y,
                vx: a.cos() * v,
                vy: a.sin() * v,
                vida: 0.0,
                max: rng.r(0.4, 1.3),
                t0: rng.r(2.0, 4.0),
                t1: 1.0,
                col: (1.0, rng.r(0.55, 0.9), rng.r(0.2, 0.5)),
                a: 1.0,
                grav: 260.0,
                clase: Clase::Chispa,
            });
        }
        for _ in 0..chispas / 3 {
            self.parts.push(Particula {
                x: x + rng.r(-r, r) * 0.5,
                y: y + rng.r(-r, r) * 0.5,
                vx: rng.r(-40.0, 40.0),
                vy: rng.r(-60.0, -10.0),
                vida: 0.0,
                max: rng.r(1.5, 3.5),
                t0: r * 0.5,
                t1: r * rng.r(1.4, 2.2),
                col: (0.32, 0.28, 0.36),
                a: 0.45,
                grav: -8.0,
                clase: Clase::Humo,
            });
        }
        if let Some(mi) = self.mon_de(x, y) {
            self.destello[mi] = self.destello[mi].max((r / 160.0).min(0.35));
        }
    }

    fn impacto(&mut self, de: usize, x: f64, y: f64) {
        let en = 1 - de;
        let r = self.rng.r(30.0, 46.0);
        let trozos = self.bases[en].crater(x, y, r, &mut self.rng);
        self.explotar(x, y, r * 1.5, (1.0, 0.6, 0.3), 90);
        let col = self.bases[en].color;
        for (tx, ty, m, tono) in trozos {
            let (cr, cg, cb) = color_material(m, col);
            let k = (0.86 + tono as f64 / 255.0 * 0.26) / 255.0;
            let a = (ty - y).atan2(tx - x);
            let v = self.rng.r(120.0, 420.0);
            self.parts.push(Particula {
                x: tx,
                y: ty,
                vx: a.cos() * v,
                vy: a.sin() * v - self.rng.r(150.0, 350.0),
                vida: 0.0,
                max: self.rng.r(1.6, 3.2),
                t0: self.rng.r(2.0, 5.0),
                t1: 0.0,
                col: (cr * k, cg * k, cb * k),
                a: 1.0,
                grav: 520.0,
                clase: Clase::Trozo,
            });
        }
        self.fuegos.push(Fuego { base: en, x, y: y + 6.0, resto: self.rng.r(14.0, 30.0), acc: 0.0 });
        let mon = self.bases[en].mon;
        self.temblor[mon] = 16.0;
        self.destello[mon] = 0.45;
        self.stats[1] += 1;
        if self.fin.is_none() && self.bases[en].silos_vivos() == 0 {
            self.marcador[de] += 1;
            self.fin = Some((0.0, de));
        }
    }

    pub fn paso(&mut self, dt: f64) {
        self.reloj += dt;
        // Fin de ronda: tras unos segundos se reconstruye todo
        if let Some((t, g)) = self.fin {
            if t > 8.0 {
                self.fin = None;
                self.misiles.clear();
                self.inters.clear();
                self.fuegos.clear();
                self.construir_bases();
            } else {
                self.fin = Some((t + dt, g));
            }
        }
        // Lanzamientos
        if self.fin.is_none() {
            for b in 0..self.bases.len() {
                self.bases[b].proximo -= dt;
                if self.bases[b].proximo <= 0.0 {
                    self.bases[b].proximo = self.rng.r(2.2, 5.5);
                    self.lanzar(b);
                }
            }
        }
        // Misiles
        let mut impactos = vec![];
        let mut defender = vec![];
        for (i, m) in self.misiles.iter_mut().enumerate() {
            if !m.vivo {
                continue;
            }
            m.t += dt;
            let p = m.pos(m.t);
            m.humo += dt;
            while m.humo > 0.012 {
                m.humo -= 0.012;
                let q = m.pos(m.t - m.humo);
                self.parts.push(Particula {
                    x: q.0,
                    y: q.1,
                    vx: self.rng.r(-8.0, 8.0),
                    vy: self.rng.r(-8.0, 8.0),
                    vida: 0.0,
                    max: self.rng.r(1.4, 2.4),
                    t0: 4.0,
                    t1: self.rng.r(16.0, 26.0),
                    col: (0.62, 0.60, 0.70),
                    a: 0.22,
                    grav: -4.0,
                    clase: Clase::Humo,
                });
            }
            if !m.defendido && m.tf - m.t < 3.2 {
                m.defendido = true;
                defender.push(i);
            }
            let en = 1 - m.de;
            let bajando = m.vel(m.t).1 > 0.0;
            if m.t >= m.tf || (bajando && self.bases[en].solida(p.0, p.1)) {
                m.vivo = false;
                impactos.push((m.de, p.0, p.1));
            }
        }
        for i in defender {
            self.defender(i);
        }
        for (de, x, y) in impactos {
            self.impacto(de, x, y);
        }
        // Interceptores
        let mut fin_inter = vec![];
        for (i, it) in self.inters.iter_mut().enumerate() {
            it.t += dt;
            it.humo += dt;
            while it.humo > 0.01 {
                it.humo -= 0.01;
                let q = it.pos(it.t - it.humo);
                self.parts.push(Particula {
                    x: q.0,
                    y: q.1,
                    vx: 0.0,
                    vy: 0.0,
                    vida: 0.0,
                    max: self.rng.r(0.8, 1.5),
                    t0: 3.0,
                    t1: self.rng.r(9.0, 14.0),
                    col: (0.85, 0.88, 0.95),
                    a: 0.25,
                    grav: -3.0,
                    clase: Clase::Humo,
                });
            }
            if it.t >= it.ti {
                fin_inter.push(i);
            }
        }
        for &i in fin_inter.iter().rev() {
            let it = self.inters.swap_remove(i);
            if it.acierta {
                if let Some(m) = self.misiles.iter_mut().find(|m| m.id == it.misil && m.vivo) {
                    m.vivo = false;
                    let p = it.b;
                    let col = self.bases[it.de].color;
                    self.explotar(p.0, p.1, 46.0, (col.0 * 0.5 + 0.5, col.1 * 0.5 + 0.5, col.2 * 0.5 + 0.5), 70);
                    self.textos.push(Texto { x: p.0, y: p.1 - 30.0, t: 0.0, s: "INTERCEPTADO".into(), col });
                    self.stats[0] += 1;
                }
            } else {
                self.explotar(it.b.0, it.b.1, 18.0, (0.9, 0.9, 1.0), 20);
                self.textos.push(Texto { x: it.b.0, y: it.b.1 - 24.0, t: 0.0, s: "FALLO".into(), col: (1.0, 0.45, 0.5) });
            }
        }
        self.misiles.retain(|m| m.vivo);
        // Fuegos
        for f in self.fuegos.iter_mut() {
            f.resto -= dt;
            f.acc += dt;
            let k = (f.resto / 6.0).clamp(0.0, 1.0);
            while f.acc > 0.035 {
                f.acc -= 0.035;
                self.parts.push(Particula {
                    x: f.x + self.rng.r(-14.0, 14.0),
                    y: f.y + self.rng.r(-4.0, 4.0),
                    vx: self.rng.r(-10.0, 10.0),
                    vy: self.rng.r(-70.0, -30.0),
                    vida: 0.0,
                    max: self.rng.r(0.4, 0.9),
                    t0: self.rng.r(8.0, 14.0) * (0.4 + 0.6 * k),
                    t1: 2.0,
                    col: (1.0, self.rng.r(0.45, 0.75), 0.2),
                    a: 0.85,
                    grav: -40.0,
                    clase: Clase::Fuego,
                });
                if self.rng.f() < 0.35 {
                    self.parts.push(Particula {
                        x: f.x + self.rng.r(-10.0, 10.0),
                        y: f.y - 14.0,
                        vx: self.rng.r(4.0, 18.0),
                        vy: self.rng.r(-45.0, -25.0),
                        vida: 0.0,
                        max: self.rng.r(3.0, 5.0),
                        t0: 10.0,
                        t1: self.rng.r(40.0, 70.0),
                        col: (0.16, 0.14, 0.18),
                        a: 0.40 * k.max(0.3),
                        grav: -2.0,
                        clase: Clase::Humo,
                    });
                }
            }
        }
        self.fuegos.retain(|f| f.resto > 0.0);
        // Partículas
        for p in self.parts.iter_mut() {
            p.vida += dt;
            p.vy += p.grav * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            if p.clase == Clase::Humo {
                p.vx *= 1.0 - 0.8 * dt;
                p.vy *= 1.0 - 0.6 * dt;
            }
            if p.clase == Clase::Trozo {
                for b in &self.bases {
                    if p.vy > 0.0 && b.solida(p.x, p.y) {
                        p.vy *= -0.25;
                        p.vx *= 0.5;
                        p.y -= 2.0;
                    }
                }
            }
        }
        self.parts.retain(|p| p.vida < p.max);
        if self.parts.len() > 6000 {
            let sobra = self.parts.len() - 6000;
            self.parts.drain(0..sobra);
        }
        for e in self.expls.iter_mut() {
            e.t += dt;
        }
        self.expls.retain(|e| e.t < e.dur);
        for t in self.textos.iter_mut() {
            t.t += dt;
            t.y -= 18.0 * dt;
        }
        self.textos.retain(|t| t.t < 1.8);
        for v in self.temblor.iter_mut() {
            *v *= (-6.0 * dt).exp();
        }
        for v in self.destello.iter_mut() {
            *v *= (-5.0 * dt).exp();
        }
    }
}
