//! Protector de pantalla «misiles»: una ventana superpuesta por pantalla que dibuja su trozo
//! de un mundo compartido. Se cierra al pulsar una tecla, hacer clic o mover el ratón.
//! Con la variable MISILES_PRUEBA se abre en su lugar una ventana normal para verificar.
mod bloqueo;
mod decorado;
mod mundo;
mod pam;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use mundo::{Capa, Clase, ClaseMisil, Hongo, Mundo, Tipo, C, FILAS};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn rgba(c: (f64, f64, f64), a: f64) -> gdk::RGBA {
    gdk::RGBA::new(c.0 as f32, c.1 as f32, c.2 as f32, a.clamp(0.0, 1.0) as f32)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
}
fn pt(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}
fn stop(o: f32, c: (f64, f64, f64), a: f64) -> gsk::ColorStop {
    gsk::ColorStop::new(o, rgba(c, a))
}
/// Mancha suave (degradado radial a transparente)
fn mancha(s: &gtk::Snapshot, x: f64, y: f64, r: f64, c: (f64, f64, f64), a: f64) {
    if r < 0.5 || a <= 0.005 {
        return;
    }
    s.append_radial_gradient(&rect(x - r, y - r, 2.0 * r, 2.0 * r), &pt(x, y), r as f32, r as f32, 0.0, 1.0, &[stop(0.0, c, a), stop(0.45, c, a * 0.55), stop(1.0, c, 0.0)]);
}

pub struct Escena {
    pub mundo: Mundo,
    pub texturas: Vec<(u64, Option<gdk::Texture>)>,
    pub decor: Vec<Option<gdk::Texture>>,
    pub sprites: Vec<decorado::Sprites>,
    pub inicio: Instant,
    pub bloqueo: Option<bloqueo::Panel>,
}

// ── Widget que dibuja una pantalla ───────────────────────────────────────────
mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Vista {
        pub escena: OnceCell<Rc<RefCell<Escena>>>,
        pub mon: Cell<usize>,
        /// Pantalla real en la que está (no la hay en el modo de prueba)
        pub monitor: RefCell<Option<gdk::Monitor>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Vista {
        const NAME: &'static str = "MisilesVista";
        type Type = super::Vista;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for Vista {}
    impl WidgetImpl for Vista {
        fn snapshot(&self, s: &gtk::Snapshot) {
            if let Some(e) = self.escena.get() {
                let mut e = e.borrow_mut();
                // Entre un cambio de pantallas y el reajuste del mundo puede no haber trozo
                // para esta vista: se queda en negro un instante en vez de romperse.
                if self.mon.get() < e.mundo.mons.len() {
                    dibujar(&self.obj(), &mut e, self.mon.get(), s);
                } else {
                    let (w, h) = (self.obj().width() as f64, self.obj().height() as f64);
                    s.append_color(&gdk::RGBA::BLACK, &rect(0.0, 0.0, w, h));
                }
            }
        }
    }
}
glib::wrapper! {
    pub struct Vista(ObjectSubclass<imp::Vista>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn texto(w: &Vista, s: &gtk::Snapshot, txt: &str, fuente: &str, x: f64, y: f64, centrar: f64, col: (f64, f64, f64), a: f64) -> (f64, f64) {
    let l = w.create_pango_layout(Some(txt));
    l.set_font_description(Some(&pango::FontDescription::from_string(fuente)));
    let (ancho, alto) = l.pixel_size();
    s.save();
    s.translate(&pt(x - ancho as f64 * centrar, y));
    s.append_layout(&l, &rgba(col, a));
    s.restore();
    (ancho as f64, alto as f64)
}

fn dibujar(w: &Vista, esc: &mut Escena, mi: usize, s: &gtk::Snapshot) {
    // Texturas de las bases (solo se rehacen si cambian)
    for (i, b) in esc.mundo.bases.iter().enumerate() {
        if esc.texturas.len() <= i {
            esc.texturas.push((u64::MAX, None));
        }
        let clave = b.version ^ ((b.x0 as u64) << 40);
        if esc.texturas[i].0 != clave {
            let bytes = glib::Bytes::from_owned(b.rgba());
            let t = gdk::MemoryTexture::new(b.cols as i32, FILAS as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, b.cols * 4);
            esc.texturas[i] = (clave, Some(t.upcast()));
        }
    }
    let escala = w.scale_factor().max(1);
    if esc.decor.len() < esc.mundo.mons.len() {
        esc.decor.resize(esc.mundo.mons.len(), None);
    }
    if esc.decor[mi].is_none() {
        esc.decor[mi] = Some(decorado::fondo(&esc.mundo, mi, escala));
    }
    if esc.sprites.is_empty() {
        esc.sprites = esc.mundo.bases.iter().map(|b| decorado::sprites(b.color, 2)).collect();
    }
    let m = &esc.mundo;
    let (mx, my, mw, mh) = m.mons[mi];
    let t = m.reloj;
    let tem = m.temblor[mi];
    let (ox, oy) = ((t * 61.0).sin() * tem, (t * 47.0).cos() * tem * 0.7);

    s.push_clip(&rect(0.0, 0.0, mw, mh));
    s.save();
    // Decorado precalculado (cielo, Vía Láctea, luna, montañas), con un poco de temblor
    if let Some(d) = &esc.decor[mi] {
        s.append_texture(d, &rect((ox * 0.3).clamp(-4.0, 4.0) - 4.0, (oy * 0.3).clamp(-4.0, 4.0) - 4.0, mw + 8.0, mh + 8.0));
    }
    // Mientras tiembla la imagen se acerca un poco, lo justo para que la sacudida no
    // descubra los bordes del terreno
    let z = 1.0 + 2.2 * tem / mw.min(mh);
    s.translate(&pt(mw / 2.0 + ox, mh / 2.0 + oy));
    s.scale(z as f32, z as f32);
    s.translate(&pt(-mx - mw / 2.0, -my - mh / 2.0));
    let vis = |x: f64, y: f64, r: f64| x + r >= mx - 40.0 && x - r <= mx + mw + 40.0 && y + r >= my - 40.0 && y - r <= my + mh + 40.0;

    // Las estrellas más brillantes parpadean
    for e in &m.estrellas {
        if e.tam < 1.6 || !vis(e.x, e.y, 2.0) {
            continue;
        }
        let a = 0.5 + 0.5 * (t * 1.3 + e.fase).sin();
        mancha(s, e.x, e.y, e.tam * 3.0, (0.85, 0.88, 1.0), a * 0.5);
    }
    // Humo (detrás de las bases)
    for p in &m.parts {
        if p.clase != Clase::Humo {
            continue;
        }
        let k = p.vida / p.max;
        let r = p.t0 + (p.t1 - p.t0) * k;
        if vis(p.x, p.y, r) {
            mancha(s, p.x, p.y, r, p.col, p.a * (1.0 - k) * (k * 8.0).min(1.0));
        }
    }
    // Haces láser: línea brillante con resplandor, de la lente al blanco. Van por detrás de
    // las bases: la torreta dispara por detrás de las estructuras vecinas, no a través de ellas
    for h in &m.haces {
        let col = m.bases[h.de].color;
        let claro = (col.0 * 0.4 + 0.6, col.1 * 0.4 + 0.6, col.2 * 0.4 + 0.6);
        let (dx, dy) = (h.b.0 - h.a.0, h.b.1 - h.a.1);
        let largo = dx.hypot(dy);
        if largo < 1.0 {
            continue;
        }
        let pulso = 0.85 + 0.15 * (t * 70.0).sin();
        s.save();
        s.translate(&pt(h.a.0, h.a.1));
        s.rotate(dy.atan2(dx).to_degrees() as f32);
        s.append_linear_gradient(&rect(0.0, -11.0, largo, 22.0), &pt(0.0, -11.0), &pt(0.0, 11.0), &[stop(0.0, col, 0.0), stop(0.5, col, 0.55 * pulso), stop(1.0, col, 0.0)]);
        s.append_linear_gradient(&rect(0.0, -3.5, largo, 7.0), &pt(0.0, -3.5), &pt(0.0, 3.5), &[stop(0.0, claro, 0.0), stop(0.5, claro, 0.95), stop(1.0, claro, 0.0)]);
        s.append_color(&rgba((1.0, 1.0, 1.0), 0.95), &rect(0.0, -0.8, largo, 1.6));
        s.restore();
    }
    // Bases
    for (i, b) in m.bases.iter().enumerate() {
        let w_px = b.cols as f64 * C;
        let h_px = FILAS as f64 * C;
        if b.x0 + w_px < mx || b.x0 > mx + mw {
            continue;
        }
        if let Some(tex) = &esc.texturas[i].1 {
            s.append_scaled_texture(tex, gsk::ScalingFilter::Linear, &rect(b.x0, b.y0, w_px, h_px));
        }
        // Balizas rojas que parpadean y luz de las ventanas
        for e in &b.estructuras {
            if e.caida {
                continue;
            }
            if (t * 1.6 + e.centro.0 * 0.01).sin() > 0.3 {
                mancha(s, e.boca.0, e.boca.1, 16.0, (1.0, 0.3, 0.4), 0.55);
            }
            if e.tipo == Tipo::Laser && e.calor > 0.02 {
                // la lente se pone al rojo según se calienta
                mancha(s, e.boca.0, e.boca.1, 9.0 + 16.0 * e.calor, (1.0, 0.42, 0.18), e.calor * 0.75);
            }
            if e.tipo == Tipo::Radar {
                // haz giratorio del radar
                let a = t * 1.8 * b.dir;
                let (rx, ry) = (e.centro.0, e.boca.1 + 30.0);
                mancha(s, rx + a.cos() * 160.0, ry - a.sin().abs() * 120.0, 60.0, (0.35, 0.9, 1.0), 0.10);
            }
        }
    }
    // Fuego
    for p in &m.parts {
        if p.clase != Clase::Fuego {
            continue;
        }
        let k = p.vida / p.max;
        let r = p.t0 + (p.t1 - p.t0) * k;
        if vis(p.x, p.y, r) {
            let col = (p.col.0, p.col.1 * (1.0 - k * 0.6), p.col.2 * (1.0 - k));
            mancha(s, p.x, p.y, r * 1.8, col, p.a * (1.0 - k) * 0.35);
            mancha(s, p.x, p.y, r, (1.0, 0.85, 0.5), p.a * (1.0 - k) * 0.6);
        }
    }
    // Trozos y chispas
    for p in &m.parts {
        if !vis(p.x, p.y, 8.0) {
            continue;
        }
        let k = p.vida / p.max;
        match p.clase {
            Clase::Trozo => s.append_color(&rgba(p.col, 1.0 - k * k), &rect(p.x, p.y, p.t0, p.t0)),
            Clase::Chispa => {
                let r = p.t0 * (1.0 - k) + 0.5;
                mancha(s, p.x, p.y, r * 3.0, p.col, (1.0 - k) * 0.5);
                s.append_color(&rgba((1.0, 0.95, 0.8), 1.0 - k), &rect(p.x - r * 0.5, p.y - r * 0.5, r, r));
            }
            _ => {}
        }
    }
    // Misiles
    for mi_ in &m.misiles {
        let p = mi_.pos(mi_.t);
        if !vis(p.0, p.1, 70.0) {
            continue;
        }
        let Some(sp) = esc.sprites.get(mi_.de) else { continue };
        let v = mi_.vel(mi_.t);
        let ang = v.1.atan2(v.0).to_degrees();
        let col = m.bases[mi_.de].color;
        let fl = 0.8 + 0.2 * (t * 40.0 + mi_.id as f64).sin();
        s.save();
        s.translate(&pt(p.0, p.1));
        s.rotate(ang as f32);
        match mi_.clase {
            ClaseMisil::Normal => {
                let llama = 30.0 * fl;
                s.append_radial_gradient(&rect(-20.0 - llama, -8.0, llama + 4.0, 16.0), &pt(-20.0, 0.0), llama as f32, 5.0, 0.0, 1.0, &[stop(0.0, (1.0, 0.95, 0.75), 0.95), stop(0.3, (1.0, 0.6, 0.2), 0.7), stop(1.0, (0.9, 0.25, 0.1), 0.0)]);
                mancha(s, -20.0, 0.0, 22.0 * fl, (1.0, 0.55, 0.2), 0.35);
                s.append_texture(&sp.misil, &rect(-20.0, -6.0, 40.0, 12.0));
            }
            ClaseMisil::Nuclear => {
                // Más grande y con una llama mucho más larga
                let llama = 58.0 * fl;
                s.append_radial_gradient(&rect(-30.0 - llama, -13.0, llama + 6.0, 26.0), &pt(-30.0, 0.0), llama as f32, 9.0, 0.0, 1.0, &[stop(0.0, (1.0, 0.97, 0.80), 0.98), stop(0.3, (1.0, 0.65, 0.2), 0.8), stop(1.0, (0.9, 0.25, 0.1), 0.0)]);
                mancha(s, -30.0, 0.0, 38.0 * fl, (1.0, 0.55, 0.2), 0.45);
                s.append_texture(&sp.nuclear, &rect(-30.0, -9.0, 60.0, 18.0));
            }
            ClaseMisil::Cabeza => {
                // Sin motor: solo la estela incandescente de la reentrada
                s.append_radial_gradient(&rect(-57.0, -5.0, 52.0, 10.0), &pt(-7.0, 0.0), 50.0, 4.0, 0.0, 1.0, &[stop(0.0, (1.0, 0.92, 0.75), 0.85), stop(0.3, (1.0, 0.55, 0.25), 0.5), stop(1.0, (0.9, 0.2, 0.2), 0.0)]);
                s.append_texture(&sp.cabeza, &rect(-9.0, -4.0, 18.0, 8.0));
                mancha(s, 8.0, 0.0, 10.0 * fl, (1.0, 0.75, 0.45), 0.7);
            }
        }
        s.restore();
        match mi_.clase {
            ClaseMisil::Normal => mancha(s, p.0, p.1, 30.0, col, 0.18),
            ClaseMisil::Nuclear => {
                // Halo ámbar que late, para que se le vea venir
                mancha(s, p.0, p.1, 62.0, AMBAR, 0.14 + 0.10 * (t * 9.0).sin());
                mancha(s, p.0, p.1, 40.0, col, 0.22);
            }
            ClaseMisil::Cabeza => mancha(s, p.0, p.1, 22.0, AMBAR, 0.22),
        }
    }
    // Interceptores
    for it in &m.inters {
        let p = it.pos(it.t);
        if !vis(p.0, p.1, 30.0) {
            continue;
        }
        let q = it.pos((it.t - 0.02).max(0.0));
        let ang = (p.1 - q.1).atan2(p.0 - q.0).to_degrees();
        let col = m.bases[it.de].color;
        s.save();
        s.translate(&pt(p.0, p.1));
        s.rotate(ang as f32);
        match it.capa {
            Capa::Corto => {
                s.append_radial_gradient(&rect(-36.0, -5.0, 24.0, 10.0), &pt(-13.0, 0.0), 20.0, 3.5, 0.0, 1.0, &[stop(0.0, (1.0, 1.0, 1.0), 0.95), stop(0.35, col, 0.7), stop(1.0, col, 0.0)]);
                mancha(s, -13.0, 0.0, 14.0, col, 0.45);
                if let Some(sp) = esc.sprites.get(it.de) {
                    s.append_texture(&sp.corto, &rect(-13.0, -3.0, 26.0, 6.0));
                }
            }
            Capa::Largo => {
                s.append_radial_gradient(&rect(-62.0, -8.0, 44.0, 16.0), &pt(-20.0, 0.0), 40.0, 6.0, 0.0, 1.0, &[stop(0.0, (1.0, 1.0, 1.0), 0.98), stop(0.3, col, 0.8), stop(1.0, col, 0.0)]);
                mancha(s, -20.0, 0.0, 24.0, col, 0.5);
                if let Some(sp) = esc.sprites.get(it.de) {
                    s.append_texture(&sp.largo, &rect(-20.0, -5.0, 40.0, 10.0));
                }
            }
        }
        s.restore();
    }
    // Haces láser: resplandor en la lente y en el punto que queman
    for h in &m.haces {
        let col = m.bases[h.de].color;
        let claro = (col.0 * 0.4 + 0.6, col.1 * 0.4 + 0.6, col.2 * 0.4 + 0.6);
        let pulso = 0.85 + 0.15 * (t * 70.0).sin();
        mancha(s, h.a.0, h.a.1, 16.0, claro, 0.85);
        mancha(s, h.b.0, h.b.1, 30.0 * pulso, col, 0.6);
        mancha(s, h.b.0, h.b.1, 12.0, (1.0, 1.0, 1.0), 0.95);
    }
    // Hongos nucleares
    for h in &m.hongos {
        if vis(h.x, h.y - h.r * 2.0, h.r * 9.0) {
            hongo(s, h);
        }
    }
    // Explosiones
    for e in &m.expls {
        if !vis(e.x, e.y, e.r * 3.0) {
            continue;
        }
        let k = e.t / e.dur;
        let r = e.r * (0.4 + 1.6 * (1.0 - (1.0 - k).powi(3)));
        mancha(s, e.x, e.y, r * 2.4, e.tinte, (1.0 - k) * 0.35);
        mancha(s, e.x, e.y, r, (1.0, 0.75, 0.35), (1.0 - k).powf(1.5) * 0.9);
        mancha(s, e.x, e.y, r * 0.45, (1.0, 0.98, 0.9), (1.0 - k * 1.6).max(0.0));
        // onda expansiva
        let ro = e.r * 3.2 * k + 2.0;
        s.append_radial_gradient(&rect(e.x - ro, e.y - ro, 2.0 * ro, 2.0 * ro), &pt(e.x, e.y), ro as f32, ro as f32, 0.0, 1.0, &[stop(0.0, (1.0, 0.95, 0.9), 0.0), stop(0.9, (1.0, 0.95, 0.9), 0.0), stop(0.96, (1.0, 0.95, 0.9), (1.0 - k) * 0.35), stop(1.0, (1.0, 0.95, 0.9), 0.0)]);
    }
    // Textos flotantes
    for tx in &m.textos {
        if !vis(tx.x, tx.y, 160.0) {
            continue;
        }
        let a = ((tx.dur - tx.t) / 1.8).min(tx.t * 6.0).min(1.0);
        texto(w, s, &tx.s, &format!("Ubuntu Sans Bold {}", tx.tam), tx.x, tx.y, 0.5, tx.col, a);
    }
    s.restore();
    s.pop();

    // Destello de pantalla
    if m.destello[mi] > 0.01 {
        s.append_color(&rgba((1.0, 0.85, 0.7), m.destello[mi]), &rect(0.0, 0.0, mw, mh));
    }

    // ── Marcadores ──
    for b in &m.bases {
        if b.mon != mi {
            continue;
        }
        let izquierda = b.dir > 0.0 || m.mons.len() > 1 && mi == 0;
        let solo = m.mons.len() == 1;
        let (bx, al) = if solo {
            if b.dir > 0.0 { (40.0, 0.0) } else { (mw - 40.0, 1.0) }
        } else if izquierda {
            (48.0, 0.0)
        } else {
            (mw - 48.0, 1.0)
        };
        let (_, h) = texto(w, s, &format!("BASE {}", b.nombre), "Ubuntu Sans Bold 15", bx, 36.0, al, b.color, 0.95);
        let integ = b.integridad();
        let ancho = 240.0;
        let x0 = if al > 0.5 { bx - ancho } else { bx };
        let y0 = 36.0 + h + 8.0;
        s.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(x0, y0, ancho, 6.0), 3.0));
        s.append_color(&rgba((1.0, 1.0, 1.0), 0.12), &rect(x0, y0, ancho, 6.0));
        let wv = ancho * integ;
        let xv = if al > 0.5 { x0 + ancho - wv } else { x0 };
        s.append_color(&rgba(b.color, 0.9), &rect(xv, y0, wv, 6.0));
        s.pop();
        let info = format!("{} silos · radar {}", b.silos_vivos(), if b.radar() { "activo" } else { "caído" });
        let (_, hi) = texto(w, s, &info, "Ubuntu Sans 10", bx, y0 + 14.0, al, (1.0, 1.0, 1.0), 0.55);
        // Las tres capas de la defensa: unidades en pie y una barra que se llena cuando la capa
        // está lista (recargada o, en el láser, fría). Todo cabe en el ancho de la barra de arriba.
        let yc = y0 + 14.0 + hi + 7.0;
        let hueco = 9.0;
        let wc = (ancho - 2.0 * hueco) / 3.0;
        for (i, (nombre, tipo)) in [("LARGO", Tipo::Lanzador), ("CORTO", Tipo::Bateria), ("LÁSER", Tipo::Laser)].into_iter().enumerate() {
            let (n, listo, bloqueado) = b.capa(tipo);
            let xc = x0 + i as f64 * (wc + hueco);
            let etiqueta = match n {
                0 => format!("{nombre} —"),
                1 => nombre.to_string(),
                _ => format!("{nombre} ×{n}"),
            };
            let (_, he) = texto(w, s, &etiqueta, "Ubuntu Sans Bold 8", xc, yc, 0.0, (1.0, 1.0, 1.0), if n > 0 { 0.70 } else { 0.30 });
            let yb = yc + he + 3.0;
            s.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(xc, yb, wc, 4.0), 2.0));
            s.append_color(&rgba((1.0, 1.0, 1.0), 0.12), &rect(xc, yb, wc, 4.0));
            if n > 0 {
                let (col, a) = if bloqueado {
                    ((1.0, 0.36, 0.30), 0.65 + 0.30 * (t * 9.0).sin())
                } else if listo > 0.999 {
                    (b.color, 0.90)
                } else {
                    (b.color, 0.50)
                };
                s.append_color(&rgba(col, a), &rect(xc, yb, wc * listo, 4.0));
            }
            s.pop();
        }
    }
    if mi == m.centro {
        let a = &m.bases[0];
        let b = &m.bases[1];
        let cx = mw / 2.0;
        texto(w, s, &format!("{}   {}  —  {}   {}", a.nombre, m.marcador[0], m.marcador[1], b.nombre), "Ubuntu Sans Light 18", cx, 30.0, 0.5, (1.0, 1.0, 1.0), 0.85);
        let total = m.stats[0] + m.stats[1];
        if total > 0 {
            let pct = m.stats[0] as f64 * 100.0 / total as f64;
            texto(w, s, &format!("Interceptados {} de {} ({:.0} %)", m.stats[0], total, pct), "Ubuntu Sans 10", cx, 64.0, 0.5, (1.0, 1.0, 1.0), 0.45);
        }
        if m.alerta_nuclear() && m.fin.is_none() {
            texto(w, s, "ALERTA NUCLEAR", "Ubuntu Sans Bold 12", cx, 86.0, 0.5, AMBAR, 0.60 + 0.40 * (t * 8.0).sin());
        }
        if let Some((tf, g)) = m.fin.filter(|_| esc.bloqueo.as_ref().map(|p| p.visible() < 0.01).unwrap_or(true)) {
            let a = (tf * 2.0).min(1.0) * (8.0 - tf).clamp(0.0, 1.0);
            let perd = &m.bases[1 - g];
            texto(w, s, &format!("BASE {} DESTRUIDA", perd.nombre), "Ubuntu Sans Bold 46", cx, mh * 0.36, 0.5, perd.color, a);
            texto(w, s, &format!("Gana {} · nueva ronda en {:.0} s", m.bases[g].nombre, (8.0 - tf).max(0.0).ceil()), "Ubuntu Sans Light 18", cx, mh * 0.36 + 80.0, 0.5, (1.0, 1.0, 1.0), a * 0.8);
        }
    }
    if let Some(p) = &esc.bloqueo {
        if mi == m.centro {
            bloqueo::dibujar(w, s, p, esc.decor[mi].as_ref(), mw, mh);
        }
    }
}

/// Bola de humo o de fuego más densa que una mancha: opaca en el centro y de borde suave
fn bola(s: &gtk::Snapshot, x: f64, y: f64, r: f64, c: (f64, f64, f64), a: f64) {
    if r < 0.5 || a <= 0.005 {
        return;
    }
    s.append_radial_gradient(&rect(x - r, y - r, 2.0 * r, 2.0 * r), &pt(x, y), r as f32, r as f32, 0.0, 1.0, &[stop(0.0, c, a), stop(0.62, c, a * 0.92), stop(0.86, c, a * 0.45), stop(1.0, c, 0.0)]);
}

/// Bola de fuego y hongo de una explosión nuclear: columna de humo que sube desde el cráter y
/// sombrero que se ensancha, incandescentes al principio y cada vez más oscuros.
fn hongo(s: &gtk::Snapshot, h: &Hongo) {
    let (x, y, t) = (h.x, h.y, h.t);
    let r = h.r * 1.2;
    let sube = 1.0 - (-t / 1.4).exp();
    let calor = (-t / 3.2).exp();
    let fin = ((h.dur - t) / 3.5).clamp(0.0, 1.0);
    // El humo empieza encendido y acaba pardo y oscuro
    let humo = (0.30 + 0.42 * calor, 0.22 + 0.16 * calor, 0.25 - 0.05 * calor);
    let sombra = (humo.0 * 0.62, humo.1 * 0.62, humo.2 * 0.70);
    let brasa = (1.0, 0.40 + 0.40 * calor, 0.10 + 0.50 * calor * calor);
    let pie = y - r * 0.15;
    // Destello inicial
    if t < 0.9 {
        let k = 1.0 - t / 0.9;
        mancha(s, x, y - r * 0.6, r * (4.0 + 7.0 * t), (1.0, 0.97, 0.90), k * 0.95);
    }
    // Onda expansiva a ras de suelo
    if t < 1.6 {
        let k = t / 1.6;
        let ro = r * 8.0 * k + 4.0;
        s.append_radial_gradient(&rect(x - ro, y - ro, 2.0 * ro, 2.0 * ro), &pt(x, y), ro as f32, ro as f32, 0.0, 1.0, &[stop(0.0, (1.0, 0.95, 0.9), 0.0), stop(0.88, (1.0, 0.95, 0.9), 0.0), stop(0.95, (1.0, 0.95, 0.9), (1.0 - k) * 0.45), stop(1.0, (1.0, 0.95, 0.9), 0.0)]);
    }
    // Resplandor que lo ilumina todo alrededor
    mancha(s, x, y - r * 1.5, r * (4.0 + 2.0 * sube), (1.0, 0.5, 0.2), 0.34 * calor * fin);
    // Faldón de polvo a ras de suelo
    for lado in [-1.0, 1.0] {
        for i in 1..=3 {
            let d = r * (0.35 + 0.70 * i as f64 * sube);
            bola(s, x + lado * d, pie + r * 0.05, r * (0.72 - 0.12 * i as f64), sombra, 0.80 * fin);
        }
    }
    // Columna, más estrecha por el medio
    let yt = y - r * (0.9 + 3.0 * sube);
    let n = 9;
    for i in 0..n {
        let k = i as f64 / (n - 1) as f64;
        let yy = pie + (yt - pie) * k;
        let rr = r * (0.52 - 0.20 * (k * std::f64::consts::PI).sin());
        let dx = (t * 0.9 + k * 5.0).sin() * r * 0.05;
        bola(s, x + dx, yy, rr, sombra, 0.92 * fin);
        mancha(s, x + dx, yy, rr * 0.75, brasa, 0.80 * calor * fin);
    }
    // Sombrero: bolas de humo que se abren hacia los lados, con el rodete oscuro debajo
    let rc = r * (0.75 + 0.80 * sube);
    for (dx, dy, k) in [(-0.95, 0.34, 0.46), (0.95, 0.34, 0.46), (-0.50, 0.40, 0.42), (0.50, 0.40, 0.42)] {
        bola(s, x + dx * rc, yt + dy * rc, rc * k, sombra, 0.95 * fin);
    }
    for (dx, dy, k) in [(-0.82, 0.08, 0.62), (0.82, 0.08, 0.62), (-0.42, -0.10, 0.80), (0.42, -0.10, 0.80), (0.0, -0.22, 0.92)] {
        bola(s, x + dx * rc, yt + dy * rc, rc * k, humo, 0.96 * fin);
    }
    // Bola de fuego dentro del sombrero
    mancha(s, x, yt, rc * 1.15, brasa, 0.95 * calor * fin);
    mancha(s, x, yt - rc * 0.05, rc * 0.60, (1.0, 0.96, 0.82), (calor * calor * 1.3).min(1.0) * fin);
    // Cuando se enfría queda iluminado desde abajo por los incendios
    mancha(s, x, yt + rc * 0.40, rc * 0.8, (0.95, 0.38, 0.16), 0.30 * fin * (1.0 - calor));
}

const AMBAR: (f64, f64, f64) = (1.0, 0.82, 0.30);

/// Modo de prueba (variable MISILES_PRUEBA): pares separados por «;».
///   ventana=ANCHOxALTO  tamaño de la ventana, que muestra el mundo completo
///   mons=N              monitores simulados, lado a lado dentro de la ventana
///   t=SEGUNDOS          tiempo que se simula antes de mostrar nada
///   semilla=N           semilla fija
///   nuclear             el siguiente lanzamiento de cada base es nuclear
///   pausa               la simulación se queda congelada tras avanzar «t»
/// Ancho mínimo de cada monitor simulado en el modo de prueba
const ANCHO_MIN_PRUEBA: f64 = 160.0;

#[derive(Debug, PartialEq)]
struct Prueba {
    ancho: f64,
    alto: f64,
    mons: usize,
    t: f64,
    semilla: Option<u64>,
    nuclear: bool,
    pausa: bool,
}

impl Prueba {
    fn leer(txt: &str) -> Prueba {
        let mut p = Prueba { ancho: 1600.0, alto: 600.0, mons: 3, t: 0.0, semilla: None, nuclear: false, pausa: false };
        for par in txt.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (clave, valor) = par.split_once('=').map(|(c, v)| (c.trim(), v.trim())).unwrap_or((par, ""));
            match clave {
                "ventana" => {
                    if let Some((a, b)) = valor.split_once(['x', 'X']) {
                        if let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                            if a.is_finite() && b.is_finite() {
                                p.ancho = a.clamp(320.0, 16000.0);
                                p.alto = b.clamp(240.0, 4320.0);
                            }
                        }
                    }
                }
                "mons" => p.mons = valor.parse().unwrap_or(p.mons).clamp(1, 8),
                "t" => p.t = valor.parse::<f64>().ok().filter(|t| t.is_finite()).unwrap_or(0.0).clamp(0.0, 7200.0),
                "semilla" => p.semilla = valor.parse().ok(),
                "nuclear" => p.nuclear = true,
                "pausa" => p.pausa = true,
                _ => eprintln!("misiles: opción de prueba desconocida: «{par}»"),
            }
        }
        // Cada monitor simulado necesita un ancho mínimo para que quepa una base
        p.mons = p.mons.min((p.ancho / ANCHO_MIN_PRUEBA) as usize).max(1);
        p
    }

    /// Monitores simulados, lado a lado
    fn monitores(&self) -> Vec<(f64, f64, f64, f64)> {
        let w = (self.ancho / self.mons as f64).floor();
        (0..self.mons).map(|i| (i as f64 * w, 0.0, w, self.alto)).collect()
    }
}

fn semilla_del_reloj() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7)
}

/// Ventana normal (ni capa, ni exclusiva, ni bloqueo) con todas las pantallas simuladas
/// una al lado de otra. No se cierra con el ratón ni con el teclado.
fn montar_prueba(app: &gtk::Application, pr: &Prueba, vistas: &Rc<RefCell<Vec<Vista>>>) -> Rc<RefCell<Escena>> {
    let rects = pr.monitores();
    let mut mundo = Mundo::new(rects.clone(), pr.semilla.unwrap_or_else(semilla_del_reloj));
    if pr.nuclear {
        mundo.forzar_nuclear();
    }
    for _ in 0..(pr.t * 60.0).round() as usize {
        mundo.paso(1.0 / 60.0);
    }
    let escena = Rc::new(RefCell::new(Escena { mundo, texturas: vec![], decor: vec![], sprites: vec![], inicio: Instant::now(), bloqueo: None }));
    let win = gtk::ApplicationWindow::new(app);
    win.set_title(Some("Misiles (prueba)"));
    win.set_decorated(false);
    win.set_default_size(pr.ancho as i32, pr.alto as i32);
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (i, r) in rects.iter().enumerate() {
        let v: Vista = glib::Object::new();
        v.set_size_request(r.2 as i32, r.3 as i32);
        v.set_overflow(gtk::Overflow::Hidden);
        v.imp().mon.set(i);
        let _ = v.imp().escena.set(escena.clone());
        caja.append(&v);
        vistas.borrow_mut().push(v);
    }
    win.set_child(Some(&caja));
    win.present();
    escena
}

/// Bucle: simular y redibujar todas las pantallas. `latido` recibe la hora de cada vuelta
/// (para el vigilante del bloqueo).
fn bucle(escena: Rc<RefCell<Escena>>, vistas: Rc<RefCell<Vec<Vista>>>, pausa: bool, latido: Option<(Instant, Arc<AtomicU64>)>) {
    let mut ultimo = Instant::now();
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let ahora = Instant::now();
        if let Some((t0, l)) = &latido {
            l.store((ahora - *t0).as_millis() as u64, Ordering::Relaxed);
        }
        let dt = (ahora - ultimo).as_secs_f64().min(0.05);
        ultimo = ahora;
        if !pausa {
            escena.borrow_mut().mundo.paso(dt);
        }
        for v in vistas.borrow().iter() {
            v.queue_draw();
        }
        glib::ControlFlow::Continue
    });
}

/// Pantallas válidas de izquierda a derecha (el mismo orden que usa el mundo)
fn pantallas(disp: &gdk::Display) -> Vec<gdk::Monitor> {
    let mut v: Vec<gdk::Monitor> = disp.monitors().iter::<gdk::Monitor>().filter_map(|m| m.ok()).filter(|m| m.is_valid()).collect();
    v.sort_by_key(|m| m.geometry().x());
    v
}

fn rectangulos(mons: &[gdk::Monitor]) -> Vec<(f64, f64, f64, f64)> {
    mons.iter()
        .map(|m| {
            let g = m.geometry();
            (g.x() as f64, g.y() as f64, g.width() as f64, g.height() as f64)
        })
        .collect()
}

/// Capa del protector en una pantalla: se cierra con cualquier tecla, clic o movimiento
fn capa(app: &gtk::Application, escena: &Rc<RefCell<Escena>>, vistas: &Rc<RefCell<Vec<Vista>>>, mon: &gdk::Monitor) {
    let win = gtk::ApplicationWindow::new(app);
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("misiles"));
    win.set_monitor(Some(mon));
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        win.set_anchor(e, true);
    }
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::None);
    win.set_cursor_from_name(Some("none"));
    let v: Vista = glib::Object::new();
    v.set_hexpand(true);
    v.set_vexpand(true);
    v.imp().monitor.replace(Some(mon.clone()));
    v.imp().mon.set(usize::MAX);
    let _ = v.imp().escena.set(escena.clone());
    win.set_child(Some(&v));

    let salir = {
        let app = app.clone();
        let esc = escena.clone();
        move || {
            if esc.borrow().inicio.elapsed() > Duration::from_millis(900) {
                app.quit();
            }
        }
    };
    let k = gtk::EventControllerKey::new();
    let f = salir.clone();
    k.connect_key_pressed(move |_, _, _, _| {
        f();
        glib::Propagation::Stop
    });
    win.add_controller(k);
    let c = gtk::GestureClick::new();
    let f = salir.clone();
    c.connect_pressed(move |_, _, _, _| f());
    win.add_controller(c);
    let mv = gtk::EventControllerMotion::new();
    let primera: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let f = salir.clone();
    mv.connect_motion(move |_, x, y| match primera.get() {
        None => primera.set(Some((x, y))),
        Some((x0, y0)) if (x - x0).hypot(y - y0) > 12.0 => f(),
        _ => {}
    });
    win.add_controller(mv);
    win.present();
    vistas.borrow_mut().push(v);
}

/// Rehace el mundo cuando cambian las pantallas: con una pantalla menos, la batalla se
/// recoloca en las que quedan; al volver, se extiende otra vez. En el protector además se
/// abren y cierran las capas; en el bloqueo las ventanas las pide el propio bloqueo.
#[derive(Clone)]
pub struct Reajuste {
    app: gtk::Application,
    escena: Rc<RefCell<Escena>>,
    vistas: Rc<RefCell<Vec<Vista>>>,
    bloqueo: bool,
    pendiente: Rc<Cell<Option<glib::SourceId>>>,
}

impl Reajuste {
    fn new(app: &gtk::Application, escena: &Rc<RefCell<Escena>>, vistas: &Rc<RefCell<Vec<Vista>>>, bloqueo: bool) -> Reajuste {
        Reajuste { app: app.clone(), escena: escena.clone(), vistas: vistas.clone(), bloqueo, pendiente: Rc::new(Cell::new(None)) }
    }

    fn vigilar(&self, disp: &gdk::Display) {
        let lista = disp.monitors();
        for m in lista.iter::<gdk::Monitor>().filter_map(|m| m.ok()) {
            self.vigilar_pantalla(&m);
        }
        let r = self.clone();
        lista.connect_items_changed(move |l, pos, _, añadidas| {
            for i in pos..pos + añadidas {
                if let Some(m) = l.item(i).and_downcast::<gdk::Monitor>() {
                    r.vigilar_pantalla(&m);
                }
            }
            r.pedir();
        });
    }

    fn vigilar_pantalla(&self, m: &gdk::Monitor) {
        let r = self.clone();
        m.connect_geometry_notify(move |_| r.pedir());
        let r = self.clone();
        m.connect_invalidate(move |_| r.pedir());
    }

    /// Los cambios llegan en ráfagas (quitar, añadir, cambiar medidas): se espera a que
    /// paren para rehacer el mundo una sola vez.
    pub fn pedir(&self) {
        if let Some(id) = self.pendiente.take() {
            id.remove();
        }
        let r = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(500), move || {
            r.pendiente.set(None);
            r.aplicar();
        });
        self.pendiente.set(Some(id));
    }

    fn aplicar(&self) {
        let Some(disp) = gdk::Display::default() else { return };
        let mons = pantallas(&disp);
        // Vistas de pantallas que ya no están: fuera (en el protector, también su capa)
        let quitadas: Vec<Vista> = {
            let mut vs = self.vistas.borrow_mut();
            let (fuera, dentro): (Vec<Vista>, Vec<Vista>) =
                vs.drain(..).partition(|v| !v.imp().monitor.borrow().as_ref().is_some_and(|m| mons.contains(m)));
            *vs = dentro;
            fuera
        };
        if !self.bloqueo {
            for v in quitadas {
                if let Some(w) = v.root().and_downcast::<gtk::Window>() {
                    w.destroy();
                }
            }
            // Capas para las pantallas nuevas
            let nuevas: Vec<gdk::Monitor> = mons
                .iter()
                .filter(|m| !self.vistas.borrow().iter().any(|v| v.imp().monitor.borrow().as_ref() == Some(m)))
                .cloned()
                .collect();
            for m in &nuevas {
                capa(&self.app, &self.escena, &self.vistas, m);
            }
        }
        if mons.is_empty() {
            return;
        }
        let rects = rectangulos(&mons);
        {
            let mut e = self.escena.borrow_mut();
            let mut ordenados = rects.clone();
            ordenados.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            if e.mundo.mons != ordenados {
                e.mundo = Mundo::new(rects, semilla_del_reloj());
                e.texturas.clear();
                e.decor.clear();
                e.sprites.clear();
            }
        }
        for v in self.vistas.borrow().iter() {
            let i = v.imp().monitor.borrow().as_ref().and_then(|m| mons.iter().position(|x| x == m));
            v.imp().mon.set(i.unwrap_or(usize::MAX));
            v.queue_draw();
        }
        if !self.bloqueo {
            self.teclado();
        }
    }

    /// El teclado lo recibe solo la capa de la pantalla de más a la izquierda
    fn teclado(&self) {
        let disp = gdk::Display::default();
        let primera = disp.as_ref().and_then(|d| pantallas(d).into_iter().next());
        for v in self.vistas.borrow().iter() {
            let es = v.imp().monitor.borrow().as_ref() == primera.as_ref();
            if let Some(w) = v.root().and_downcast::<gtk::Window>() {
                w.set_keyboard_mode(if es { KeyboardMode::Exclusive } else { KeyboardMode::None });
            }
            if v.imp().mon.get() == usize::MAX {
                let i = v.imp().monitor.borrow().as_ref().and_then(|m| disp.as_ref().map(pantallas).and_then(|l| l.iter().position(|x| x == m)));
                v.imp().mon.set(i.unwrap_or(usize::MAX));
            }
        }
    }
}

/// Modo de funcionamiento según cómo se ha llamado al programa y la variable MISILES_PRUEBA:
/// (bloqueo, modo de prueba). El bloqueo manda: si se pide bloquear, la variable se ignora,
/// para que nunca pueda dejar la sesión abierta. Vacía cuenta como no definida.
fn modo(args: &[String], variable: Option<&str>) -> (bool, Option<Prueba>) {
    let bloqueo = args.first().is_some_and(|exe| exe.ends_with("misiles-bloqueo")) || args.iter().any(|a| a == "--bloquear");
    let prueba = if bloqueo { None } else { variable.filter(|v| !v.trim().is_empty()).map(Prueba::leer) };
    (bloqueo, prueba)
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (modo_bloqueo, prueba) = modo(&args, std::env::var("MISILES_PRUEBA").ok().as_deref());
    let id = if prueba.is_some() {
        "es.rsalas.misiles.prueba"
    } else if modo_bloqueo {
        "es.rsalas.misiles.bloqueo"
    } else {
        "es.rsalas.misiles"
    };
    let app = gtk::Application::builder().application_id(id).build();
    app.connect_activate(move |app| {
        if !app.windows().is_empty() {
            return;
        }
        if let Some(pr) = &prueba {
            let vistas: Rc<RefCell<Vec<Vista>>> = Rc::new(RefCell::new(vec![]));
            let escena = montar_prueba(app, pr, &vistas);
            bucle(escena, vistas, pr.pausa, None);
            return;
        }
        let disp = gdk::Display::default().unwrap();
        let mons = pantallas(&disp);
        let mundo = Mundo::new(rectangulos(&mons), semilla_del_reloj());
        let escena = Rc::new(RefCell::new(Escena { mundo, texturas: vec![], decor: vec![], sprites: vec![], inicio: Instant::now(), bloqueo: modo_bloqueo.then(bloqueo::Panel::nuevo) }));
        let vistas: Rc<RefCell<Vec<Vista>>> = Rc::new(RefCell::new(vec![]));

        // Al conectar, quitar o cambiar una pantalla se rehace el mundo a la nueva medida
        let reajuste = Reajuste::new(app, &escena, &vistas, modo_bloqueo);
        reajuste.vigilar(&disp);

        let latido = if modo_bloqueo {
            bloqueo::montar(app, &escena, &vistas, &reajuste);
            Some(bloqueo::vigilante())
        } else {
            for m in &mons {
                capa(app, &escena, &vistas, m);
            }
            reajuste.teclado();
            None
        };
        bucle(escena, vistas, false, latido);
    });
    app.run_with_args::<&str>(&[])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn opciones_del_modo_de_prueba() {
        let p = Prueba::leer("ventana=1700x620; mons=3;t=12.5;semilla=42;nuclear");
        assert_eq!(p, Prueba { ancho: 1700.0, alto: 620.0, mons: 3, t: 12.5, semilla: Some(42), nuclear: true, pausa: false });
        let mons = p.monitores();
        assert_eq!(mons.len(), 3);
        assert_eq!(mons[2], (1132.0, 0.0, 566.0, 620.0));
        // Valores absurdos o ausentes: se queda con algo razonable
        let p = Prueba::leer("mons=0;t=-3;pausa;ventana=abc");
        assert_eq!(p, Prueba { ancho: 1600.0, alto: 600.0, mons: 1, t: 0.0, semilla: None, nuclear: false, pausa: true });
        assert_eq!(Prueba::leer("").mons, 3);
        let p = Prueba::leer("ventana=nanxinf;mons=2");
        assert_eq!((p.ancho, p.alto), (1600.0, 600.0));
    }

    #[test]
    fn el_modo_de_prueba_no_admite_monitores_diminutos() {
        // Combinaciones que antes hacían fallar la construcción de las bases
        for (txt, mons) in [("ventana=320x240;mons=4", 2), ("ventana=640x480;mons=8", 4), ("ventana=800x600;mons=8", 5), ("ventana=1700x620;mons=5", 5), ("mons=8;ventana=320x240", 2)] {
            let p = Prueba::leer(txt);
            assert_eq!(p.mons, mons, "{txt}");
            let rects = p.monitores();
            assert!(rects.iter().all(|r| r.2 >= ANCHO_MIN_PRUEBA));
            let mut m = Mundo::new(rects, 1);
            for _ in 0..600 {
                m.paso(1.0 / 60.0);
            }
        }
    }

    #[test]
    fn el_modo_de_prueba_nunca_anula_el_bloqueo() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        let var = Some("ventana=1700x620;mons=3");
        // Si se pide bloquear, se bloquea: la variable se ignora
        assert_eq!(modo(&args(&["/usr/bin/misiles-bloqueo"]), var), (true, None));
        assert_eq!(modo(&args(&["misiles", "--bloquear"]), var), (true, None));
        assert_eq!(modo(&args(&["misiles-bloqueo"]), Some("")), (true, None));
        assert_eq!(modo(&args(&["misiles-bloqueo"]), None), (true, None));
        // Solo el protector admite el modo de prueba
        let (bloqueo, prueba) = modo(&args(&["misiles"]), var);
        assert!(!bloqueo && prueba.is_some_and(|p| p.mons == 3));
        // Variable vacía o ausente: el protector de siempre
        assert_eq!(modo(&args(&["misiles"]), Some("  ")), (false, None));
        assert_eq!(modo(&args(&["misiles"]), None), (false, None));
        assert_eq!(modo(&[], None), (false, None));
    }
}
