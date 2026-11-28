//! Simulación: dos bases destructibles (rejilla de celdas), misiles balísticos que cruzan
//! las pantallas, misiles nucleares de cabezas múltiples (uno de cada diez lanzamientos),
//! defensa en tres capas (largo alcance, corto alcance y láser), explosiones, fuego y escombros.
//! Todo va en coordenadas lógicas globales (las de Hyprland), así que un misil que sale
//! de la pantalla de la izquierda aparece en la del centro y cae en la de la derecha.

pub const C: f64 = 2.0; // lado de una celda, en píxeles lógicos
pub const U: f64 = 5.0; // unidad de diseño de las estructuras
pub const FILAS: usize = 260;
const LANZADOR_ANGULO: f64 = 72.0;
const LANZADOR_LARGO: f64 = 17.0;

// ── Misiles ──
/// De cada `NUCLEAR_CADA` lanzamientos de una base, exactamente uno (en una posición al azar
/// dentro de cada tanda) es un misil nuclear de cabezas múltiples.
pub const NUCLEAR_CADA: u32 = 10;
pub const CABEZAS_MIN: usize = 3;
pub const CABEZAS_MAX: usize = 5;
/// Duración mínima de un vuelo: con las bases muy juntas (una sola pantalla) los misiles van
/// más altos y lentos para que las tres capas de la defensa tengan tiempo de actuar.
const VUELO_MIN: f64 = 5.5;
/// Fracción del vuelo en la que el nuclear suelta sus cabezas (poco después del apogeo)
const SEPARACION: (f64, f64) = (0.62, 0.68);

// ── Defensa de largo alcance (lanzador): tramo medio, lo único que para un nuclear entero ──
pub const ACIERTO_LARGO: f64 = 0.55;
pub const ACIERTO_LARGO_SIN_RADAR: f64 = 0.30;
pub const RECARGA_LARGO: f64 = 5.0;
/// Solo dispara si el misil ya ha recorrido esta fracción de su vuelo…
pub const LARGO_FASE_MIN: f64 = 0.15;
/// …y puede alcanzarlo antes de esta otra (siempre antes de la separación de cabezas)
pub const LARGO_FASE_MAX: f64 = 0.60;
const VEL_LARGO: f64 = 1100.0;

// ── Defensa de corto alcance (baterías): fase terminal sobre la propia base ──
pub const ACIERTO_CORTO: f64 = 0.78;
pub const ACIERTO_CORTO_SIN_RADAR: f64 = 0.45;
pub const RECARGA_CORTO: f64 = 1.4;
/// Alcance cuando los misiles llegan a `VEL_REFERENCIA`; se escala con la velocidad típica de
/// llegada, que depende del tamaño y la disposición de las pantallas
pub const ALCANCE_CORTO: f64 = 1000.0;
/// Velocidad de llegada (px/s) que se toma como referencia
pub const VEL_REFERENCIA: f64 = 620.0;
/// Segundos antes del impacto entre los que una batería puede disparar
pub const CORTO_VENTANA: (f64, f64) = (1.3, 2.6);

// ── Láser: defensa puntual de último recurso ──
/// Alcance en píxeles, igual en todas las pantallas (cubre las estructuras vecinas)
pub const ALCANCE_LASER: f64 = 420.0;
/// Segundos de haz continuo hasta sobrecalentarse. Este tiempo, el de quemar y el de fijar se
/// miden al ritmo del láser de cada base (`Base::ritmo_laser`); el de enfriarse, en tiempo real
pub const LASER_CALENTAR: f64 = 0.7;
/// Segundos para enfriarse del todo
pub const LASER_ENFRIAR: f64 = 5.0;
/// Tras sobrecalentarse no vuelve a disparar hasta bajar de este calor
pub const LASER_REARME: f64 = 0.35;
/// Segundos de haz mantenido para quemar una amenaza
pub const LASER_QUEMAR: f64 = 0.30;
pub const LASER_QUEMAR_CABEZA: f64 = 0.22;
/// Tiempo de fijación del blanco antes de abrir fuego
const LASER_FIJAR: f64 = 0.12;
const LASER_FIJAR_SIN_RADAR: f64 = 0.40;

// ── Bases ──
/// Ancho máximo (en unidades de diseño; 1920 px) sobre el que se reparten las estructuras.
/// En una pantalla más ancha la base queda pegada a la retaguardia con la misma geometría,
/// para que los alcances de la defensa cubran lo mismo y ninguna base parta con ventaja.
const ANCHO_PLANO: f64 = 384.0;

// ── Daños ──
pub const CRATER: (f64, f64) = (30.0, 46.0);
pub const CRATER_NUCLEAR: (f64, f64) = (54.0, 66.0);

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
    Lanzador,
    Laser,
}
impl Tipo {
    /// Tamaño (ancho, alto) en unidades de diseño
    fn tam(self) -> (f64, f64) {
        match self {
            Tipo::Silo => (20.0, 31.0),
            Tipo::Bateria => (18.0, 18.0),
            Tipo::Radar => (18.0, 28.0),
            Tipo::Mando => (34.0, 31.0),
            Tipo::Deposito => (24.0, 14.0),
            Tipo::Lanzador => (18.0, 24.0),
            Tipo::Laser => (12.0, 17.0),
        }
    }
}

pub struct Estructura {
    pub tipo: Tipo,
    pub total: u32,
    pub vivas: u32,
    pub boca: (f64, f64),
    pub centro: (f64, f64),
    pub ancho: f64,
    pub caida: bool,
    /// Segundos que faltan para poder disparar otra vez (lanzador y baterías)
    pub recarga: f64,
    /// Calor del láser, de 0 (frío) a 1 (sobrecalentado)
    pub calor: f64,
    /// Láser sobrecalentado: no dispara hasta enfriarse
    pub bloqueado: bool,
    /// Misil al que apunta el láser (0 = ninguno) y tiempo que le queda para fijarlo
    pub objetivo: u64,
    pub fijando: f64,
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
    /// Lanzamientos hechos y posición del nuclear dentro de la tanda actual
    pub disparos: u32,
    pub nuclear_en: u32,
    pub forzar_nuclear: bool,
    /// Alcance de las baterías, ya escalado a la velocidad con la que llegan los misiles
    pub alcance_corto: f64,
    /// Ritmo al que el láser fija, quema y se calienta: sigue a esa misma velocidad, para que
    /// con su alcance fijo en píxeles le dé tiempo a lo mismo en cualquier disposición
    pub ritmo_laser: f64,
    /// Tramo (x mundial) en el que se levantan las estructuras
    pub zona: (f64, f64),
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
        self.vivas(Tipo::Silo)
    }
    pub fn vivas(&self, tipo: Tipo) -> usize {
        self.estructuras.iter().filter(|e| e.tipo == tipo && e.viva()).count()
    }
    pub fn radar(&self) -> bool {
        self.vivas(Tipo::Radar) > 0
    }
    /// Estado de una capa de la defensa: unidades en pie y disponibilidad media (0 a 1).
    /// En el láser la disponibilidad es lo frío que está; el tercer valor avisa del sobrecalentamiento.
    pub fn capa(&self, tipo: Tipo) -> (usize, f64, bool) {
        let (mut n, mut listo, mut bloqueado) = (0, 0.0, false);
        for e in self.estructuras.iter().filter(|e| e.tipo == tipo && e.viva()) {
            n += 1;
            listo += match tipo {
                Tipo::Lanzador => 1.0 - (e.recarga / RECARGA_LARGO).clamp(0.0, 1.0),
                Tipo::Bateria => 1.0 - (e.recarga / RECARGA_CORTO).clamp(0.0, 1.0),
                _ => 1.0 - e.calor,
            };
            bloqueado |= e.bloqueado;
        }
        (n, if n > 0 { listo / n as f64 } else { 0.0 }, bloqueado)
    }

    /// `escala` es la velocidad relativa con la que llegan los misiles (ver `Mundo::ritmo_de_llegada`)
    pub fn nueva(nombre: &'static str, color: (f64, f64, f64), dir: f64, x0: f64, ancho: f64, y_fondo: f64, escala: f64, mon: usize, rng: &mut Rng) -> Base {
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
            disparos: 0,
            nuclear_en: 0,
            forzar_nuclear: false,
            alcance_corto: ALCANCE_CORTO * escala,
            ritmo_laser: escala,
            zona: (x0, x0 + ancho),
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
        // Plano de la base, de la retaguardia al frente. Si la base es estrecha (una sola
        // pantalla compartida) se prescinde de lo accesorio, pero nunca de las tres capas.
        let ancho_u = cols as f64 * C / U;
        let plano: &[Tipo] = if ancho_u >= 215.0 {
            &[Tipo::Mando, Tipo::Bateria, Tipo::Silo, Tipo::Deposito, Tipo::Silo, Tipo::Laser, Tipo::Radar, Tipo::Bateria, Tipo::Lanzador, Tipo::Silo]
        } else if ancho_u >= 130.0 {
            &[Tipo::Silo, Tipo::Bateria, Tipo::Silo, Tipo::Laser, Tipo::Radar, Tipo::Lanzador, Tipo::Silo]
        } else {
            &[Tipo::Silo, Tipo::Bateria, Tipo::Laser, Tipo::Radar, Tipo::Lanzador, Tipo::Silo]
        };
        let suma: f64 = plano.iter().map(|t| t.tam().0).sum();
        let hueco = ((ancho_u.min(ANCHO_PLANO) - suma) / (plano.len() + 1) as f64).max(0.0);
        let fondo = (ancho_u.min(ANCHO_PLANO) * U).min(ancho);
        b.zona = if dir > 0.0 { (x0, x0 + fondo) } else { (x0 + ancho - fondo, x0 + ancho) };
        let aprieta = (ancho_u / suma).min(1.0);
        let semilla = rng.f();
        let mut x = hueco;
        for &tipo in plano {
            let w = tipo.tam().0;
            let frac = (x + w / 2.0) * aprieta / ancho_u;
            x += w + hueco;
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
            Tipo::Lanzador => {
                // Contenedor doble casi vertical sobre una plataforma
                if y < 4.0 {
                    return 2;
                }
                if dentro(4.0, y, 7.0) && dentro(4.0, x, 14.0) {
                    return 5;
                }
                let a = LANZADOR_ANGULO.to_radians();
                let (ux, uy) = (d * a.cos(), a.sin());
                let (px, py) = (x - (9.0 - d * 2.0), y - 6.5);
                let s = px * ux + py * uy;
                let q = px * uy - py * ux;
                if dentro(0.0, s, LANZADOR_LARGO) && q.abs() < 3.4 {
                    return if dentro(12.4, s, 13.8) || dentro(2.0, s, 3.0) {
                        9
                    } else if q.abs() > 2.8 || q.abs() < 0.35 {
                        5
                    } else if s > 14.6 {
                        8
                    } else {
                        3
                    };
                }
                0
            }
            Tipo::Laser => {
                // Torreta: pedestal, cúpula y lente mirando al enemigo
                if y < 3.0 && dentro(1.0, x, 11.0) {
                    return 2;
                }
                if dentro(3.0, y, 8.0) && dentro(4.5, x, 7.5) {
                    return 3;
                }
                if dentro(8.0, y, 9.0) && dentro(3.0, x, 9.0) {
                    return 9;
                }
                let lente = ((x - (6.0 + d * 2.2)).powi(2) + (y - 12.8).powi(2)).sqrt();
                if lente < 1.5 {
                    return 7;
                }
                let r = ((x - 6.0).powi(2) + (y - 12.0).powi(2)).sqrt();
                if r < 3.9 {
                    return if r > 3.2 { 3 } else { 8 };
                }
                0
            }
        }
    }

    fn construir(&mut self, tipo: Tipo, frac: f64, id: u8, alto: &[i64], semilla: f64) {
        let (w, h) = tipo.tam();
        let k = U / C; // celdas por unidad
        let (wc, hc) = ((w * k).ceil() as i64, (h * k).ceil() as i64);
        let c0 = ((frac * self.cols as f64) as i64 - wc / 2).clamp(0, (self.cols as i64 - wc - 1).max(0));
        let centro = ((c0 + wc / 2) as usize).min(alto.len() - 1);
        let suelo = FILAS as i64 - alto[centro];
        // Allanar el terreno bajo la estructura (sin llevarse por delante a las vecinas)
        let m = (2.0 * k) as i64;
        for c in c0 - m..c0 + wc + m {
            for f in 0..FILAS as i64 {
                if f < suelo {
                    if self.idx(c, f).is_some_and(|i| self.est[i] == 255) {
                        self.poner(c, f, 0, 255);
                    }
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
            Tipo::Lanzador => {
                let a = LANZADOR_ANGULO.to_radians();
                mundo(9.0 - self.dir * 2.0 + self.dir * a.cos() * LANZADOR_LARGO, 6.5 + a.sin() * LANZADOR_LARGO)
            }
            Tipo::Laser => mundo(6.0 + self.dir * 2.2, 12.8),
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
            recarga: 0.0,
            calor: 0.0,
            bloqueado: false,
            objetivo: 0,
            fijando: 0.0,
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ClaseMisil {
    /// Misil balístico convencional
    Normal,
    /// Vehículo nuclear que todavía lleva dentro sus cabezas
    Nuclear,
    /// Cabeza nuclear ya separada
    Cabeza,
}

pub struct Misil {
    pub id: u64,
    pub de: usize,
    pub clase: ClaseMisil,
    pub p0: (f64, f64),
    pub v0: (f64, f64),
    pub g: f64,
    pub t: f64,
    pub tf: f64,
    pub vivo: bool,
    /// La defensa de largo alcance ya lo ha atacado o lo ha dado por perdido
    pub largo: bool,
    /// Lo mismo para la de corto alcance
    pub corto: bool,
    /// Hay un interceptor en vuelo hacia él (el láser espera a ver qué pasa)
    pub perseguido: bool,
    /// Segundos de haz láser que lleva encajados
    pub quemado: f64,
    pub humo: f64,
    /// Solo en el nuclear: instante de la separación y número de cabezas que lleva
    pub t_sep: f64,
    pub cabezas: usize,
}
impl Misil {
    pub fn pos(&self, t: f64) -> (f64, f64) {
        (self.p0.0 + self.v0.0 * t, self.p0.1 + self.v0.1 * t + 0.5 * self.g * t * t)
    }
    pub fn vel(&self, t: f64) -> (f64, f64) {
        (self.v0.0, self.v0.1 + self.g * t)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Capa {
    Largo,
    Corto,
}

pub struct Interceptor {
    pub de: usize,
    pub capa: Capa,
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

/// Haz láser encendido en este instante (de la lente al blanco)
pub struct Haz {
    pub de: usize,
    pub a: (f64, f64),
    pub b: (f64, f64),
}

/// Bola de fuego y hongo de una explosión nuclear
pub struct Hongo {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub dur: f64,
    pub r: f64,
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
    pub dur: f64,
    /// Tamaño de la letra en puntos
    pub tam: u32,
    pub s: String,
    pub col: (f64, f64, f64),
}

pub struct Estrella {
    pub x: f64,
    pub y: f64,
    pub tam: f64,
    pub fase: f64,
}

const MAX_PARTICULAS: usize = 6000;
const AMBAR: (f64, f64, f64) = (1.0, 0.82, 0.30);

pub struct Mundo {
    pub mons: Vec<(f64, f64, f64, f64)>,
    pub izq: (f64, f64),
    pub der: (f64, f64),
    pub techo: f64,
    pub bases: Vec<Base>,
    pub misiles: Vec<Misil>,
    pub inters: Vec<Interceptor>,
    pub haces: Vec<Haz>,
    pub hongos: Vec<Hongo>,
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
            haces: vec![],
            hongos: vec![],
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
        // Con una sola pantalla cada base ocupa el 40 % de un lado
        let (wa, xb, wb) = if n == 1 { (a.2 * 0.40, a.0 + a.2 * 0.60, a.2 * 0.40) } else { (a.2, b.0, b.2) };
        let plano = |w: f64| (ANCHO_PLANO * U).min(w);
        let dist = (xb + wb - plano(wb) / 2.0) - (a.0 + plano(wa) / 2.0);
        let (fa, fb) = (a.1 + a.3, b.1 + b.3);
        let ea = self.ritmo_de_llegada(dist, fa, fb);
        let eb = self.ritmo_de_llegada(dist, fb, fa);
        self.bases = vec![
            Base::nueva("ALFA", teal, 1.0, a.0, wa, fa, ea, 0, &mut self.rng),
            Base::nueva("OMEGA", coral, -1.0, xb, wb, fb, eb, n - 1, &mut self.rng),
        ];
    }

    /// Velocidad relativa con la que llegan los misiles a una base: la de un vuelo típico entre
    /// las dos bases (a `dist` píxeles), lanzado desde el suelo `fondo_rival` y que cae sobre
    /// `fondo`, dividida por `VEL_REFERENCIA`. Lo que cuenta en la defensa es el tiempo que una
    /// amenaza pasa a tiro, así que el alcance de las baterías y el ritmo del láser la siguen;
    /// si no, las pantallas grandes o muy juntas dejarían a la defensa sin tiempo de reacción.
    fn ritmo_de_llegada(&self, dist: f64, fondo: f64, fondo_rival: f64) -> f64 {
        let tf = (dist / 430.0).max(VUELO_MIN * 1.02);
        let caida = (fondo.max(fondo_rival - 31.0 * U) - 17.0 * U - (self.techo + 145.0)).max(120.0);
        // Velocidad al llegar: la de la parábola, más lo que gana (o pierde) por el desnivel
        (dist.hypot(4.0 * caida + fondo - fondo_rival) / tf / VEL_REFERENCIA).clamp(0.4, 4.0)
    }

    pub fn mon_de(&self, x: f64, y: f64) -> Option<usize> {
        self.mons.iter().position(|m| x >= m.0 && x < m.0 + m.2 && y >= m.1 - 400.0 && y < m.1 + m.3)
    }

    /// El próximo lanzamiento de cada base será nuclear (para el modo de prueba)
    pub fn forzar_nuclear(&mut self) {
        for b in self.bases.iter_mut() {
            b.forzar_nuclear = true;
        }
    }

    /// Hay un misil nuclear o alguna de sus cabezas en vuelo
    pub fn alerta_nuclear(&self) -> bool {
        self.misiles.iter().any(|m| m.clase != ClaseMisil::Normal)
    }

    fn aviso(&mut self, x: f64, y: f64, s: &str, col: (f64, f64, f64), tam: u32, dur: f64) {
        // Que el rótulo no se salga por los extremos del mundo ni por arriba
        let medio = s.chars().count() as f64 * tam as f64 * 0.48;
        let x = if self.der.0 - self.izq.0 > 2.0 * medio { x.clamp(self.izq.0 + medio, self.der.0 - medio) } else { x };
        let y = y.max(self.mon_de(x, y.max(self.techo)).map_or(self.techo, |i| self.mons[i].1) + 152.0);
        self.textos.push(Texto { x, y, t: 0.0, dur, tam, s: s.into(), col });
    }

    fn lanzar(&mut self, de: usize) {
        let rng = &mut self.rng;
        let silos: Vec<usize> = self.bases[de].estructuras.iter().enumerate().filter(|(_, e)| e.tipo == Tipo::Silo && e.viva()).map(|(i, _)| i).collect();
        if silos.is_empty() {
            return;
        }
        // Uno de cada NUCLEAR_CADA lanzamientos es nuclear: al empezar cada tanda se sortea cuál
        let b = &mut self.bases[de];
        if b.disparos % NUCLEAR_CADA == 0 {
            b.nuclear_en = rng.i(NUCLEAR_CADA as usize) as u32;
        }
        if b.forzar_nuclear {
            b.forzar_nuclear = false;
            b.nuclear_en = b.disparos % NUCLEAR_CADA;
        }
        let nuclear = b.disparos % NUCLEAR_CADA == b.nuclear_en;
        b.disparos += 1;

        let p0 = self.bases[de].estructuras[silos[rng.i(silos.len())]].boca;
        let en = 1 - de;
        let vivas: Vec<&Estructura> = self.bases[en].estructuras.iter().filter(|e| !e.caida).collect();
        let (tx, ty) = if nuclear {
            // El vehículo apunta al centro de lo que queda en pie; cada cabeza elegirá luego su blanco
            let b = &self.bases[en];
            let (a, z) = vivas.iter().fold((f64::MAX, f64::MIN), |(a, z), e| (a.min(e.centro.0), z.max(e.centro.0)));
            let medio = if vivas.is_empty() { (b.zona.0 + b.zona.1) / 2.0 } else { (a + z) / 2.0 };
            let x = (medio + rng.r(-0.08, 0.08) * (b.zona.1 - b.zona.0)).clamp(b.zona.0, b.zona.1);
            (x, b.superficie(x))
        } else if !vivas.is_empty() && rng.f() < 0.85 {
            let e = vivas[rng.i(vivas.len())];
            let x = e.centro.0 + rng.r(-0.45, 0.45) * e.ancho;
            (x, self.bases[en].superficie(x))
        } else {
            let b = &self.bases[en];
            let x = b.zona.0 + rng.r(0.05, 0.95) * (b.zona.1 - b.zona.0);
            (x, b.superficie(x))
        };
        let dist = (tx - p0.0).abs();
        let (tf, apex) = if nuclear {
            ((dist / rng.r(330.0, 400.0)).max(VUELO_MIN * rng.r(1.15, 1.30)), self.techo + rng.r(50.0, 130.0))
        } else {
            ((dist / rng.r(380.0, 480.0)).max(VUELO_MIN * rng.r(0.90, 1.15)), self.techo + rng.r(70.0, 220.0))
        };
        let caida = (p0.1.max(ty) - apex).max(120.0);
        let g = 8.0 * caida / (tf * tf);
        let v0 = ((tx - p0.0) / tf, (ty - p0.1 - 0.5 * g * tf * tf) / tf);
        let id = self.sig_id;
        self.sig_id += 1;
        let (t_sep, cabezas) = if nuclear { (tf * rng.r(SEPARACION.0, SEPARACION.1), CABEZAS_MIN + rng.i(CABEZAS_MAX - CABEZAS_MIN + 1)) } else { (f64::MAX, 0) };
        self.misiles.push(Misil {
            id,
            de,
            clase: if nuclear { ClaseMisil::Nuclear } else { ClaseMisil::Normal },
            p0,
            v0,
            g,
            t: 0.0,
            tf,
            vivo: true,
            largo: false,
            corto: false,
            perseguido: false,
            quemado: 0.0,
            humo: 0.0,
            t_sep,
            cabezas,
        });
        // Humo del lanzamiento (el nuclear levanta bastante más)
        let k = if nuclear { 1.8 } else { 1.0 };
        for _ in 0..(40.0 * k) as usize {
            let a = rng.r(0.0, std::f64::consts::TAU);
            let v = rng.r(20.0, 120.0) * k;
            self.parts.push(Particula {
                x: p0.0,
                y: p0.1 + 10.0,
                vx: a.cos() * v,
                vy: a.sin() * v * 0.4 - 10.0,
                vida: 0.0,
                max: rng.r(1.2, 2.6) * k,
                t0: 8.0,
                t1: rng.r(26.0, 44.0) * k,
                col: (0.55, 0.52, 0.60),
                a: 0.35,
                grav: -6.0,
                clase: Clase::Humo,
            });
        }
        self.expls.push(Explosion { x: p0.0, y: p0.1, t: 0.0, dur: 0.35 * k, r: 22.0 * k, tinte: (1.0, 0.75, 0.4) });
        if nuclear {
            self.aviso(p0.0, p0.1 - 46.0, "LANZAMIENTO NUCLEAR", AMBAR, 14, 3.2);
        }
    }

    /// El nuclear suelta sus cabezas: cada una cae por su cuenta sobre un blanco distinto.
    fn separar(&mut self, mi: usize) {
        let m = &mut self.misiles[mi];
        m.vivo = false;
        let (de, g, n, resto) = (m.de, m.g, m.cabezas, (m.tf - m.t).max(1.0));
        let (p, v) = (m.pos(m.t), m.vel(m.t));
        let en = 1 - de;
        let rng = &mut self.rng;
        let base = &self.bases[en];
        // Blancos: estructuras distintas, barajadas. Como mucho un silo por salva, para que
        // una sola salva no pueda decidir la ronda por sí sola.
        let mut cand: Vec<(f64, f64, bool)> = base.estructuras.iter().filter(|e| !e.caida).map(|e| (e.centro.0, e.ancho, e.tipo == Tipo::Silo)).collect();
        for i in (1..cand.len()).rev() {
            cand.swap(i, rng.i(i + 1));
        }
        let mut blancos = vec![];
        let mut silo = false;
        for (cx, ancho, es_silo) in cand {
            if blancos.len() == n {
                break;
            }
            if es_silo {
                if silo {
                    continue;
                }
                silo = true;
            }
            blancos.push(cx + rng.r(-0.3, 0.3) * ancho);
        }
        while blancos.len() < n {
            blancos.push(base.zona.0 + rng.r(0.05, 0.95) * (base.zona.1 - base.zona.0));
        }
        for tx in blancos {
            let ty = base.superficie(tx);
            let tr = resto * rng.r(0.92, 1.20);
            let v0 = ((tx - p.0) / tr, (ty - p.1 - 0.5 * g * tr * tr) / tr);
            let id = self.sig_id;
            self.sig_id += 1;
            self.misiles.push(Misil {
                id,
                de,
                clase: ClaseMisil::Cabeza,
                p0: p,
                v0,
                g,
                t: 0.0,
                tf: tr,
                vivo: true,
                largo: true, // ya quedan fuera del alcance de la defensa lejana
                corto: false,
                perseguido: false,
                quemado: 0.0,
                humo: 0.0,
                t_sep: f64::MAX,
                cabezas: 0,
            });
        }
        // El vehículo vacío se deshace en unos pocos restos
        for _ in 0..10 {
            self.parts.push(Particula {
                x: p.0,
                y: p.1,
                vx: v.0 * rng.r(0.5, 0.9) + rng.r(-40.0, 40.0),
                vy: v.1 + rng.r(-60.0, 20.0),
                vida: 0.0,
                max: rng.r(0.8, 1.6),
                t0: rng.r(2.0, 4.0),
                t1: 0.0,
                col: (0.62, 0.64, 0.72),
                a: 1.0,
                grav: 300.0,
                clase: Clase::Trozo,
            });
        }
        self.expls.push(Explosion { x: p.0, y: p.1, t: 0.0, dur: 0.5, r: 24.0, tinte: (1.0, 0.95, 0.8) });
        self.aviso(p.0, p.1 - 34.0, &format!("SEPARACIÓN · {n} CABEZAS"), AMBAR, 12, 2.4);
    }

    /// Capa de largo alcance: ataca en el tramo medio del vuelo, primero a los nucleares.
    fn defensa_largo(&mut self) {
        let mut orden: Vec<usize> = (0..self.misiles.len())
            .filter(|&i| {
                let m = &self.misiles[i];
                m.vivo && !m.largo && m.clase != ClaseMisil::Cabeza && m.t / m.tf >= LARGO_FASE_MIN
            })
            .collect();
        orden.sort_by_key(|&i| self.misiles[i].clase != ClaseMisil::Nuclear);
        // Con un nuclear en vuelo todavía sin atacar, el lanzador se reserva para él
        let mut reserva = [false; 2];
        for m in self.misiles.iter().filter(|m| m.vivo && !m.largo && m.clase == ClaseMisil::Nuclear) {
            reserva[m.de] = true;
        }
        for mi in orden {
            let m = &self.misiles[mi];
            let en = 1 - m.de;
            let base = &self.bases[en];
            if reserva[m.de] && m.clase == ClaseMisil::Normal {
                if m.t / m.tf > LARGO_FASE_MAX {
                    self.misiles[mi].largo = true;
                }
                continue;
            }
            let Some(li) = base.estructuras.iter().position(|e| e.tipo == Tipo::Lanzador && e.viva() && e.recarga <= 0.0) else {
                if m.t / m.tf > LARGO_FASE_MAX {
                    self.misiles[mi].largo = true;
                }
                continue;
            };
            let a = base.estructuras[li].boca;
            let mut ti: f64 = 1.0;
            for _ in 0..4 {
                let o = m.pos(m.t + ti);
                ti = ((o.0 - a.0).hypot(o.1 - a.1) / VEL_LARGO).max(1.0);
            }
            if (m.t + ti) / m.tf > LARGO_FASE_MAX {
                self.misiles[mi].largo = true; // ya no llega a tiempo: queda para las otras capas
                continue;
            }
            let objetivo = m.pos(m.t + ti);
            let sentido = m.v0.0.signum();
            let id = m.id;
            let rng = &mut self.rng;
            let acierta = rng.f() < if base.radar() { ACIERTO_LARGO } else { ACIERTO_LARGO_SIN_RADAR };
            let b = if acierta { objetivo } else { (objetivo.0 + rng.r(-1.0, 1.0) * 70.0 - sentido * 60.0, objetivo.1 + rng.r(-70.0, 90.0)) };
            let ctrl = (a.0 + (b.0 - a.0) * 0.18, b.1 + (a.1 - b.1) * rng.r(0.05, 0.25));
            self.inters.push(Interceptor { de: en, capa: Capa::Largo, a, ctrl, b, t: 0.0, ti, acierta, misil: id, humo: 0.0 });
            self.expls.push(Explosion { x: a.0, y: a.1, t: 0.0, dur: 0.4, r: 20.0, tinte: (0.9, 0.9, 1.0) });
            self.bases[en].estructuras[li].recarga = RECARGA_LARGO;
            let m = &mut self.misiles[mi];
            m.largo = true;
            m.perseguido = true;
        }
    }

    /// Capa de corto alcance: las baterías disparan en la fase terminal, sobre la propia base.
    fn defensa_corto(&mut self) {
        for mi in 0..self.misiles.len() {
            let m = &self.misiles[mi];
            let resto = m.tf - m.t;
            // Al vehículo nuclear entero solo lo para la capa de largo alcance
            if !m.vivo || m.corto || m.perseguido || m.clase == ClaseMisil::Nuclear || resto > CORTO_VENTANA.1 {
                continue;
            }
            if resto < CORTO_VENTANA.0 {
                self.misiles[mi].corto = true; // demasiado tarde: solo queda el láser
                continue;
            }
            let en = 1 - m.de;
            // Si un láser ya lo está quemando no se gasta además un interceptor
            let id = m.id;
            if m.quemado > 0.0 && self.bases[en].estructuras.iter().any(|e| e.objetivo == id && e.viva() && !e.bloqueado) {
                continue;
            }
            let rng = &mut self.rng;
            let ti = rng.r(0.95, 1.25).min(resto - 0.35);
            let objetivo = m.pos(m.t + ti);
            let base = &self.bases[en];
            let dist = |e: &Estructura| (e.boca.0 - objetivo.0).hypot(e.boca.1 - objetivo.1);
            let lista = |e: &Estructura| e.tipo == Tipo::Bateria && e.viva() && e.recarga <= 0.0 && dist(e) <= base.alcance_corto;
            let Some(bi) = (0..base.estructuras.len()).filter(|&i| lista(&base.estructuras[i])).min_by(|&p, &q| dist(&base.estructuras[p]).partial_cmp(&dist(&base.estructuras[q])).unwrap()) else {
                continue;
            };
            let a = base.estructuras[bi].boca;
            let acierta = rng.f() < if base.radar() { ACIERTO_CORTO } else { ACIERTO_CORTO_SIN_RADAR };
            let b = if acierta { objetivo } else { (objetivo.0 + rng.r(-1.0, 1.0) * 60.0 + m.v0.0.signum() * -50.0, objetivo.1 + rng.r(40.0, 80.0)) };
            let ctrl = (a.0 + (b.0 - a.0) * 0.15, a.1.min(b.1) - rng.r(80.0, 200.0));
            self.inters.push(Interceptor { de: en, capa: Capa::Corto, a, ctrl, b, t: 0.0, ti, acierta, misil: m.id, humo: 0.0 });
            self.bases[en].estructuras[bi].recarga = RECARGA_CORTO;
            let m = &mut self.misiles[mi];
            m.corto = true;
            m.perseguido = true;
        }
    }

    /// Capa láser: cada torreta fija la amenaza más inminente dentro de su alcance y mantiene
    /// el haz hasta quemarla. Disparar la calienta; si se sobrecalienta tiene que enfriarse.
    fn defensa_laser(&mut self, dt: f64) {
        self.haces.clear();
        let mut derribos = vec![];
        for bi in 0..self.bases.len() {
            let radar = self.bases[bi].radar();
            let dt_real = dt;
            let dt = dt * self.bases[bi].ritmo_laser;
            for ei in 0..self.bases[bi].estructuras.len() {
                let e = &self.bases[bi].estructuras[ei];
                if e.tipo != Tipo::Laser {
                    continue;
                }
                let (boca, activo, previo) = (e.boca, e.viva() && !e.bloqueado, e.objetivo);
                let (mut objetivo, mut fijando, mut dispara, mut quema) = (0, e.fijando, false, dt);
                if activo {
                    // Amenazas enemigas que ya caen y están dentro del alcance
                    let a_tiro = |m: &Misil| {
                        let p = m.pos(m.t);
                        m.vivo && m.de != bi && !m.perseguido && m.clase != ClaseMisil::Nuclear && m.vel(m.t).1 >= 0.0 && (p.0 - boca.0).hypot(p.1 - boca.1) <= ALCANCE_LASER
                    };
                    let mut blanco = self.misiles.iter().position(|m| m.id == previo && a_tiro(m));
                    if blanco.is_none() {
                        // La que antes vaya a caer
                        blanco = (0..self.misiles.len()).filter(|&i| a_tiro(&self.misiles[i])).min_by(|&p, &q| {
                            let (mp, mq) = (&self.misiles[p], &self.misiles[q]);
                            (mp.tf - mp.t).partial_cmp(&(mq.tf - mq.t)).unwrap()
                        });
                        fijando = if radar { LASER_FIJAR } else { LASER_FIJAR_SIN_RADAR };
                    }
                    if let Some(i) = blanco {
                        let m = &mut self.misiles[i];
                        objetivo = m.id;
                        // El paso en el que termina de fijar ya quema con el tiempo que sobra, y si el
                        // aguante se agota a mitad del paso siguiente se sortea, en esa proporción,
                        // si la amenaza cae ya o un paso después: así la eficacia del láser no
                        // depende de lo largo que sea el paso de simulación
                        if fijando > 0.0 {
                            fijando -= dt;
                            quema = (-fijando).max(0.0);
                        }
                        if fijando <= 0.0 {
                            dispara = true;
                            m.quemado += quema;
                            let p = m.pos(m.t);
                            self.haces.push(Haz { de: bi, a: boca, b: p });
                            let aguante = if m.clase == ClaseMisil::Cabeza { LASER_QUEMAR_CABEZA } else { LASER_QUEMAR };
                            if aguante - m.quemado <= self.rng.f() * dt {
                                m.vivo = false;
                                objetivo = 0;
                                derribos.push((bi, p));
                            }
                        }
                    }
                }
                let e = &mut self.bases[bi].estructuras[ei];
                e.objetivo = objetivo;
                e.fijando = fijando;
                if dispara {
                    e.calor += quema / LASER_CALENTAR;
                    if e.calor >= 1.0 {
                        e.calor = 1.0;
                        e.bloqueado = true;
                    }
                } else {
                    e.calor = (e.calor - dt_real / LASER_ENFRIAR).max(0.0);
                    if e.bloqueado && e.calor <= LASER_REARME {
                        e.bloqueado = false;
                    }
                }
            }
        }
        for (bi, p) in derribos {
            let col = self.bases[bi].color;
            self.explotar(p.0, p.1, 28.0, (col.0 * 0.4 + 0.6, col.1 * 0.4 + 0.6, col.2 * 0.4 + 0.6), 36);
            self.aviso(p.0, p.1 - 26.0, "LÁSER", col, 11, 1.8);
            self.stats[0] += 1;
        }
        // Chisporroteo en el punto donde quema cada haz
        for h in &self.haces {
            if self.rng.f() < dt * 90.0 {
                let a = self.rng.r(0.0, std::f64::consts::TAU);
                let v = self.rng.r(60.0, 220.0);
                self.parts.push(Particula {
                    x: h.b.0,
                    y: h.b.1,
                    vx: a.cos() * v,
                    vy: a.sin() * v,
                    vida: 0.0,
                    max: self.rng.r(0.15, 0.4),
                    t0: self.rng.r(1.5, 3.0),
                    t1: 1.0,
                    col: (1.0, 0.9, 0.7),
                    a: 1.0,
                    grav: 200.0,
                    clase: Clase::Chispa,
                });
            }
        }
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

    fn impacto(&mut self, de: usize, x: f64, y: f64, nuclear: bool) {
        let en = 1 - de;
        let rango = if nuclear { CRATER_NUCLEAR } else { CRATER };
        let r = self.rng.r(rango.0, rango.1);
        // La cabeza nuclear revienta algo más abajo del punto de contacto: arrasa la estructura
        // entera y muerde el terreno, en vez de llevarse solo lo más alto
        let yc = if nuclear { y + r * 0.45 } else { y };
        let trozos = self.bases[en].crater(x, yc, r, &mut self.rng);
        let col = self.bases[en].color;
        let mon = self.bases[en].mon;
        if nuclear {
            self.explotar(x, y, r * 1.7, (1.0, 0.7, 0.35), 170);
            self.hongos.push(Hongo { x, y, t: 0.0, dur: 9.0, r });
            for _ in 0..3 {
                let fx = x + self.rng.r(-1.0, 1.0) * r;
                self.fuegos.push(Fuego { base: en, x: fx, y: self.bases[en].superficie(fx) + 4.0, resto: self.rng.r(20.0, 38.0), acc: 0.0 });
            }
            // Polvo que barre el suelo a los lados
            for _ in 0..40 {
                let s = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                self.parts.push(Particula {
                    x: x + s * self.rng.r(0.0, r),
                    y: y + self.rng.r(-12.0, 6.0),
                    vx: s * self.rng.r(120.0, 420.0),
                    vy: self.rng.r(-50.0, -5.0),
                    vida: 0.0,
                    max: self.rng.r(2.0, 4.5),
                    t0: 14.0,
                    t1: self.rng.r(50.0, 90.0),
                    col: (0.36, 0.30, 0.36),
                    a: 0.40,
                    grav: -5.0,
                    clase: Clase::Humo,
                });
            }
            self.aviso(x, y - r * 4.2, "IMPACTO NUCLEAR", AMBAR, 14, 3.0);
            // Se nota en todas las pantallas, sobre todo en la de la base alcanzada
            for i in 0..self.mons.len() {
                let propio = i == mon;
                self.temblor[i] = self.temblor[i].max(if propio { 42.0 } else { 12.0 });
                self.destello[i] = self.destello[i].max(if propio { 0.95 } else { 0.30 });
            }
        } else {
            self.explotar(x, y, r * 1.5, (1.0, 0.6, 0.3), 90);
            self.fuegos.push(Fuego { base: en, x, y: y + 6.0, resto: self.rng.r(14.0, 30.0), acc: 0.0 });
            self.temblor[mon] = self.temblor[mon].max(16.0);
            self.destello[mon] = self.destello[mon].max(0.45);
        }
        for (tx, ty, m, tono) in trozos {
            let (cr, cg, cb) = color_material(m, col);
            let k = (0.86 + tono as f64 / 255.0 * 0.26) / 255.0;
            let a = (ty - y).atan2(tx - x);
            let v = self.rng.r(120.0, 420.0) * if nuclear { 1.4 } else { 1.0 };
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
                // Ni los hongos ni las llamas de la ronda anterior se quedan sobre la base nueva
                self.hongos.clear();
                self.parts.retain(|p| p.clase != Clase::Fuego);
                self.construir_bases();
            } else {
                self.fin = Some((t + dt, g));
            }
        }
        // Lanzamientos y recarga de la defensa
        for b in 0..self.bases.len() {
            for e in self.bases[b].estructuras.iter_mut() {
                e.recarga = (e.recarga - dt).max(0.0);
            }
            if self.fin.is_none() {
                self.bases[b].proximo -= dt;
                if self.bases[b].proximo <= 0.0 {
                    self.bases[b].proximo = self.rng.r(2.2, 5.5);
                    self.lanzar(b);
                }
            }
        }
        // Misiles
        let mut impactos = vec![];
        let mut separar = vec![];
        for (i, m) in self.misiles.iter_mut().enumerate() {
            if !m.vivo {
                continue;
            }
            m.t += dt;
            let p = m.pos(m.t);
            m.humo += dt;
            // Estela: gris la del misil convencional, densa y anaranjada con brasas la del
            // nuclear, y un hilo fino y breve la de cada cabeza
            let cada = match m.clase {
                ClaseMisil::Normal => 0.012,
                ClaseMisil::Nuclear => 0.010,
                ClaseMisil::Cabeza => 0.028,
            };
            while m.humo > cada {
                m.humo -= cada;
                let q = m.pos(m.t - m.humo);
                let rng = &mut self.rng;
                let (max, t0, t1, col, a) = match m.clase {
                    ClaseMisil::Normal => (rng.r(1.4, 2.4), 4.0, rng.r(16.0, 26.0), (0.62, 0.60, 0.70), 0.22),
                    ClaseMisil::Nuclear => (rng.r(2.0, 3.2), 6.0, rng.r(28.0, 42.0), (0.80, 0.66, 0.50), 0.26),
                    ClaseMisil::Cabeza => (rng.r(0.5, 0.9), 2.5, rng.r(6.0, 10.0), (0.95, 0.80, 0.70), 0.20),
                };
                self.parts.push(Particula { x: q.0, y: q.1, vx: rng.r(-8.0, 8.0), vy: rng.r(-8.0, 8.0), vida: 0.0, max, t0, t1, col, a, grav: -4.0, clase: Clase::Humo });
                if m.clase == ClaseMisil::Nuclear && rng.f() < 0.35 {
                    self.parts.push(Particula {
                        x: q.0,
                        y: q.1,
                        vx: rng.r(-14.0, 14.0),
                        vy: rng.r(-14.0, 14.0),
                        vida: 0.0,
                        max: rng.r(0.25, 0.55),
                        t0: rng.r(5.0, 8.0),
                        t1: 2.0,
                        col: (1.0, rng.r(0.5, 0.75), 0.2),
                        a: 0.8,
                        grav: 0.0,
                        clase: Clase::Fuego,
                    });
                }
            }
            let en = 1 - m.de;
            let bajando = m.vel(m.t).1 > 0.0;
            if m.t >= m.tf || (bajando && self.bases[en].solida(p.0, p.1)) {
                m.vivo = false;
                impactos.push((m.de, p.0, p.1, m.clase != ClaseMisil::Normal));
            } else if m.clase == ClaseMisil::Nuclear && m.t >= m.t_sep {
                separar.push(i);
            }
        }
        for i in separar {
            self.separar(i);
        }
        self.defensa_largo();
        self.defensa_corto();
        self.defensa_laser(dt);
        for (de, x, y, nuclear) in impactos {
            self.impacto(de, x, y, nuclear);
        }
        // Interceptores
        let mut fin_inter = vec![];
        for (i, it) in self.inters.iter_mut().enumerate() {
            it.t += dt;
            it.humo += dt;
            while it.humo > 0.01 {
                it.humo -= 0.01;
                let q = it.pos(it.t - it.humo);
                let largo = it.capa == Capa::Largo;
                self.parts.push(Particula {
                    x: q.0,
                    y: q.1,
                    vx: 0.0,
                    vy: 0.0,
                    vida: 0.0,
                    max: self.rng.r(0.8, 1.5) * if largo { 1.5 } else { 1.0 },
                    t0: 3.0,
                    t1: self.rng.r(9.0, 14.0) * if largo { 1.5 } else { 1.0 },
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
            let col = self.bases[it.de].color;
            let claro = (col.0 * 0.5 + 0.5, col.1 * 0.5 + 0.5, col.2 * 0.5 + 0.5);
            let Some(m) = self.misiles.iter_mut().find(|m| m.id == it.misil && m.vivo) else {
                // El blanco ya no existe: el interceptor se autodestruye
                self.explotar(it.b.0, it.b.1, 14.0, (0.9, 0.9, 1.0), 12);
                continue;
            };
            m.perseguido = false;
            let p = it.b;
            if it.acierta {
                m.vivo = false;
                if m.clase == ClaseMisil::Nuclear {
                    // Destruido antes de separarse: se pierden todas sus cabezas
                    self.explotar(p.0, p.1, 72.0, claro, 130);
                    self.aviso(p.0, p.1 - 44.0, "NUCLEAR NEUTRALIZADO", col, 14, 2.8);
                } else {
                    self.explotar(p.0, p.1, if it.capa == Capa::Largo { 54.0 } else { 46.0 }, claro, 70);
                    self.aviso(p.0, p.1 - 30.0, "INTERCEPTADO", col, 11, 1.8);
                }
                self.stats[0] += 1;
            } else {
                self.explotar(p.0, p.1, 18.0, (0.9, 0.9, 1.0), 20);
                self.aviso(p.0, p.1 - 24.0, "FALLO", (1.0, 0.45, 0.5), 11, 1.8);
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
        if self.parts.len() > MAX_PARTICULAS {
            let sobra = self.parts.len() - MAX_PARTICULAS;
            self.parts.drain(0..sobra);
        }
        for e in self.expls.iter_mut() {
            e.t += dt;
        }
        self.expls.retain(|e| e.t < e.dur);
        for h in self.hongos.iter_mut() {
            h.t += dt;
        }
        self.hongos.retain(|h| h.t < h.dur);
        for t in self.textos.iter_mut() {
            t.t += dt;
            t.y -= 18.0 * dt;
        }
        // Los rótulos no suben hasta taparse con los marcadores
        for i in 0..self.textos.len() {
            let (x, y) = (self.textos[i].x, self.textos[i].y);
            let techo = self.mon_de(x, y.max(self.techo)).map_or(self.techo, |m| self.mons[m].1);
            self.textos[i].y = y.max(techo + 134.0);
        }
        self.textos.retain(|t| t.t < t.dur);
        for v in self.temblor.iter_mut() {
            *v *= (-6.0 * dt).exp();
        }
        for v in self.destello.iter_mut() {
            *v *= (-5.0 * dt).exp();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const DT: f64 = 1.0 / 30.0;

    fn mundo(n: usize, semilla: u64) -> Mundo {
        Mundo::new((0..n).map(|i| (i as f64 * 1920.0, 0.0, 1920.0, 1080.0)).collect(), semilla)
    }

    /// Monitores de tamaños y alturas distintos, como en un escritorio real
    fn mundo_desigual(n: usize, semilla: u64) -> Mundo {
        let tam = [(1920.0, 1080.0, 0.0), (2560.0, 1440.0, -180.0), (1280.0, 1024.0, 56.0), (1920.0, 1200.0, 0.0), (1600.0, 900.0, 120.0)];
        let mut x = 0.0;
        let mons = (0..n)
            .map(|i| {
                let (w, h, y) = tam[(i + semilla as usize) % tam.len()];
                x += w;
                (x - w, y, w, h)
            })
            .collect();
        Mundo::new(mons, semilla)
    }

    /// Da por destruida una estructura sin tocar la rejilla (deja de contar como viva)
    fn anular(e: &mut Estructura) {
        e.total *= 100;
        assert!(!e.viva());
    }

    /// Deja a una base (o a las dos) sin ninguna capa de defensa
    fn sin_defensa(m: &mut Mundo, bases: &[usize]) {
        for &b in bases {
            for e in m.bases[b].estructuras.iter_mut() {
                if matches!(e.tipo, Tipo::Bateria | Tipo::Lanzador | Tipo::Laser) {
                    anular(e);
                }
            }
        }
    }

    fn sin_lanzamientos(m: &mut Mundo) {
        for b in m.bases.iter_mut() {
            b.proximo = 1e12;
        }
    }

    /// Amenaza inmóvil colocada a mano (para probar el láser)
    fn quieto(m: &mut Mundo, de: usize, p: (f64, f64)) -> u64 {
        amenaza(m, de, p, 0.0, 1e9)
    }

    /// Amenaza colocada a mano que se mueve en vertical a `vy` px/s y cae a los `tf` segundos.
    /// Las defensas de largo y corto alcance la dan por perdida.
    fn amenaza(m: &mut Mundo, de: usize, p: (f64, f64), vy: f64, tf: f64) -> u64 {
        let id = m.sig_id;
        m.sig_id += 1;
        m.misiles.push(Misil {
            id,
            de,
            clase: ClaseMisil::Cabeza,
            p0: p,
            v0: (0.0, vy),
            g: 0.0,
            t: 0.0,
            tf,
            vivo: true,
            largo: true,
            corto: true,
            perseguido: false,
            quemado: 0.0,
            humo: 0.0,
            t_sep: f64::MAX,
            cabezas: 0,
        });
        id
    }

    fn laser_de(m: &Mundo, b: usize) -> usize {
        m.bases[b].estructuras.iter().position(|e| e.tipo == Tipo::Laser).expect("la base tiene láser")
    }

    #[test]
    fn la_defensa_sigue_a_la_velocidad_de_llegada() {
        let ritmo = |mons: Vec<(f64, f64, f64, f64)>| {
            let m = Mundo::new(mons, 3);
            for b in &m.bases {
                assert!((0.4..=4.0).contains(&b.ritmo_laser));
                assert!((b.alcance_corto - ALCANCE_CORTO * b.ritmo_laser).abs() < 1e-9);
            }
            (m.bases[0].ritmo_laser, m.bases[1].ritmo_laser)
        };
        // En una pantalla más grande los misiles caen de más alto en el mismo tiempo: llegan más deprisa
        let (pequena, media, grande) = (ritmo(vec![(0.0, 0.0, 1280.0, 720.0)]).0, ritmo(vec![(0.0, 0.0, 1920.0, 1080.0)]).0, ritmo(vec![(0.0, 0.0, 3840.0, 2160.0)]).0);
        assert!(pequena < media && media < grande, "{pequena:.2} {media:.2} {grande:.2}");
        // Con varias pantallas iguales las dos bases quedan igual y cerca de la referencia
        let (a, b) = ritmo((0..3).map(|i| (i as f64 * 1920.0, 0.0, 1920.0, 1080.0)).collect());
        assert!(a == b && (0.8..1.2).contains(&a), "{a:.2}");
        // La base de la pantalla más alta está más abajo y los misiles le llegan más rápidos
        let (a, b) = ritmo(vec![(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 2560.0, 1440.0)]);
        assert!(b > a, "{a:.2} {b:.2}");
    }

    #[test]
    fn las_bases_de_distinto_ancho_tienen_la_misma_geometria() {
        // La disposición que rompía el equilibrio: una pantalla de 1920 y dos de 2560
        let mut m = Mundo::new(vec![(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 2560.0, 1080.0), (4480.0, 0.0, 2560.0, 1080.0)], 4);
        let (alfa, omega) = (&m.bases[0], &m.bases[1]);
        assert_eq!(alfa.zona, (0.0, 1920.0));
        assert_eq!(omega.zona, (7040.0 - 1920.0, 7040.0));
        assert_eq!(alfa.estructuras.len(), omega.estructuras.len());
        // Mismas distancias a la retaguardia en las dos bases (salvo el redondeo a celdas)
        for (a, o) in alfa.estructuras.iter().zip(&omega.estructuras) {
            assert!(a.tipo == o.tipo && a.total > 40 && o.total > 40);
            assert!(((a.centro.0 - alfa.zona.0) - (omega.zona.1 - o.centro.0)).abs() <= 2.0 * C, "{} frente a {}", a.centro.0, omega.zona.1 - o.centro.0);
        }
        assert_eq!(alfa.ritmo_laser, omega.ritmo_laser);
        // Todo lo que se lanza cae sobre la zona construida, no sobre el terreno vacío del frente
        sin_lanzamientos(&mut m);
        for i in 0..400 {
            m.lanzar(i % 2);
            let x = m.misiles.pop().unwrap();
            let zona = m.bases[1 - x.de].zona;
            let tx = x.pos(x.tf).0;
            assert!(tx >= zona.0 - 1e-6 && tx <= zona.1 + 1e-6, "blanco en {tx} fuera de {zona:?}");
            if x.clase == ClaseMisil::Nuclear {
                // El vehículo apunta al centro de lo que queda en pie
                assert!((tx - (zona.0 + zona.1) / 2.0).abs() < 0.2 * (zona.1 - zona.0), "nuclear apuntado a {tx}");
            }
            m.parts.clear();
            m.expls.clear();
            m.textos.clear();
        }
    }

    #[test]
    fn todas_las_bases_tienen_las_tres_capas() {
        for ancho in [1024.0, 1280.0, 1700.0, 1920.0, 2560.0, 3840.0] {
            for n in [1, 2, 3] {
                let m = Mundo::new((0..n).map(|i| (i as f64 * ancho, 0.0, ancho, 1080.0)).collect(), 9);
                for b in &m.bases {
                    for t in [Tipo::Silo, Tipo::Radar, Tipo::Lanzador, Tipo::Bateria, Tipo::Laser] {
                        assert!(b.vivas(t) >= 1, "falta una estructura con {n} monitores de {ancho}");
                    }
                    assert!(b.estructuras.iter().all(|e| e.total > 40), "estructura casi tapada por sus vecinas ({n} × {ancho})");
                }
            }
        }
    }

    #[test]
    fn uno_de_cada_diez_es_nuclear() {
        // Exactamente uno por tanda de diez mientras la base no se reconstruye
        let mut m = mundo(3, 11);
        let (mut nucleares, mut total) = (0, 0);
        for i in 0..2000 {
            m.lanzar(i % 2);
            let ultimo = m.misiles.last().unwrap();
            total += 1;
            nucleares += (ultimo.clase == ClaseMisil::Nuclear) as u32;
            if total % 20 == 0 {
                assert_eq!(nucleares * NUCLEAR_CADA, total, "tras {total} lanzamientos");
            }
            m.misiles.clear();
            m.parts.clear();
            m.expls.clear();
            m.textos.clear();
        }
        assert_eq!(nucleares, 200);
    }

    #[test]
    fn proporcion_nuclear_en_batalla() {
        // En batallas reales (con rondas que reinician la cuenta) sigue rondando 1/10
        let (mut nucleares, mut total) = (0u32, 0u32);
        for s in 0..4 {
            let mut m = mundo(2, 300 + s);
            let mut visto = 0;
            while m.reloj < 2500.0 {
                m.paso(DT);
                for x in m.misiles.iter().filter(|x| x.id > visto && x.clase != ClaseMisil::Cabeza) {
                    total += 1;
                    nucleares += (x.clase == ClaseMisil::Nuclear) as u32;
                }
                visto = m.sig_id - 1;
            }
        }
        let p = nucleares as f64 / total as f64;
        assert!(total > 2000, "pocos lanzamientos: {total}");
        assert!((0.085..=0.115).contains(&p), "proporción de nucleares {p:.3} ({nucleares} de {total})");
    }

    #[test]
    fn el_nuclear_se_separa_en_tres_a_cinco_cabezas() {
        let mut vistos = [0usize; CABEZAS_MAX + 1];
        for n in [1, 2, 3, 5] {
            for s in 0..12 {
                let mut m = mundo(n, 40 + s);
                sin_defensa(&mut m, &[0, 1]);
                sin_lanzamientos(&mut m);
                m.bases[0].forzar_nuclear = true;
                m.lanzar(0);
                let (id, previstas, t_sep, tf) = {
                    let x = &m.misiles[0];
                    assert_eq!(x.clase, ClaseMisil::Nuclear);
                    (x.id, x.cabezas, x.t_sep, x.tf)
                };
                assert!((CABEZAS_MIN..=CABEZAS_MAX).contains(&previstas));
                // Se separa pasado el apogeo, cuando ya empieza a bajar
                assert!(t_sep > tf * 0.5 && t_sep < tf * 0.75);
                while m.misiles.iter().any(|x| x.id == id) {
                    assert!(m.misiles.len() == 1, "no hay cabezas antes de separarse");
                    m.paso(DT);
                }
                let cabezas: Vec<&Misil> = m.misiles.iter().collect();
                assert_eq!(cabezas.len(), previstas, "{n} monitores, semilla {s}");
                assert!(cabezas.iter().all(|c| c.clase == ClaseMisil::Cabeza && c.de == 0));
                // Blancos distintos, todos dentro de la base enemiga
                let b = &m.bases[1];
                let mut xs: Vec<f64> = cabezas.iter().map(|c| c.pos(c.tf).0).collect();
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert!(xs.windows(2).all(|w| w[1] - w[0] > 10.0), "blancos repetidos: {xs:?}");
                assert!(xs.iter().all(|&x| x >= b.x0 && x <= b.x0 + b.cols as f64 * C));
                vistos[previstas] += 1;
                // Y todas acaban cayendo
                let impactos = m.stats[1];
                while !m.misiles.is_empty() {
                    m.paso(DT);
                }
                assert_eq!(m.stats[1] - impactos, previstas as u32);
                assert_eq!(m.hongos.len(), previstas);
            }
        }
        assert!(vistos[CABEZAS_MIN..].iter().all(|&v| v > 0), "no salen todos los tamaños de salva: {vistos:?}");
    }

    #[test]
    fn nuclear_interceptado_antes_de_separarse_no_deja_cabezas() {
        let mut casos = 0;
        for n in [1, 3] {
            for s in 0..40 {
                let mut m = mundo(n, 500 + s);
                sin_lanzamientos(&mut m);
                m.bases[0].forzar_nuclear = true;
                m.lanzar(0);
                let id = m.misiles[0].id;
                let t_sep = m.misiles[0].t_sep;
                let mut acierto = false;
                while let Some(x) = m.misiles.iter().find(|x| x.id == id) {
                    assert!(x.t < t_sep + DT);
                    if let Some(it) = m.inters.iter().find(|it| it.misil == id) {
                        // Solo la capa de largo alcance puede con el vehículo entero
                        assert_eq!(it.capa, Capa::Largo);
                        acierto |= it.acierta;
                    }
                    m.paso(DT);
                }
                if !acierto {
                    continue;
                }
                casos += 1;
                assert!(m.misiles.is_empty(), "han quedado cabezas tras interceptar el nuclear");
                for _ in 0..(12.0 / DT) as usize {
                    m.paso(DT);
                    assert!(m.misiles.is_empty());
                }
                assert_eq!(m.stats, [1, 0]);
                assert!(m.hongos.is_empty());
            }
        }
        assert!(casos >= 10, "solo {casos} nucleares interceptados");
    }

    #[test]
    fn cada_capa_actua_solo_en_su_alcance() {
        let (mut largos, mut cortos, mut haces) = (0, 0, 0);
        for n in [1, 2, 3, 5] {
            for s in 0..3 {
                let mut m = mundo_desigual(n, 70 + s);
                while m.reloj < 500.0 {
                    m.paso(DT);
                    // Interceptores recién lanzados en este paso
                    for it in m.inters.iter().filter(|it| it.t <= DT * 1.001) {
                        let x = m.misiles.iter().find(|x| x.id == it.misil).expect("blanco vivo al disparar");
                        assert_ne!(x.de, it.de);
                        let encuentro = x.t + it.ti;
                        let resto = x.tf - x.t;
                        let obj = x.pos(encuentro);
                        match it.capa {
                            Capa::Largo => {
                                largos += 1;
                                assert_ne!(x.clase, ClaseMisil::Cabeza, "el largo alcance no llega a las cabezas");
                                assert!(x.t / x.tf >= LARGO_FASE_MIN - 1e-9);
                                assert!(encuentro / x.tf <= LARGO_FASE_MAX + 1e-9, "encuentro en fase {:.2}", encuentro / x.tf);
                                assert!(encuentro < x.t_sep, "llegaría después de la separación");
                                let base = &m.bases[it.de];
                                assert!(base.estructuras.iter().any(|e| e.tipo == Tipo::Lanzador && e.boca == it.a));
                            }
                            Capa::Corto => {
                                cortos += 1;
                                assert_ne!(x.clase, ClaseMisil::Nuclear, "el corto alcance no ataca al vehículo entero");
                                assert!(resto <= CORTO_VENTANA.1 + 1e-9 && resto >= CORTO_VENTANA.0 - 1e-9, "resto {resto:.2}");
                                assert!((obj.0 - it.a.0).hypot(obj.1 - it.a.1) <= m.bases[it.de].alcance_corto + 1e-6);
                                // Fase terminal: el encuentro es sobre la propia base
                                let base = &m.bases[it.de];
                                let ancho = base.cols as f64 * C;
                                assert!(obj.0 > base.x0 - ancho * 0.5 && obj.0 < base.x0 + ancho * 1.5, "encuentro lejos de la base");
                                assert!(base.estructuras.iter().any(|e| e.tipo == Tipo::Bateria && e.boca == it.a));
                            }
                        }
                    }
                    for h in &m.haces {
                        haces += 1;
                        assert!((h.a.0 - h.b.0).hypot(h.a.1 - h.b.1) <= ALCANCE_LASER + 1e-6);
                        let e = m.bases[h.de].estructuras.iter().find(|e| e.tipo == Tipo::Laser && e.boca == h.a).expect("el haz sale de un láser");
                        assert!(e.calor > 0.0);
                    }
                }
            }
        }
        assert!(largos > 50 && cortos > 50 && haces > 50, "capas sin actuar: {largos} largos, {cortos} cortos, {haces} haces");
    }

    #[test]
    fn el_laser_no_dispara_fuera_de_alcance_ni_a_blancos_perseguidos() {
        let mut m = mundo(3, 5);
        sin_lanzamientos(&mut m);
        let li = laser_de(&m, 1);
        let boca = m.bases[1].estructuras[li].boca;
        let lejos = quieto(&mut m, 0, (boca.0, boca.1 - ALCANCE_LASER - 30.0));
        let cerca = quieto(&mut m, 0, (boca.0 - 100.0, boca.1 - 200.0));
        m.misiles[1].perseguido = true;
        for _ in 0..120 {
            m.paso(DT);
            assert!(m.haces.is_empty());
        }
        assert_eq!(m.bases[1].estructuras[li].calor, 0.0);
        // En cuanto deja de haber un interceptor en camino, el láser lo remata
        m.misiles[1].perseguido = false;
        let mut con_haz = 0;
        for _ in 0..60 {
            m.paso(DT);
            con_haz += m.haces.len();
            assert!(m.haces.iter().all(|h| h.de == 1));
        }
        assert!(con_haz > 0);
        assert!(m.misiles.iter().all(|x| x.id != cerca), "el láser no ha quemado el blanco cercano");
        assert!(m.misiles.iter().any(|x| x.id == lejos), "el láser ha alcanzado un blanco fuera de alcance");
        assert_eq!(m.stats[0], 1);
    }

    #[test]
    fn el_laser_se_calienta_y_se_enfria() {
        let mut m = mundo(3, 8);
        sin_lanzamientos(&mut m);
        let li = laser_de(&m, 0);
        let boca = m.bases[0].estructuras[li].boca;
        for i in 0..12 {
            quieto(&mut m, 1, (boca.0 + 20.0 * i as f64, boca.1 - 150.0));
        }
        // Mientras dispara el calor sube (solo afloja un instante al cambiar de blanco), hasta bloquearse
        let mut antes = 0.0;
        let mut t = 0.0;
        while !m.bases[0].estructuras[li].bloqueado {
            m.paso(DT);
            t += DT;
            let calor = m.bases[0].estructuras[li].calor;
            assert!(calor >= antes - 0.05 && calor <= 1.0);
            assert!(m.haces.is_empty() || calor > antes, "con el haz encendido el calor sube");
            antes = calor;
            assert!(t < 10.0, "el láser no llega a sobrecalentarse");
        }
        assert_eq!(antes, 1.0);
        let derribados = 12 - m.misiles.len();
        // Una ráfaga da para unas pocas cabezas, no para todas
        let tope = (LASER_CALENTAR / LASER_QUEMAR_CABEZA).ceil() as usize + 1;
        assert!((2..=tope).contains(&derribados), "derribados antes de sobrecalentarse: {derribados}");
        assert!(t >= LASER_CALENTAR / m.bases[0].ritmo_laser - DT);
        // Bloqueado: no dispara aunque sigan las amenazas delante, y se enfría
        let mut t = 0.0;
        while m.bases[0].estructuras[li].bloqueado {
            m.paso(DT);
            t += DT;
            assert!(m.haces.is_empty(), "dispara estando sobrecalentado");
            let calor = m.bases[0].estructuras[li].calor;
            assert!(calor < antes);
            antes = calor;
            assert!(t < LASER_ENFRIAR + 1.0);
        }
        assert!(antes <= LASER_REARME);
        assert!(t >= (1.0 - LASER_REARME) * LASER_ENFRIAR - 2.0 * DT);
        assert_eq!(m.misiles.len(), 12 - derribados);
        // Rearmado: vuelve a disparar
        let mut dispara = false;
        for _ in 0..30 {
            m.paso(DT);
            dispara |= !m.haces.is_empty();
        }
        assert!(dispara);
        // Sin amenazas se enfría del todo
        m.misiles.clear();
        for _ in 0..((LASER_ENFRIAR + 0.5) / DT) as usize {
            m.paso(DT);
        }
        let e = &m.bases[0].estructuras[li];
        assert!(e.calor == 0.0 && !e.bloqueado);
    }

    #[test]
    fn un_laser_destruido_no_dispara() {
        let mut m = mundo(3, 8);
        sin_lanzamientos(&mut m);
        let li = laser_de(&m, 0);
        let boca = m.bases[0].estructuras[li].boca;
        anular(&mut m.bases[0].estructuras[li]);
        quieto(&mut m, 1, (boca.0, boca.1 - 150.0));
        for _ in 0..90 {
            m.paso(DT);
            assert!(m.haces.is_empty());
        }
        assert_eq!(m.misiles.len(), 1);
    }

    #[test]
    fn destruir_estructuras_degrada_su_capa() {
        // Sin lanzador nadie ataca en el tramo medio; sin baterías nadie en la fase terminal
        for (quitar, capa) in [(Tipo::Lanzador, Capa::Largo), (Tipo::Bateria, Capa::Corto)] {
            let mut m = mundo(3, 21);
            let mut otras = 0;
            while m.reloj < 120.0 && m.fin.is_none() {
                for b in m.bases.iter_mut() {
                    for e in b.estructuras.iter_mut().filter(|e| e.tipo == quitar && e.viva()) {
                        anular(e);
                    }
                }
                m.paso(DT);
                assert!(m.inters.iter().all(|it| it.capa != capa));
                otras += m.inters.len();
            }
            assert!(otras > 0);
        }
    }

    #[test]
    fn un_impacto_nuclear_hace_mucho_mas_dano_que_uno_convencional() {
        let dano = |nuclear: bool| {
            let mut suma = 0.0;
            for s in 0..10 {
                let mut m = mundo(3, 900 + s);
                let e = &m.bases[1].estructuras[3 + (s as usize % 4)];
                let (x, antes) = (e.centro.0, m.bases[1].integridad());
                let y = m.bases[1].superficie(x);
                m.impacto(0, x, y, nuclear);
                suma += antes - m.bases[1].integridad();
                assert_eq!(m.hongos.len(), nuclear as usize);
                assert!(m.temblor[2] >= if nuclear { 40.0 } else { 16.0 });
            }
            suma / 10.0
        };
        let (convencional, nuclear) = (dano(false), dano(true));
        assert!(nuclear > convencional * 1.6, "nuclear {nuclear:.3} frente a convencional {convencional:.3}");
    }

    #[test]
    fn una_salva_nuclear_no_acaba_la_partida_ni_sin_defensa() {
        for n in [1, 2, 3] {
            for s in 0..25 {
                let mut m = mundo_desigual(n, 1200 + s);
                sin_defensa(&mut m, &[1]);
                sin_lanzamientos(&mut m);
                m.bases[0].forzar_nuclear = true;
                m.lanzar(0);
                while !m.misiles.is_empty() {
                    m.paso(DT);
                }
                assert!(m.stats[1] >= CABEZAS_MIN as u32);
                assert!(m.fin.is_none() && m.bases[1].silos_vivos() >= 1, "{n} monitores, semilla {s}: la salva ha acabado la ronda");
            }
        }
    }

    #[test]
    fn el_laser_solo_quema_amenazas_que_ya_caen() {
        let mut m = mundo(1, 5);
        sin_lanzamientos(&mut m);
        let li = laser_de(&m, 1);
        let boca = m.bases[1].estructuras[li].boca;
        // Un misil que todavía sube, aunque pase a tiro, no es cosa del láser
        let sube = amenaza(&mut m, 0, (boca.0 - 150.0, boca.1 - 150.0), -1.0, 1e9);
        for _ in 0..90 {
            m.paso(DT);
            assert!(m.haces.is_empty(), "el láser dispara a un misil que sube");
        }
        assert!(m.misiles.iter().any(|x| x.id == sube) && m.bases[1].estructuras[li].calor == 0.0);
        // El mismo misil, ya cayendo, sí
        m.misiles[0].v0.1 = 1.0;
        for _ in 0..30 {
            m.paso(DT);
        }
        assert!(m.misiles.is_empty() && m.stats[0] == 1);
    }

    #[test]
    fn el_laser_tarda_lo_mismo_con_cualquier_paso() {
        // Fijar y quemar una cabeza lleva de media el tiempo previsto, sea cual sea el paso:
        // no se redondea siempre hacia arriba a pasos enteros
        for dt in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.05] {
            let (mut suma, mut calor) = (0.0, 0.0);
            let mut previsto = 0.0;
            for s in 0..200 {
                let mut m = mundo(3, 8 + s);
                sin_lanzamientos(&mut m);
                let li = laser_de(&m, 0);
                let boca = m.bases[0].estructuras[li].boca;
                quieto(&mut m, 1, (boca.0 + 40.0, boca.1 - 150.0));
                previsto = (LASER_FIJAR + LASER_QUEMAR_CABEZA) / m.bases[0].ritmo_laser;
                let mut t = 0.0;
                while !m.misiles.is_empty() {
                    m.paso(dt);
                    t += dt;
                }
                assert!((t - previsto).abs() <= dt + 1e-9, "paso {dt:.4}: {t:.3} s frente a {previsto:.3} s");
                suma += t;
                calor += m.bases[0].estructuras[li].calor;
            }
            let (media, calor) = (suma / 200.0, calor / 200.0);
            assert!((media - previsto).abs() <= 0.006, "paso {dt:.4}: {media:.4} s de media frente a {previsto:.4} s");
            // Y el calor es el del tiempo de haz, no el de los pasos
            assert!((calor - LASER_QUEMAR_CABEZA / LASER_CALENTAR).abs() <= 0.02, "paso {dt:.4}: calor {calor:.3}");
        }
    }

    #[test]
    fn las_baterias_no_gastan_en_lo_que_ya_quema_el_laser() {
        let mut m = mundo(3, 8);
        sin_lanzamientos(&mut m);
        let li = laser_de(&m, 0);
        let boca = m.bases[0].estructuras[li].boca;
        // Entra en la ventana de las baterías justo después de que el láser empiece a quemarla
        let fijar = (LASER_FIJAR / m.bases[0].ritmo_laser / DT).ceil();
        let id = amenaza(&mut m, 1, (boca.0 + 40.0, boca.1 - 150.0), 0.0, CORTO_VENTANA.1 + (fijar + 0.5) * DT);
        m.misiles[0].clase = ClaseMisil::Normal;
        m.misiles[0].corto = false;
        let mut en_ventana = 0;
        while let Some(x) = m.misiles.iter().find(|x| x.id == id) {
            let resto = x.tf - x.t;
            en_ventana += (resto <= CORTO_VENTANA.1 && resto >= CORTO_VENTANA.0) as u32;
            assert!(x.quemado > 0.0 || resto > CORTO_VENTANA.1 - DT, "el láser no ha llegado a tiempo");
            m.paso(DT);
            assert!(m.inters.is_empty(), "una batería dispara a lo que ya quema el láser");
        }
        assert!(en_ventana >= 3, "la amenaza no ha estado a tiro de las baterías");
        assert_eq!(m.stats, [1, 0]);
        // Sin láser, la misma amenaza sí es cosa de las baterías
        anular(&mut m.bases[0].estructuras[li]);
        amenaza(&mut m, 1, (boca.0 + 40.0, boca.1 - 150.0), 0.0, CORTO_VENTANA.1 + (fijar + 0.5) * DT);
        m.misiles[0].corto = false;
        for _ in 0..12 {
            m.paso(DT);
        }
        assert!(m.inters.iter().any(|it| it.capa == Capa::Corto));
    }

    #[test]
    fn el_largo_alcance_se_reserva_para_el_nuclear() {
        let mut casos = 0;
        for s in 0..30 {
            let mut m = mundo(3, 600 + s);
            sin_lanzamientos(&mut m);
            // Un nuclear y, pisándole los talones, un convencional que entra antes en la ventana
            m.bases[0].forzar_nuclear = true;
            m.lanzar(0);
            m.lanzar(0);
            let (nuclear, normal) = (m.misiles[0].id, m.misiles[1].id);
            assert!(m.misiles[0].clase == ClaseMisil::Nuclear && m.misiles[1].clase == ClaseMisil::Normal);
            if m.misiles[1].tf >= m.misiles[0].tf {
                continue;
            }
            casos += 1;
            // Mientras el nuclear siga sin atacar, el lanzador no dispara a otra cosa
            loop {
                m.paso(DT);
                let x = m.misiles.iter().find(|x| x.id == nuclear).expect("el nuclear sigue en vuelo");
                assert!(x.t / x.tf <= LARGO_FASE_MAX, "el nuclear se ha quedado sin disparo con el lanzador libre");
                if x.largo {
                    break;
                }
                assert!(m.inters.iter().all(|it| it.capa != Capa::Largo), "el lanzador se ha gastado antes de tiempo");
            }
            let primero: Vec<&Interceptor> = m.inters.iter().filter(|it| it.capa == Capa::Largo).collect();
            assert!(primero.len() == 1 && primero[0].misil == nuclear);
            assert!(m.inters.iter().all(|it| it.misil != normal));
        }
        assert!(casos >= 10, "solo {casos} casos");
    }

    #[test]
    fn la_ronda_nueva_empieza_sin_hongos_ni_llamas() {
        let mut m = mundo(3, 12);
        sin_lanzamientos(&mut m);
        // Impacto nuclear en plena cuenta atrás del fin de ronda
        m.fin = Some((6.0, 0));
        let x = m.bases[1].estructuras[2].centro.0;
        let y = m.bases[1].superficie(x);
        m.impacto(0, x, y, true);
        let version = m.bases[1].version;
        assert!(version > 0);
        for _ in 0..30 {
            m.paso(DT);
        }
        assert!(!m.hongos.is_empty() && !m.fuegos.is_empty() && m.parts.iter().any(|p| p.clase == Clase::Fuego));
        while m.fin.is_some() {
            m.paso(DT);
        }
        // Bases recién reconstruidas y nada de la ronda anterior encima
        assert!(m.bases[1].version == 0 && m.bases[1].integridad() == 1.0);
        assert!(m.hongos.is_empty() && m.fuegos.is_empty() && m.misiles.is_empty());
        assert!(m.parts.iter().all(|p| p.clase != Clase::Fuego));
    }

    #[test]
    fn monitores_diminutos_no_rompen_nada() {
        // Bases más estrechas que una estructura (solo posible en el modo de prueba)
        for (n, w, h) in [(4, 80.0, 240.0), (8, 40.0, 240.0), (1, 320.0, 240.0), (2, 100.0, 4000.0)] {
            let mut m = Mundo::new((0..n).map(|i| (i as f64 * w, 0.0, w, h)).collect(), 2);
            m.forzar_nuclear();
            for _ in 0..(120.0 / DT) as usize {
                m.paso(DT);
                comprobar(&m);
            }
        }
    }

    #[test]
    fn el_laser_llega_a_sobrecalentarse_en_batalla() {
        for n in [1, 3] {
            let mons: Vec<_> = (0..n).map(|i| (i as f64 * 1920.0, 0.0, 1920.0, 1080.0)).collect();
            let b = balance(&mons, 8, 1500.0, DT);
            let parte = b.bloqueado as f64 / b.pasos as f64;
            // De vez en cuando, no casi siempre
            assert!((0.001..0.08).contains(&parte), "{n} monitores: sobrecalentado el {:.2} % del tiempo", parte * 100.0);
        }
    }

    #[test]
    fn ninguna_base_parte_con_ventaja() {
        // Pantallas de distinto ancho, de distinta altura, y una sola pantalla pequeña
        for txt in ["1920x1080+2*2560x1080", "2*1920x1080+3840x1080", "1920x1080+2560x1440", "1280x720"] {
            let b = balance(&disposicion(txt), 12, 2500.0, DT);
            let total = (b.victorias[0] + b.victorias[1]) as f64;
            let alfa = b.victorias[0] as f64 / total;
            assert!(total >= 60.0, "{txt}: solo {total} rondas");
            assert!((0.38..=0.62).contains(&alfa), "{txt}: ALFA gana {} de {total} rondas", b.victorias[0]);
        }
    }

    #[test]
    fn las_rondas_duran_parecido_en_cualquier_disposicion() {
        for txt in ["1920x1080", "3*1920x1080", "5*1920x1080", "1920x1080+2*2560x1080", "2560x1440", "3840x2160", "1280x720", "3*2560x1440"] {
            let b = balance(&disposicion(txt), 12, 2500.0, DT);
            assert!((140.0..=480.0).contains(&b.media()), "{txt}: las rondas duran {:.0} s de media", b.media());
        }
    }

    fn comprobar(m: &Mundo) {
        let bien = |p: (f64, f64)| p.0.is_finite() && p.1.is_finite();
        for x in &m.misiles {
            assert!(bien(x.pos(x.t)) && bien(x.vel(x.t)) && x.tf.is_finite() && x.g.is_finite() && x.g > 0.0);
        }
        for it in &m.inters {
            assert!(bien(it.pos(it.t)) && it.ti.is_finite() && it.ti > 0.0);
        }
        for h in &m.haces {
            assert!(bien(h.a) && bien(h.b));
        }
        for p in &m.parts {
            assert!(bien((p.x, p.y)) && p.vida.is_finite());
        }
        for b in &m.bases {
            assert!(b.integridad().is_finite());
            for e in &b.estructuras {
                assert!(e.calor.is_finite() && (0.0..=1.0).contains(&e.calor) && e.recarga.is_finite() && e.recarga >= 0.0);
                assert!(e.vivas <= e.total);
            }
        }
        assert!(m.temblor.iter().chain(m.destello.iter()).all(|v| v.is_finite() && *v >= 0.0 && *v <= 60.0));
        // Número de entidades acotado
        assert!(m.misiles.len() <= 48, "misiles: {}", m.misiles.len());
        assert!(m.inters.len() <= 24, "interceptores: {}", m.inters.len());
        assert!(m.haces.len() <= 4);
        assert!(m.parts.len() <= MAX_PARTICULAS);
        assert!(m.expls.len() <= 120, "explosiones: {}", m.expls.len());
        assert!(m.hongos.len() <= 24, "hongos: {}", m.hongos.len());
        assert!(m.fuegos.len() <= 90, "fuegos: {}", m.fuegos.len());
        assert!(m.textos.len() <= 60, "textos: {}", m.textos.len());
    }

    /// Simula `segundos` y devuelve la duración de cada ronda terminada
    fn batalla(m: &mut Mundo, segundos: f64, dt: f64, vigilar: bool) -> Vec<f64> {
        let (mut rondas, mut inicio, mut antes) = (vec![], 0.0, false);
        while m.reloj < segundos {
            m.paso(dt);
            if vigilar {
                comprobar(m);
            }
            let fin = m.fin.is_some();
            if fin && !antes {
                rondas.push(m.reloj - inicio);
            }
            if !fin && antes {
                inicio = m.reloj;
            }
            antes = fin;
        }
        rondas
    }

    #[test]
    fn batallas_largas_con_1_2_3_y_5_monitores() {
        for n in [1, 2, 3, 5] {
            for s in 0..3u64 {
                let mut m = if s == 0 { mundo(n, 31) } else { mundo_desigual(n, 31 + s) };
                // Pasos de distinto tamaño, incluido el máximo que usa el bucle de dibujo
                let dt = [1.0 / 30.0, 0.05, 1.0 / 60.0][s as usize];
                let rondas = batalla(&mut m, if dt < 0.02 { 700.0 } else { 1500.0 }, dt, true);
                assert!(!rondas.is_empty(), "{n} monitores, semilla {s}: ninguna ronda terminada");
                assert_eq!(m.marcador[0] + m.marcador[1], rondas.len() as u32);
                assert!(m.stats[0] > 0 && m.stats[1] > 0);
            }
        }
    }

    /// Disposición de monitores a partir de un texto como «3*1920x1080» o «1920x1080+2560x1440»
    fn disposicion(txt: &str) -> Vec<(f64, f64, f64, f64)> {
        let mut mons = vec![];
        let mut x = 0.0;
        for parte in txt.split('+') {
            let (n, tam) = parte.split_once('*').unwrap_or(("1", parte));
            let (w, h) = tam.split_once('x').expect("ANCHOxALTO");
            let (w, h): (f64, f64) = (w.trim().parse().expect("ancho"), h.trim().parse().expect("alto"));
            for _ in 0..n.trim().parse::<usize>().expect("número de monitores") {
                mons.push((x, 0.0, w, h));
                x += w;
            }
        }
        mons
    }

    /// Resumen de varias batallas con la misma disposición
    #[derive(Default)]
    struct Balance {
        rondas: Vec<f64>,
        victorias: [u32; 2],
        stats: [u32; 2],
        pasos: u64,
        /// Pasos con algún láser sobrecalentado
        bloqueado: u64,
    }
    impl Balance {
        fn media(&self) -> f64 {
            self.rondas.iter().sum::<f64>() / self.rondas.len().max(1) as f64
        }
    }

    fn balance(mons: &[(f64, f64, f64, f64)], semillas: u64, segundos: f64, dt: f64) -> Balance {
        let una = |s: u64| {
            let mut m = Mundo::new(mons.to_vec(), 1000 + s * 77);
            let mut r = Balance::default();
            let (mut inicio, mut antes) = (0.0, false);
            while m.reloj < segundos {
                m.paso(dt);
                r.pasos += 1;
                r.bloqueado += m.bases.iter().any(|b| b.capa(Tipo::Laser).2) as u64;
                let fin = m.fin.is_some();
                if fin && !antes {
                    r.rondas.push(m.reloj - inicio);
                }
                if !fin && antes {
                    inicio = m.reloj;
                }
                antes = fin;
            }
            r.victorias = m.marcador;
            r.stats = m.stats;
            r
        };
        let partes: Vec<Balance> = std::thread::scope(|sc| {
            let hilos: Vec<_> = (0..semillas).map(|s| sc.spawn(move || una(s))).collect();
            hilos.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut total = Balance::default();
        for p in partes {
            total.rondas.extend(p.rondas);
            for i in 0..2 {
                total.victorias[i] += p.victorias[i];
                total.stats[i] += p.stats[i];
            }
            total.pasos += p.pasos;
            total.bloqueado += p.bloqueado;
        }
        total
    }

    /// Diagnóstico de equilibrio (no es una comprobación): duración media de las rondas,
    /// reparto de victorias y uso del láser.
    ///   cargo test --release equilibrio -- --ignored --nocapture
    /// Con GEO="3*1920x1080;1920x1080+2560x1440;…" se eligen otras disposiciones de monitores,
    /// con SEMILLAS el número de batallas por disposición y con HZ los pasos por segundo.
    #[test]
    #[ignore]
    fn equilibrio() {
        let geo = std::env::var("GEO").unwrap_or_else(|_| "1920x1080;2*1920x1080;3*1920x1080;5*1920x1080;1920x1080+2*2560x1080;2560x1440;3*2560x1440;1280x720".into());
        let semillas = std::env::var("SEMILLAS").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
        let hz: f64 = std::env::var("HZ").ok().and_then(|s| s.parse().ok()).unwrap_or(30.0);
        for txt in geo.split(';').map(str::trim).filter(|t| !t.is_empty()) {
            let mons = disposicion(txt);
            let m = Mundo::new(mons.clone(), 1);
            let b = balance(&mons, semillas, 3000.0, 1.0 / hz);
            println!(
                "{txt:>30}: ritmo {:.2}/{:.2}, {:3} rondas, media {:3.0} s, ALFA {:3} · OMEGA {:3}, interceptado {:2.0} %, láser sobrecalentado {:.2} % del tiempo",
                m.bases[0].ritmo_laser,
                m.bases[1].ritmo_laser,
                b.rondas.len(),
                b.media(),
                b.victorias[0],
                b.victorias[1],
                b.stats[0] as f64 * 100.0 / (b.stats[0] + b.stats[1]).max(1) as f64,
                b.bloqueado as f64 * 100.0 / b.pasos.max(1) as f64
            );
        }
    }
}
