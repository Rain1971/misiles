//! Pantalla de bloqueo: la batalla sigue de fondo y en la pantalla central aparece un reloj
//! y una tarjeta de cristal para escribir la contraseña.
use super::*;

pub enum Fase {
    Escribiendo,
    Comprobando,
    Error(Instant),
    Abierto,
}

pub struct Panel {
    pub clave: String,
    pub actividad: Instant,
    pub fase: Fase,
    pub usuario: String,
    pub nombre: String,
}

impl Panel {
    pub fn nuevo() -> Panel {
        let usuario = glib::user_name().to_string_lossy().to_string();
        let real = glib::real_name().to_string_lossy().to_string();
        let nombre = if real.is_empty() || real == "Unknown" { usuario.clone() } else { real.split(',').next().unwrap_or(&real).to_string() };
        Panel { clave: String::new(), actividad: Instant::now() - Duration::from_secs(60), fase: Fase::Escribiendo, usuario, nombre }
    }

    /// Opacidad de la tarjeta: visible mientras se usa, se oculta tras 12 s sin tocar nada
    pub fn visible(&self) -> f64 {
        if !self.clave.is_empty() || matches!(self.fase, Fase::Comprobando | Fase::Error(_) | Fase::Abierto) {
            return 1.0;
        }
        let t = self.actividad.elapsed().as_secs_f64();
        let entrada = (t / 0.25).min(1.0);
        entrada * ((12.0 - t) / 0.8).clamp(0.0, 1.0)
    }

    pub fn despertar(&mut self) {
        if self.actividad.elapsed().as_secs_f64() > 12.0 {
            self.actividad = Instant::now();
        } else {
            self.actividad = Instant::now() - Duration::from_millis(260);
        }
    }

    /// Procesa una tecla; devuelve la contraseña cuando se pulsa Intro
    pub fn tecla(&mut self, k: gdk::Key) -> Option<String> {
        self.despertar();
        match self.fase {
            Fase::Comprobando | Fase::Abierto => return None,
            Fase::Error(_) => self.fase = Fase::Escribiendo,
            Fase::Escribiendo => {}
        }
        match k {
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if !self.clave.is_empty() {
                    self.fase = Fase::Comprobando;
                    return Some(std::mem::take(&mut self.clave));
                }
            }
            gdk::Key::BackSpace => {
                self.clave.pop();
            }
            gdk::Key::Escape => self.borrar(),
            _ => {
                if let Some(c) = k.to_unicode().filter(|c| !c.is_control()) {
                    if self.clave.len() < 512 {
                        self.clave.push(c);
                    }
                }
            }
        }
        None
    }

    fn borrar(&mut self) {
        let mut b = std::mem::take(&mut self.clave).into_bytes();
        b.fill(0);
    }
}

fn tarjeta_cristal(s: &gtk::Snapshot, fondo: Option<&gdk::Texture>, mw: f64, mh: f64, r: graphene::Rect, radio: f32) {
    let forma = gsk::RoundedRect::from_rect(r, radio);
    s.append_outset_shadow(&forma, &gdk::RGBA::new(0.0, 0.0, 0.02, 0.55), 0.0, 14.0, 0.0, 40.0);
    s.push_rounded_clip(&forma);
    if let Some(f) = fondo {
        s.push_blur(26.0);
        s.append_texture(f, &rect(0.0, 0.0, mw, mh));
        s.pop();
    }
    s.append_color(&gdk::RGBA::new(0.10, 0.09, 0.18, 0.42), &r);
    s.append_linear_gradient(
        &r,
        &pt(r.x() as f64, r.y() as f64),
        &pt(r.x() as f64, (r.y() + r.height()) as f64),
        &[
            gsk::ColorStop::new(0.0, gdk::RGBA::new(1.0, 1.0, 1.0, 0.16)),
            gsk::ColorStop::new(0.45, gdk::RGBA::new(1.0, 1.0, 1.0, 0.04)),
            gsk::ColorStop::new(1.0, gdk::RGBA::new(1.0, 1.0, 1.0, 0.0)),
        ],
    );
    s.pop();
    s.append_border(&forma, &[1.0; 4], &[gdk::RGBA::new(1.0, 1.0, 1.0, 0.22); 4]);
}

pub fn dibujar(w: &Vista, s: &gtk::Snapshot, p: &Panel, fondo: Option<&gdk::Texture>, mw: f64, mh: f64) {
    let ahora = glib::DateTime::now_local().ok();
    let hora = ahora.as_ref().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
    let fecha = ahora.as_ref().and_then(|d| d.format("%A, %-d de %B").ok()).map(|s| s.to_string()).unwrap_or_default();
    let cx = mw / 2.0;

    // Reloj grande con sombra suave
    let yh = mh * 0.15;
    texto(w, s, &hora, "Ubuntu Sans Thin 112", cx, yh + 3.0, 0.5, (0.0, 0.0, 0.05), 0.45);
    let (_, alto) = texto(w, s, &hora, "Ubuntu Sans Thin 112", cx, yh, 0.5, (1.0, 1.0, 1.0), 0.95);
    texto(w, s, &fecha, "Ubuntu Sans Light 22", cx, yh + alto - 6.0, 0.5, (1.0, 1.0, 1.0), 0.80);

    let vis = p.visible();
    if vis <= 0.01 {
        let a = 0.35 + 0.15 * (p.actividad.elapsed().as_secs_f64() * 1.6).sin();
        texto(w, s, "Escribe tu contraseña para desbloquear", "Ubuntu Sans 12", cx, mh - 70.0, 0.5, (1.0, 1.0, 1.0), a);
        return;
    }

    // Sacudida al fallar
    let mut dx = 0.0;
    if let Fase::Error(t) = p.fase {
        let t = t.elapsed().as_secs_f64();
        if t < 0.55 {
            dx = (t * 55.0).sin() * 14.0 * (1.0 - t / 0.55);
        }
    }
    let (tw, th) = (400.0, 236.0);
    let x0 = cx - tw / 2.0 + dx;
    let y0 = mh * 0.50 - th / 2.0 + (1.0 - vis) * 18.0;
    s.push_opacity(vis);
    tarjeta_cristal(s, fondo, mw, mh, rect(x0, y0, tw, th), 28.0);

    // Avatar con la inicial
    let (ax, ay, ar) = (x0 + tw / 2.0, y0 + 50.0, 30.0);
    let circulo = gsk::RoundedRect::from_rect(rect(ax - ar, ay - ar, 2.0 * ar, 2.0 * ar), ar as f32);
    s.append_outset_shadow(&circulo, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.35), 0.0, 4.0, 0.0, 12.0);
    s.push_rounded_clip(&circulo);
    s.append_linear_gradient(
        &rect(ax - ar, ay - ar, 2.0 * ar, 2.0 * ar),
        &pt(ax - ar, ay - ar),
        &pt(ax + ar, ay + ar),
        &[stop(0.0, (0.80, 0.65, 0.97), 1.0), stop(1.0, (0.35, 0.55, 0.98), 1.0)],
    );
    s.pop();
    s.append_border(&circulo, &[1.5; 4], &[gdk::RGBA::new(1.0, 1.0, 1.0, 0.45); 4]);
    let inicial: String = p.nombre.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    texto(w, s, &inicial, "Ubuntu Sans Bold 24", ax, ay - 17.0, 0.5, (1.0, 1.0, 1.0), 0.97);
    texto(w, s, &p.nombre, "Ubuntu Sans Medium 15", ax, ay + ar + 10.0, 0.5, (1.0, 1.0, 1.0), 0.92);

    // Campo de contraseña
    let (fw, fh) = (300.0, 42.0);
    let (fx, fy) = (x0 + (tw - fw) / 2.0, y0 + 136.0);
    let campo = gsk::RoundedRect::from_rect(rect(fx, fy, fw, fh), (fh / 2.0) as f32);
    let error = matches!(p.fase, Fase::Error(_));
    s.push_rounded_clip(&campo);
    s.append_color(&gdk::RGBA::new(1.0, 1.0, 1.0, 0.08), &rect(fx, fy, fw, fh));
    s.pop();
    let borde = if error { rgba((1.0, 0.38, 0.38), 0.85) } else if !p.clave.is_empty() { rgba((0.80, 0.65, 0.97), 0.75) } else { rgba((1.0, 1.0, 1.0), 0.18) };
    s.append_border(&campo, &[1.2; 4], &[borde; 4]);
    let n = p.clave.chars().count();
    match p.fase {
        Fase::Comprobando | Fase::Abierto => {
            let t = p.actividad.elapsed().as_secs_f64();
            for i in 0..3 {
                let a = 0.3 + 0.7 * ((t * 5.0 - i as f64 * 0.7).sin() * 0.5 + 0.5);
                mancha(s, fx + fw / 2.0 + (i as f64 - 1.0) * 16.0, fy + fh / 2.0, 6.0, (1.0, 1.0, 1.0), a);
            }
        }
        _ if n == 0 => {
            texto(w, s, "Contraseña", "Ubuntu Sans 12", fx + fw / 2.0, fy + 11.0, 0.5, (1.0, 1.0, 1.0), 0.40);
        }
        _ => {
            let visibles = n.min(18);
            let paso = 15.0;
            let x = fx + fw / 2.0 - (visibles as f64 - 1.0) * paso / 2.0;
            for i in 0..visibles {
                let pc = gsk::RoundedRect::from_rect(rect(x + i as f64 * paso - 4.5, fy + fh / 2.0 - 4.5, 9.0, 9.0), 4.5);
                s.push_rounded_clip(&pc);
                s.append_color(&gdk::RGBA::new(1.0, 1.0, 1.0, 0.92), &rect(x + i as f64 * paso - 4.5, fy + fh / 2.0 - 4.5, 9.0, 9.0));
                s.pop();
            }
        }
    }
    let (msg, col, a) = match p.fase {
        Fase::Error(_) => ("Contraseña incorrecta", (1.0, 0.55, 0.55), 0.95),
        Fase::Comprobando => ("Comprobando…", (1.0, 1.0, 1.0), 0.55),
        Fase::Abierto => ("Desbloqueando…", (1.0, 1.0, 1.0), 0.55),
        Fase::Escribiendo => ("Intro para desbloquear", (1.0, 1.0, 1.0), 0.42),
    };
    texto(w, s, msg, "Ubuntu Sans 10", x0 + tw / 2.0, fy + fh + 12.0, 0.5, col, a);
    s.pop();
}

/// Vigilante del bloqueo: si el bucle principal deja de latir (programa colgado), el
/// proceso se aborta. La sesión sigue bloqueada (así funciona ext-session-lock) y
/// `bloquear.sh` lanza hyprlock, que retoma el bloqueo; nunca se queda uno sin poder entrar.
pub fn vigilante() -> (Instant, Arc<AtomicU64>) {
    const LIMITE_MS: u64 = 20_000;
    let t0 = Instant::now();
    let latido = Arc::new(AtomicU64::new(0));
    let l = latido.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            // Instant no avanza con el equipo suspendido: suspender no cuenta como cuelgue
            let ahora = t0.elapsed().as_millis() as u64;
            if ahora.saturating_sub(l.load(Ordering::Relaxed)) > LIMITE_MS {
                eprintln!("misiles-bloqueo: sin respuesta {} s; se cede el bloqueo a hyprlock", LIMITE_MS / 1000);
                std::process::abort();
            }
        }
    });
    (t0, latido)
}

/// Monta el bloqueo de sesión: una ventana por pantalla con la batalla y el panel. Las
/// pantallas que se conecten mientras está bloqueado reciben también su ventana (si
/// alguna se quedara sin ella, el compositor no dejaría escribir la contraseña).
pub fn montar(app: &gtk::Application, escena: &Rc<RefCell<Escena>>, vistas: &Rc<RefCell<Vec<Vista>>>, reajuste: &Reajuste) {
    if !gtk4_session_lock::is_supported() {
        eprintln!("misiles-bloqueo: el compositor no admite ext-session-lock");
        std::process::exit(2);
    }
    let lock = gtk4_session_lock::Instance::new();
    lock.connect_failed(|_| {
        eprintln!("misiles-bloqueo: no se pudo bloquear (¿otro bloqueo activo?)");
        std::process::exit(3);
    });
    let a = app.clone();
    lock.connect_unlocked(move |_| a.quit());

    let unir = {
        let app = app.clone();
        let escena = escena.clone();
        let vistas = vistas.clone();
        let reajuste = reajuste.clone();
        let lock2 = lock.clone();
        move |l: &gtk4_session_lock::Instance, mon: &gdk::Monitor| {
            let i_ord = gdk::Display::default().and_then(|d| pantallas(&d).iter().position(|m| m == mon)).unwrap_or(usize::MAX);
            let win = gtk::ApplicationWindow::new(&app);
            l.assign_window_to_monitor(&win, mon);
            win.set_cursor_from_name(Some("none"));
            let v: Vista = glib::Object::new();
            v.set_hexpand(true);
            v.set_vexpand(true);
            v.imp().mon.set(i_ord);
            v.imp().monitor.replace(Some(mon.clone()));
            let _ = v.imp().escena.set(escena.clone());
            win.set_child(Some(&v));

            let k = gtk::EventControllerKey::new();
            let esc = escena.clone();
            let lk = lock2.clone();
            k.connect_key_pressed(move |_, key, _, _| {
                let clave = esc.borrow_mut().bloqueo.as_mut().and_then(|p| p.tecla(key));
                if let Some(clave) = clave {
                    let usuario = esc.borrow().bloqueo.as_ref().map(|p| p.usuario.clone()).unwrap_or_default();
                    let esc = esc.clone();
                    let lk = lk.clone();
                    glib::spawn_future_local(async move {
                        let ok = gtk::gio::spawn_blocking(move || pam::comprobar(&usuario, clave)).await.unwrap_or(false);
                        let mut e = esc.borrow_mut();
                        if let Some(p) = e.bloqueo.as_mut() {
                            p.actividad = Instant::now();
                            if ok {
                                p.fase = Fase::Abierto;
                                drop(e);
                                lk.unlock();
                            } else {
                                p.fase = Fase::Error(Instant::now());
                            }
                        }
                    });
                }
                glib::Propagation::Stop
            });
            win.add_controller(k);
            let mv = gtk::EventControllerMotion::new();
            let esc = escena.clone();
            let ultimo: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
            mv.connect_motion(move |_, x, y| {
                if let Some((x0, y0)) = ultimo.get() {
                    if (x - x0).hypot(y - y0) > 6.0 {
                        if let Some(p) = esc.borrow_mut().bloqueo.as_mut() {
                            p.despertar();
                        }
                    }
                }
                ultimo.set(Some((x, y)));
            });
            win.add_controller(mv);
            let c = gtk::GestureClick::new();
            let esc = escena.clone();
            c.connect_pressed(move |_, _, _, _| {
                if let Some(p) = esc.borrow_mut().bloqueo.as_mut() {
                    p.despertar();
                }
            });
            win.add_controller(c);
            vistas.borrow_mut().push(v);
            // Una pantalla nueva puede cambiar la medida del mundo
            reajuste.pedir();
        }
    };
    lock.connect_monitor(unir);
    if !lock.lock() {
        eprintln!("misiles-bloqueo: lock() falló");
        std::process::exit(3);
    }

    #[cfg(feature = "prueba")]
    {
        // Solo en compilaciones de prueba: desbloqueo automático
        let l = lock.clone();
        glib::timeout_add_local_once(Duration::from_secs(12), move || l.unlock());
        let e = escena.clone();
        glib::timeout_add_local_once(Duration::from_secs(1), move || {
            if let Some(p) = e.borrow_mut().bloqueo.as_mut() {
                for c in "pruebamal".chars() {
                    if let Some(k) = gdk::Key::from_name(c.to_string()) { p.tecla(k); }
                }
            }
        });
        let e = escena.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            let clave = e.borrow_mut().bloqueo.as_mut().and_then(|p| p.tecla(gdk::Key::Return));
            if let Some(clave) = clave {
                let usuario = e.borrow().bloqueo.as_ref().map(|p| p.usuario.clone()).unwrap_or_default();
                let e = e.clone();
                glib::spawn_future_local(async move {
                    let ok = gtk::gio::spawn_blocking(move || pam::comprobar(&usuario, clave)).await.unwrap_or(false);
                    eprintln!("PAM resultado: {ok}");
                    if let Some(p) = e.borrow_mut().bloqueo.as_mut() {
                        p.fase = if ok { Fase::Abierto } else { Fase::Error(Instant::now()) };
                    }
                });
            }
        });
    }
    // Mantener viva la instancia
    std::mem::forget(lock);
}
