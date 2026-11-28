//! Imágenes precalculadas con cairo (se hacen una vez): el decorado de cada pantalla
//! (cielo, Vía Láctea, luna, montañas con bruma y pinos) y los sprites de los misiles,
//! las cabezas nucleares y los interceptores.
//! Así cada fotograma solo pega texturas en vez de rasterizar formas complejas.
use crate::mundo::{Mundo, Rng};
use gtk::cairo;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::f64::consts::{PI, TAU};

fn textura(surf: cairo::ImageSurface) -> gdk::Texture {
    let (w, h, stride) = (surf.width(), surf.height(), surf.stride() as usize);
    surf.flush();
    let datos = surf.take_data().map(|d| d.to_vec()).unwrap_or_default();
    gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::B8g8r8a8Premultiplied, &glib::Bytes::from_owned(datos), stride).upcast()
}

/// Relieve de cresta (picos afilados) continuo en coordenadas del mundo
fn cresta(x: f64, semilla: f64, escala: f64) -> f64 {
    let mut h = 0.0;
    let mut a = 1.0;
    let mut f = 0.0016 / escala;
    for i in 0..6 {
        let s = (x * f + semilla * (i as f64 + 1.7) * 3.1).sin();
        h += a * (1.0 - s.abs()).powf(1.8);
        a *= 0.5;
        f *= 2.07;
    }
    h / 1.97
}

pub fn fondo(m: &Mundo, mi: usize, escala: i32) -> gdk::Texture {
    let (mx, my, mw, mh) = m.mons[mi];
    let k = escala as f64;
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (mw * k) as i32, (mh * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);

    // Cielo
    let g = cairo::LinearGradient::new(0.0, 0.0, 0.0, mh);
    g.add_color_stop_rgb(0.0, 0.012, 0.016, 0.055);
    g.add_color_stop_rgb(0.45, 0.035, 0.040, 0.120);
    g.add_color_stop_rgb(0.72, 0.110, 0.070, 0.210);
    g.add_color_stop_rgb(0.90, 0.250, 0.110, 0.240);
    g.add_color_stop_rgb(1.0, 0.300, 0.130, 0.250);
    cr.set_source(&g).unwrap();
    cr.paint().unwrap();

    cr.translate(-mx, -my);
    let (iz, de) = (m.izq.0, m.der.0);
    let ancho = de - iz;
    let banda = |x: f64| my.min(m.techo) + 80.0 + ((x - iz) / ancho) * 380.0 + 60.0 * ((x - iz) / ancho * PI * 1.3).sin();

    // Vía Láctea: resplandor y polvo de estrellas a lo largo de una banda diagonal
    let mut x = iz;
    while x < de {
        if x > mx - 400.0 && x < mx + mw + 400.0 {
            let y = banda(x);
            for (r, a, c) in [(260.0, 0.035, (0.55, 0.50, 0.80)), (120.0, 0.045, (0.85, 0.80, 0.95))] {
                let rg = cairo::RadialGradient::new(x, y, 0.0, x, y, r);
                rg.add_color_stop_rgba(0.0, c.0, c.1, c.2, a);
                rg.add_color_stop_rgba(1.0, c.0, c.1, c.2, 0.0);
                cr.set_source(&rg).unwrap();
                cr.arc(x, y, r, 0.0, TAU);
                cr.fill().unwrap();
            }
        }
        x += 70.0;
    }
    let mut rng = Rng::new(424242);
    for _ in 0..(ancho * 4.5) as usize {
        let x = iz + rng.f() * ancho;
        let off = (rng.f() + rng.f() + rng.f() - 1.5) * 150.0;
        let y = banda(x) + off;
        if x < mx - 4.0 || x > mx + mw + 4.0 {
            continue;
        }
        let a = rng.r(0.15, 0.6) * (1.0 - off.abs() / 260.0).max(0.0);
        cr.set_source_rgba(0.9, 0.9, 1.0, a);
        cr.rectangle(x, y, 0.8, 0.8);
        cr.fill().unwrap();
    }
    // Nubes oscuras de polvo dentro de la banda
    let mut x = iz;
    let mut rng = Rng::new(99);
    while x < de {
        let y = banda(x) + rng.r(-40.0, 40.0);
        if x > mx - 200.0 && x < mx + mw + 200.0 {
            let r = rng.r(40.0, 110.0);
            let rg = cairo::RadialGradient::new(x, y, 0.0, x, y, r);
            rg.add_color_stop_rgba(0.0, 0.01, 0.01, 0.04, 0.35);
            rg.add_color_stop_rgba(1.0, 0.01, 0.01, 0.04, 0.0);
            cr.set_source(&rg).unwrap();
            cr.arc(x, y, r, 0.0, TAU);
            cr.fill().unwrap();
        }
        x += rng.r(60.0, 160.0);
    }
    // Estrellas fijas (las más brillantes parpadean aparte)
    for e in &m.estrellas {
        cr.set_source_rgba(0.88, 0.90, 1.0, 0.55);
        cr.arc(e.x, e.y, e.tam * 0.5, 0.0, TAU);
        cr.fill().unwrap();
    }

    // Luna con mares, oscurecimiento del borde y halo
    let (cx, cy) = luna(m);
    if cx > mx - 400.0 && cx < mx + mw + 400.0 {
        let r = 46.0;
        for (rr, a) in [(420.0, 0.06), (200.0, 0.09), (90.0, 0.18)] {
            let rg = cairo::RadialGradient::new(cx, cy, r * 0.8, cx, cy, rr);
            rg.add_color_stop_rgba(0.0, 0.85, 0.84, 1.0, a);
            rg.add_color_stop_rgba(1.0, 0.85, 0.84, 1.0, 0.0);
            cr.set_source(&rg).unwrap();
            cr.paint().unwrap();
        }
        cr.save().unwrap();
        cr.arc(cx, cy, r, 0.0, TAU);
        cr.clip();
        let rg = cairo::RadialGradient::new(cx - r * 0.25, cy - r * 0.25, 0.0, cx, cy, r);
        rg.add_color_stop_rgb(0.0, 0.98, 0.97, 0.94);
        rg.add_color_stop_rgb(0.75, 0.88, 0.87, 0.86);
        rg.add_color_stop_rgb(1.0, 0.66, 0.65, 0.72);
        cr.set_source(&rg).unwrap();
        cr.paint().unwrap();
        let mut rng = Rng::new(7);
        for (dx, dy, rr, a) in [(-0.30, -0.25, 0.32, 0.30), (0.10, -0.35, 0.22, 0.25), (0.25, 0.05, 0.28, 0.28), (-0.15, 0.25, 0.20, 0.22), (0.35, -0.10, 0.12, 0.2)] {
            let (x, y, rr) = (cx + dx * r, cy + dy * r, rr * r);
            let rg = cairo::RadialGradient::new(x, y, 0.0, x, y, rr);
            rg.add_color_stop_rgba(0.0, 0.48, 0.48, 0.56, a);
            rg.add_color_stop_rgba(0.7, 0.48, 0.48, 0.56, a * 0.6);
            rg.add_color_stop_rgba(1.0, 0.48, 0.48, 0.56, 0.0);
            cr.set_source(&rg).unwrap();
            cr.paint().unwrap();
        }
        for _ in 0..40 {
            let (a, d) = (rng.r(0.0, TAU), rng.f().sqrt() * r * 0.9);
            let rr = rng.r(0.6, 3.0);
            cr.set_source_rgba(0.45, 0.45, 0.52, rng.r(0.15, 0.35));
            cr.arc(cx + a.cos() * d, cy + a.sin() * d, rr, 0.0, TAU);
            cr.fill().unwrap();
        }
        cr.restore().unwrap();
    }

    // Montañas: tres capas, de lejos (claras, con bruma) a cerca (oscuras, con pinos)
    let fondo_y = m.mons.iter().fold(f64::MIN, |a, x| a.max(x.1 + x.3));
    let capas = [
        (fondo_y - 260.0, 300.0, 1.6, (0.20, 0.14, 0.30), (0.26, 0.15, 0.32), 0.0),
        (fondo_y - 180.0, 230.0, 1.0, (0.12, 0.085, 0.20), (0.17, 0.10, 0.24), 0.0),
        (fondo_y - 110.0, 120.0, 0.55, (0.055, 0.04, 0.10), (0.07, 0.045, 0.12), 1.0),
    ];
    for (n, (base, alto, esc, c_arriba, c_abajo, pinos)) in capas.into_iter().enumerate() {
        let sem = 1.3 + n as f64 * 2.9;
        let perfil = |x: f64| base - alto * cresta(x, sem, esc);
        let x0 = mx - 20.0;
        let x1 = mx + mw + 20.0;
        cr.move_to(x0, fondo_y + 10.0);
        let mut x = x0;
        while x <= x1 {
            cr.line_to(x, perfil(x));
            x += 3.0;
        }
        cr.line_to(x1, fondo_y + 10.0);
        cr.close_path();
        let g = cairo::LinearGradient::new(0.0, base - alto, 0.0, fondo_y);
        g.add_color_stop_rgb(0.0, c_arriba.0, c_arriba.1, c_arriba.2);
        g.add_color_stop_rgb(1.0, c_abajo.0 * 0.6, c_abajo.1 * 0.6, c_abajo.2 * 0.6);
        cr.set_source(&g).unwrap();
        cr.fill().unwrap();
        // Luz de luna en las crestas: solo en las laderas que miran a la luna
        let mut x = x0;
        while x <= x1 {
            let (y, y2) = (perfil(x), perfil(x + 3.0));
            let pend = (y2 - y) / 3.0;
            let hacia = if x < cx { -pend } else { pend };
            if hacia > 0.05 {
                cr.set_source_rgba(0.80, 0.78, 1.0, (0.10 + hacia * 0.25).min(0.35) * (1.0 - n as f64 * 0.25));
                cr.move_to(x, y + 0.6);
                cr.line_to(x + 3.0, y2 + 0.6);
                cr.set_line_width(1.4);
                cr.stroke().unwrap();
            }
            x += 3.0;
        }
        // Pinos en la capa cercana
        if pinos > 0.0 {
            let mut rng = Rng::new(31337);
            let mut x = iz;
            while x < de {
                let paso = rng.r(3.0, 9.0);
                let h = rng.r(8.0, 22.0) * (0.6 + 0.4 * cresta(x * 3.0, 9.0, 0.3));
                if x > x0 && x < x1 && rng.f() < 0.8 {
                    let y = perfil(x) + 2.0;
                    cr.move_to(x - h * 0.22, y);
                    cr.line_to(x, y - h);
                    cr.line_to(x + h * 0.22, y);
                    cr.close_path();
                    cr.set_source_rgb(0.035, 0.028, 0.065);
                    cr.fill().unwrap();
                }
                x += paso;
            }
        }
        // Bruma al pie de la capa
        let g = cairo::LinearGradient::new(0.0, base - alto * 0.4, 0.0, base + 40.0);
        g.add_color_stop_rgba(0.0, 0.42, 0.26, 0.52, 0.0);
        g.add_color_stop_rgba(1.0, 0.42, 0.26, 0.52, 0.16 - n as f64 * 0.04);
        cr.set_source(&g).unwrap();
        cr.rectangle(x0, base - alto, x1 - x0, alto + 200.0);
        cr.fill().unwrap();
    }
    drop(cr);
    textura(surf)
}

pub fn luna(m: &Mundo) -> (f64, f64) {
    let c = m.mons[m.centro];
    (c.0 + c.2 * 0.72, c.1 + 150.0)
}

/// Misil balístico (apunta a la derecha): 40×12 px lógicos
pub fn misil(color: (f64, f64, f64), escala: i32) -> gdk::Texture {
    let k = escala as f64 * 2.0;
    let (w, h) = (40.0, 12.0);
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (w * k) as i32, (h * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);
    let cy = h / 2.0;
    // Aletas
    cr.set_source_rgb(0.30, 0.32, 0.38);
    for s in [-1.0, 1.0] {
        cr.move_to(3.0, cy + s * 2.0);
        cr.line_to(0.5, cy + s * 5.8);
        cr.line_to(7.0, cy + s * 2.0);
        cr.close_path();
        cr.fill().unwrap();
    }
    // Cuerpo cilíndrico
    let g = cairo::LinearGradient::new(0.0, cy - 2.4, 0.0, cy + 2.4);
    g.add_color_stop_rgb(0.0, 0.96, 0.97, 1.0);
    g.add_color_stop_rgb(0.35, 0.82, 0.84, 0.90);
    g.add_color_stop_rgb(1.0, 0.36, 0.38, 0.46);
    cr.set_source(&g).unwrap();
    cr.rectangle(2.0, cy - 2.4, 28.0, 4.8);
    cr.fill().unwrap();
    // Bandas
    cr.set_source_rgba(0.15, 0.16, 0.2, 0.7);
    for x in [9.0, 21.0] {
        cr.rectangle(x, cy - 2.4, 0.7, 4.8);
        cr.fill().unwrap();
    }
    // Ojiva con el color de la base
    cr.move_to(30.0, cy - 2.4);
    cr.curve_to(35.0, cy - 2.4, 38.5, cy - 0.8, 39.5, cy);
    cr.curve_to(38.5, cy + 0.8, 35.0, cy + 2.4, 30.0, cy + 2.4);
    cr.close_path();
    let g = cairo::LinearGradient::new(0.0, cy - 2.4, 0.0, cy + 2.4);
    g.add_color_stop_rgb(0.0, (color.0 * 1.2).min(1.0), (color.1 * 1.2).min(1.0), (color.2 * 1.2).min(1.0));
    g.add_color_stop_rgb(1.0, color.0 * 0.45, color.1 * 0.45, color.2 * 0.45);
    cr.set_source(&g).unwrap();
    cr.fill().unwrap();
    // Tobera
    cr.set_source_rgb(0.2, 0.2, 0.24);
    cr.rectangle(0.8, cy - 1.8, 1.4, 3.6);
    cr.fill().unwrap();
    drop(cr);
    textura(surf)
}

/// Interceptor (más fino): 26×6 px lógicos
pub fn interceptor(color: (f64, f64, f64), escala: i32) -> gdk::Texture {
    let k = escala as f64 * 2.0;
    let (w, h) = (26.0, 6.0);
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (w * k) as i32, (h * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);
    let cy = h / 2.0;
    cr.set_source_rgb(0.35, 0.37, 0.44);
    for s in [-1.0, 1.0] {
        cr.move_to(1.5, cy + s * 1.2);
        cr.line_to(0.3, cy + s * 2.9);
        cr.line_to(5.0, cy + s * 1.2);
        cr.close_path();
        cr.fill().unwrap();
    }
    let g = cairo::LinearGradient::new(0.0, cy - 1.3, 0.0, cy + 1.3);
    g.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
    g.add_color_stop_rgb(1.0, 0.55, 0.57, 0.65);
    cr.set_source(&g).unwrap();
    cr.rectangle(1.0, cy - 1.3, 19.0, 2.6);
    cr.fill().unwrap();
    cr.move_to(20.0, cy - 1.3);
    cr.curve_to(23.0, cy - 1.3, 25.0, cy - 0.4, 25.8, cy);
    cr.curve_to(25.0, cy + 0.4, 23.0, cy + 1.3, 20.0, cy + 1.3);
    cr.close_path();
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.fill().unwrap();
    drop(cr);
    textura(surf)
}

/// Misil nuclear de cabezas múltiples (apunta a la derecha): 60×18 px lógicos. Más grueso que
/// el convencional, oscuro, con franjas de aviso y una cofia ancha que guarda las cabezas.
pub fn misil_nuclear(color: (f64, f64, f64), escala: i32) -> gdk::Texture {
    let k = escala as f64 * 2.0;
    let (w, h) = (60.0, 18.0);
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (w * k) as i32, (h * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);
    let cy = h / 2.0;
    // Aletas
    cr.set_source_rgb(0.24, 0.25, 0.31);
    for s in [-1.0, 1.0] {
        cr.move_to(4.0, cy + s * 3.4);
        cr.line_to(0.6, cy + s * 8.6);
        cr.line_to(11.0, cy + s * 3.4);
        cr.close_path();
        cr.fill().unwrap();
    }
    // Cuerpo: primera etapa oscura
    let cuerpo = |a: f64, b: f64| {
        let g = cairo::LinearGradient::new(0.0, cy - 3.8, 0.0, cy + 3.8);
        g.add_color_stop_rgb(0.0, a, a, a + 0.05);
        g.add_color_stop_rgb(0.35, a * 0.82, a * 0.82, a * 0.86);
        g.add_color_stop_rgb(1.0, b, b, b + 0.04);
        g
    };
    cr.set_source(&cuerpo(0.62, 0.16)).unwrap();
    cr.rectangle(3.0, cy - 3.8, 24.0, 7.6);
    cr.fill().unwrap();
    // Segunda etapa clara
    cr.set_source(&cuerpo(0.96, 0.36)).unwrap();
    cr.rectangle(27.0, cy - 3.8, 15.0, 7.6);
    cr.fill().unwrap();
    // Franjas de aviso amarillas y negras entre etapas
    for (i, x) in [21.0, 23.0, 25.0, 27.0].into_iter().enumerate() {
        if i % 2 == 0 {
            cr.set_source_rgb(1.0, 0.80, 0.12);
        } else {
            cr.set_source_rgb(0.08, 0.08, 0.10);
        }
        cr.rectangle(x, cy - 3.8, 2.0, 7.6);
        cr.fill().unwrap();
    }
    cr.set_source_rgba(0.10, 0.10, 0.14, 0.75);
    for x in [11.0, 36.0] {
        cr.rectangle(x, cy - 3.8, 0.8, 7.6);
        cr.fill().unwrap();
    }
    // Cofia abultada con el color de la base
    cr.move_to(42.0, cy - 3.8);
    cr.curve_to(44.0, cy - 5.2, 50.0, cy - 5.0, 54.0, cy - 2.6);
    cr.curve_to(57.0, cy - 1.2, 58.8, cy - 0.4, 59.5, cy);
    cr.curve_to(58.8, cy + 0.4, 57.0, cy + 1.2, 54.0, cy + 2.6);
    cr.curve_to(50.0, cy + 5.0, 44.0, cy + 5.2, 42.0, cy + 3.8);
    cr.close_path();
    let g = cairo::LinearGradient::new(0.0, cy - 5.0, 0.0, cy + 5.0);
    g.add_color_stop_rgb(0.0, (color.0 * 1.25).min(1.0), (color.1 * 1.25).min(1.0), (color.2 * 1.25).min(1.0));
    g.add_color_stop_rgb(1.0, color.0 * 0.40, color.1 * 0.40, color.2 * 0.40);
    cr.set_source(&g).unwrap();
    cr.fill().unwrap();
    // Tobera
    cr.set_source_rgb(0.16, 0.16, 0.20);
    cr.rectangle(1.0, cy - 2.8, 2.2, 5.6);
    cr.fill().unwrap();
    drop(cr);
    textura(surf)
}

/// Cabeza nuclear ya separada: un cono romo de 18×8 px lógicos con el escudo térmico delante
pub fn cabeza(color: (f64, f64, f64), escala: i32) -> gdk::Texture {
    let k = escala as f64 * 2.0;
    let (w, h) = (18.0, 8.0);
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (w * k) as i32, (h * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);
    let cy = h / 2.0;
    cr.move_to(1.0, cy - 3.4);
    cr.line_to(13.0, cy - 1.3);
    cr.curve_to(15.5, cy - 0.9, 17.0, cy - 0.4, 17.5, cy);
    cr.curve_to(17.0, cy + 0.4, 15.5, cy + 0.9, 13.0, cy + 1.3);
    cr.line_to(1.0, cy + 3.4);
    cr.close_path();
    let g = cairo::LinearGradient::new(0.0, cy - 3.4, 0.0, cy + 3.4);
    g.add_color_stop_rgb(0.0, 0.92, 0.93, 0.98);
    g.add_color_stop_rgb(0.4, 0.62, 0.64, 0.72);
    g.add_color_stop_rgb(1.0, 0.20, 0.21, 0.28);
    cr.set_source(&g).unwrap();
    cr.fill().unwrap();
    // Banda con el color de la base y punta al rojo
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.move_to(4.0, cy - 2.9);
    cr.line_to(6.0, cy - 2.55);
    cr.line_to(6.0, cy + 2.55);
    cr.line_to(4.0, cy + 2.9);
    cr.close_path();
    cr.fill().unwrap();
    let g = cairo::LinearGradient::new(12.0, 0.0, 17.5, 0.0);
    g.add_color_stop_rgba(0.0, 1.0, 0.55, 0.2, 0.0);
    g.add_color_stop_rgba(1.0, 1.0, 0.9, 0.6, 1.0);
    cr.set_source(&g).unwrap();
    cr.rectangle(12.0, cy - 1.5, 5.5, 3.0);
    cr.fill().unwrap();
    drop(cr);
    textura(surf)
}

/// Interceptor de largo alcance: 40×10 px lógicos, de dos etapas, bastante mayor que el de las baterías
pub fn interceptor_largo(color: (f64, f64, f64), escala: i32) -> gdk::Texture {
    let k = escala as f64 * 2.0;
    let (w, h) = (40.0, 10.0);
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, (w * k) as i32, (h * k) as i32).unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.scale(k, k);
    let cy = h / 2.0;
    // Aletas de cola y aletas de control a media altura
    cr.set_source_rgb(0.33, 0.35, 0.43);
    for s in [-1.0, 1.0] {
        cr.move_to(2.0, cy + s * 2.2);
        cr.line_to(0.4, cy + s * 4.8);
        cr.line_to(8.0, cy + s * 2.2);
        cr.close_path();
        cr.fill().unwrap();
        cr.move_to(19.0, cy + s * 1.5);
        cr.line_to(18.0, cy + s * 3.4);
        cr.line_to(23.0, cy + s * 1.5);
        cr.close_path();
        cr.fill().unwrap();
    }
    // Acelerador grueso
    let g = cairo::LinearGradient::new(0.0, cy - 2.3, 0.0, cy + 2.3);
    g.add_color_stop_rgb(0.0, 0.98, 0.98, 1.0);
    g.add_color_stop_rgb(1.0, 0.46, 0.48, 0.58);
    cr.set_source(&g).unwrap();
    cr.rectangle(1.2, cy - 2.3, 16.8, 4.6);
    cr.fill().unwrap();
    // Anillo entre etapas con el color de la base
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.rectangle(16.0, cy - 2.3, 2.0, 4.6);
    cr.fill().unwrap();
    // Segunda etapa fina
    let g = cairo::LinearGradient::new(0.0, cy - 1.6, 0.0, cy + 1.6);
    g.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
    g.add_color_stop_rgb(1.0, 0.55, 0.57, 0.66);
    cr.set_source(&g).unwrap();
    cr.rectangle(18.0, cy - 1.6, 15.0, 3.2);
    cr.fill().unwrap();
    cr.move_to(33.0, cy - 1.6);
    cr.curve_to(36.5, cy - 1.6, 38.8, cy - 0.5, 39.6, cy);
    cr.curve_to(38.8, cy + 0.5, 36.5, cy + 1.6, 33.0, cy + 1.6);
    cr.close_path();
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.fill().unwrap();
    drop(cr);
    textura(surf)
}

/// Sprites de una base, con su color
pub struct Sprites {
    pub misil: gdk::Texture,
    pub nuclear: gdk::Texture,
    pub cabeza: gdk::Texture,
    pub corto: gdk::Texture,
    pub largo: gdk::Texture,
}

pub fn sprites(color: (f64, f64, f64), escala: i32) -> Sprites {
    Sprites {
        misil: misil(color, escala),
        nuclear: misil_nuclear(color, escala),
        cabeza: cabeza(color, escala),
        corto: interceptor(color, escala),
        largo: interceptor_largo(color, escala),
    }
}
