//! Protector de pantalla «misiles»: una ventana superpuesta por pantalla que dibuja su trozo
//! de un mundo compartido. Se cierra al pulsar una tecla, hacer clic o mover el ratón.
mod bloqueo;
mod decorado;
mod mundo;
mod pam;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use mundo::{Clase, Mundo, C, FILAS};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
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
    pub sprites: Vec<Option<(gdk::Texture, gdk::Texture)>>,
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
                dibujar(&self.obj(), &mut e.borrow_mut(), self.mon.get(), s);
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
        esc.sprites = esc.mundo.bases.iter().map(|b| Some((decorado::misil(b.color, 2), decorado::interceptor(b.color, 2)))).collect();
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
        s.append_texture(d, &rect(ox * 0.3 - 4.0, oy * 0.3 - 4.0, mw + 8.0, mh + 8.0));
    }
    s.translate(&pt(-mx + ox, -my + oy));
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
            if e.tipo == mundo::Tipo::Radar {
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
        if !vis(p.0, p.1, 40.0) {
            continue;
        }
        let v = mi_.vel(mi_.t);
        let ang = v.1.atan2(v.0).to_degrees();
        let col = m.bases[mi_.de].color;
        let fl = 0.8 + 0.2 * (t * 40.0 + mi_.id as f64).sin();
        s.save();
        s.translate(&pt(p.0, p.1));
        s.rotate(ang as f32);
        let llama = 30.0 * fl;
        s.append_radial_gradient(&rect(-20.0 - llama, -8.0, llama + 4.0, 16.0), &pt(-20.0, 0.0), llama as f32, 5.0, 0.0, 1.0, &[stop(0.0, (1.0, 0.95, 0.75), 0.95), stop(0.3, (1.0, 0.6, 0.2), 0.7), stop(1.0, (0.9, 0.25, 0.1), 0.0)]);
        mancha(s, -20.0, 0.0, 22.0 * fl, (1.0, 0.55, 0.2), 0.35);
        if let Some(Some((tex, _))) = esc.sprites.get(mi_.de) {
            s.append_texture(tex, &rect(-20.0, -6.0, 40.0, 12.0));
        }
        s.restore();
        mancha(s, p.0, p.1, 30.0, col, 0.18);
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
        s.append_radial_gradient(&rect(-36.0, -5.0, 24.0, 10.0), &pt(-13.0, 0.0), 20.0, 3.5, 0.0, 1.0, &[stop(0.0, (1.0, 1.0, 1.0), 0.95), stop(0.35, col, 0.7), stop(1.0, col, 0.0)]);
        mancha(s, -13.0, 0.0, 14.0, col, 0.45);
        if let Some(Some((_, tex))) = esc.sprites.get(it.de) {
            s.append_texture(tex, &rect(-13.0, -3.0, 26.0, 6.0));
        }
        s.restore();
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
        if !vis(tx.x, tx.y, 80.0) {
            continue;
        }
        let a = (1.0 - tx.t / 1.8).min(tx.t * 6.0).min(1.0);
        texto(w, s, &tx.s, "Ubuntu Sans Bold 11", tx.x, tx.y, 0.5, tx.col, a);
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
        let silos = b.silos_vivos();
        let defensa = b.estructuras.iter().filter(|e| e.tipo == mundo::Tipo::Bateria && e.viva()).count();
        let radar = b.estructuras.iter().any(|e| e.tipo == mundo::Tipo::Radar && e.viva());
        let info = format!("{} silos · {} baterías · radar {}", silos, defensa, if radar { "activo" } else { "caído" });
        texto(w, s, &info, "Ubuntu Sans 10", bx, y0 + 14.0, al, (1.0, 1.0, 1.0), 0.55);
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

fn main() -> glib::ExitCode {
    let exe = std::env::args().next().unwrap_or_default();
    let modo_bloqueo = exe.ends_with("misiles-bloqueo") || std::env::args().any(|a| a == "--bloquear");
    let id = if modo_bloqueo { "es.rsalas.misiles.bloqueo" } else { "es.rsalas.misiles" };
    let app = gtk::Application::builder().application_id(id).build();
    app.connect_activate(move |app| {
        if !app.windows().is_empty() {
            return;
        }
        let disp = gdk::Display::default().unwrap();
        let mons: Vec<gdk::Monitor> = disp.monitors().iter::<gdk::Monitor>().filter_map(|m| m.ok()).collect();
        let rects: Vec<(f64, f64, f64, f64)> = mons
            .iter()
            .map(|m| {
                let g = m.geometry();
                (g.x() as f64, g.y() as f64, g.width() as f64, g.height() as f64)
            })
            .collect();
        let semilla = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        let mundo = Mundo::new(rects.clone(), semilla);
        let escena = Rc::new(RefCell::new(Escena { mundo, texturas: vec![], decor: vec![], sprites: vec![], inicio: Instant::now(), bloqueo: modo_bloqueo.then(bloqueo::Panel::nuevo) }));

        let vistas: Rc<RefCell<Vec<Vista>>> = Rc::new(RefCell::new(vec![]));
        let mut orden: Vec<usize> = (0..mons.len()).collect();
        orden.sort_by(|&a, &b| rects[a].0.partial_cmp(&rects[b].0).unwrap());
        if modo_bloqueo {
            bloqueo::montar(app, &escena, &mons, &orden, &vistas);
        }
        for (i_ord, &i) in orden.iter().enumerate().filter(|_| !modo_bloqueo) {
            let win = gtk::ApplicationWindow::new(app);
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace(Some("misiles"));
            win.set_monitor(Some(&mons[i]));
            for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
                win.set_anchor(e, true);
            }
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(if i_ord == 0 { KeyboardMode::Exclusive } else { KeyboardMode::None });
            win.set_cursor_from_name(Some("none"));
            let v: Vista = glib::Object::new();
            v.set_hexpand(true);
            v.set_vexpand(true);
            v.imp().mon.set(i_ord);
            let _ = v.imp().escena.set(escena.clone());
            win.set_child(Some(&v));

            // Salir con cualquier tecla, clic o movimiento del ratón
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

        // Bucle: simular y redibujar todas las pantallas
        let mut ultimo = Instant::now();
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let ahora = Instant::now();
            let dt = (ahora - ultimo).as_secs_f64().min(0.05);
            ultimo = ahora;
            escena.borrow_mut().mundo.paso(dt);
            for v in vistas.borrow().iter() {
                v.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    });
    app.run_with_args::<&str>(&[])
}
