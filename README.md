# Misiles

**Protector y bloqueo de pantalla para Hyprland con una batalla de misiles entre monitores.** Dos bases enfrentadas, una en la pantalla de la izquierda y otra en la de la derecha, se lanzan misiles balísticos que cruzan físicamente de un monitor a otro —uno de cada diez, nuclear y de cabezas múltiples—, mientras una defensa en tres capas (largo alcance, corto alcance y láser) intenta pararlos. Como bloqueo de pantalla, la batalla sigue de fondo y en la pantalla central aparece un reloj y una tarjeta de cristal para la contraseña.

Está escrito en Rust con GTK 4, `gtk4-layer-shell` y `gtk4-session-lock` (protocolo `ext-session-lock-v1`), con la contraseña comprobada por PAM.

---

## Índice

- [Características](#características)
- [Modos de funcionamiento](#modos-de-funcionamiento)
- [Requisitos](#requisitos)
- [Compilación e instalación](#compilación-e-instalación)
- [Integración con Hyprland](#integración-con-hyprland)
- [La simulación](#la-simulación)
- [El bloqueo de pantalla](#el-bloqueo-de-pantalla)
- [Cómo funciona](#cómo-funciona)
- [Estructura del código](#estructura-del-código)
- [Compilación de prueba](#compilación-de-prueba)
- [Modo de prueba en ventana](#modo-de-prueba-en-ventana)
- [Solución de problemas](#solución-de-problemas)
- [Autor](#autor)

---

## Características

- **Un único mundo repartido entre monitores**: la simulación usa las coordenadas globales de Hyprland, así que un misil que sale de la pantalla izquierda atraviesa la del centro y cae en la de la derecha, respetando el tamaño y la posición real de cada monitor.
- **Bases destructibles**: cada base es una rejilla de celdas con silos, lanzador de largo alcance, baterías antiaéreas, torreta láser, radar, centro de mando y depósitos. Los impactos abren cráteres, derriban estructuras y dejan fuego, humo y escombros.
- **Misiles nucleares de cabezas múltiples**: uno de cada diez lanzamientos. Es más grande, deja una estela densa y anaranjada y se anuncia con «LANZAMIENTO NUCLEAR»; pasado el apogeo se separa en 3 a 5 cabezas que caen sobre blancos distintos. Cada cabeza que llega al suelo levanta una bola de fuego y un hongo, y sacude todas las pantallas.
- **Defensa en tres capas**: interceptores grandes de **largo alcance** que atacan en el tramo medio del vuelo (lo único capaz de destruir un nuclear antes de que se separe), interceptores de **corto alcance** en la fase terminal y un **láser** de defensa puntual que quema lo que se cuela, pero se calienta.
- Explosiones con chispas, onda expansiva y partículas.
- **Rondas**: cuando una base pierde todos sus silos, el rival suma un punto; a los pocos segundos todo se reconstruye y empieza otra ronda.
- **Marcador** en la pantalla central con el resultado, el porcentaje de amenazas interceptadas y la alerta nuclear; bajo cada base, sus silos, el estado del radar y el de las tres capas de la defensa (unidades en pie y una barra que se llena cuando la capa está lista).
- **Decorado nocturno** precalculado: cielo con degradado, Vía Láctea, luna, montañas con bruma y pinos.
- **Bloqueo de pantalla real** con el protocolo de bloqueo de sesión de Wayland: mientras está activo, el compositor no muestra nada más.

---

## Modos de funcionamiento

El mismo binario tiene dos modos:

| Cómo se llama                     | Modo |
|-----------------------------------|------|
| `misiles`                         | **Protector de pantalla**: capas superpuestas en cada monitor. Se cierra al pulsar una tecla, hacer clic o mover el ratón. |
| `misiles-bloqueo` o `misiles --bloquear` | **Bloqueo de pantalla**: bloquea la sesión; la batalla continúa de fondo y se desbloquea con la contraseña del usuario. |

`misiles-bloqueo` es simplemente un enlace simbólico al binario `misiles`.

---

## Requisitos

### Obligatorios
| Herramienta         | Para qué |
|---------------------|----------|
| **Hyprland** (u otro compositor con `wlr-layer-shell` y `ext-session-lock-v1`) | Capas y bloqueo de sesión |
| **GTK 4.16+**       | Interfaz y dibujo |
| **gtk4-layer-shell** | Capas del protector de pantalla |
| **gtk4-session-lock** | Bloqueo de sesión |
| **PAM** (`libpam`)  | Comprobar la contraseña |
| **Rust 1.85+**      | Compilar (edición 2024) |

### Recomendados
| Herramienta    | Para qué |
|----------------|----------|
| **hyprlock**   | Instala el servicio PAM `/etc/pam.d/hyprlock` que usa Misiles, y sirve de respaldo si el bloqueo falla |
| **hypridle**   | Lanzar el protector y el bloqueo por inactividad |

### Paquetes en Ubuntu / Debian
```bash
sudo apt install build-essential pkg-config libgtk-4-dev libgtk4-layer-shell-dev libgtk4-session-lock-dev libpam0g hyprlock hypridle
```

### Paquetes en Arch
```bash
sudo pacman -S base-devel gtk4 gtk4-layer-shell gtk4-session-lock pam hyprlock hypridle
```

> **Nota sobre PAM**: `build.rs` enlaza directamente con `/usr/lib/x86_64-linux-gnu/libpam.so.0` (la ruta de Debian y Ubuntu) para no necesitar las cabeceras de desarrollo. En otras distribuciones cambia esa ruta, por ejemplo a `/usr/lib/libpam.so.0` en Arch.

---

## Compilación e instalación

```bash
git clone https://github.com/Rain1971/misiles.git
cd misiles
cargo build --release
install -Dm755 target/release/misiles ~/.local/bin/misiles
ln -sf ~/.local/bin/misiles ~/.local/bin/misiles-bloqueo
```

Asegúrate de que `~/.local/bin` está en tu `PATH`.

---

## Integración con Hyprland

### Bloquear con `Super+L`

Crea `~/.config/hypr/scripts/bloquear.sh` y dale permiso de ejecución (`chmod +x`):

```bash
#!/usr/bin/env bash
# Bloqueo de pantalla con la batalla de misiles de fondo.
# Si no puede bloquear o se cae, hyprlock toma el relevo.
pidof misiles-bloqueo hyprlock >/dev/null && exit 0
pkill -x misiles            # quita el protector si estaba activo
"$HOME/.local/bin/misiles-bloqueo"
[ $? -eq 0 ] || exec hyprlock
```

En `~/.config/hypr/hyprland.conf`:

```ini
$mod = SUPER
bind = $mod, L, exec, ~/.config/hypr/scripts/bloquear.sh

# Si el bloqueo se cae, permite que otro bloqueador recupere la sesión
misc {
    allow_session_lock_restore = true
}
```

### Protector de pantalla por inactividad (hypridle)

Ejemplo de `~/.config/hypr/hypridle.conf`:

```ini
general {
    lock_cmd = ~/.config/hypr/scripts/bloquear.sh
    before_sleep_cmd = pkill -x misiles; loginctl lock-session
    after_sleep_cmd = hyprctl dispatch dpms on
}

# 4 min: empieza la batalla
listener {
    timeout = 240
    on-timeout = pidof misiles || setsid -f ~/.local/bin/misiles
    on-resume = pkill -x misiles
}

# 15 min: bloquear
listener {
    timeout = 900
    on-timeout = pkill -x misiles; loginctl lock-session
}

# 15 min y pico: apagar pantallas
listener {
    timeout = 910
    on-timeout = hyprctl dispatch dpms off
    on-resume = hyprctl dispatch dpms on
}
```

Con `loginctl lock-session`, hypridle ejecuta `lock_cmd`, de modo que el bloqueo por inactividad también es el de los misiles.

---

## La simulación

- **Terreno**: cada base se asienta sobre un relieve generado al azar en su pantalla.
- **Estructuras**:
  | Estructura | Papel |
  |------------|-------|
  | Silo       | Lanza misiles contra la base rival; si se pierden todos, se pierde la ronda |
  | Lanzador   | Defensa de **largo alcance**: interceptores grandes y rápidos contra los misiles en el tramo medio del vuelo |
  | Batería    | Defensa de **corto alcance**: interceptores contra lo que ya cae sobre la base |
  | Láser      | Defensa **puntual**: haz que quema las amenazas muy cercanas; se calienta y tiene que enfriarse |
  | Radar      | Detecta los misiles; sin radar las tres capas empeoran |
  | Mando      | Centro de mando de la base |
  | Depósito   | Almacén; arde al ser alcanzado |

  Una base ancha (una pantalla entera) tiene tres silos, un lanzador, dos baterías, un láser, radar, mando y depósito. Si las dos bases comparten una sola pantalla, cada una se queda con lo esencial: silos, lanzador, una batería, láser y radar. Las estructuras se reparten como mucho sobre 1920 px, pegadas a la retaguardia: en una pantalla más ancha la base conserva la misma geometría y el resto queda como terreno despejado hacia el frente, para que ninguna base parta con ventaja por el tamaño de su monitor.
- **Misiles**: siguen trayectorias balísticas en coordenadas globales y dejan estela de humo. Con las bases muy juntas vuelan más altos y lentos (un vuelo dura al menos unos 5 segundos) para que la defensa tenga tiempo de actuar.
- **Misil nuclear**: de cada diez lanzamientos de una base, exactamente uno (en una posición al azar de cada tanda de diez) es nuclear. Recorrido entre el 62 % y el 68 % de su vuelo, nada más empezar a bajar, suelta de 3 a 5 cabezas; cada una sigue su propia trayectoria hacia una estructura distinta, y como mucho una de cada salva apunta a un silo. Si el misil es interceptado antes de separarse, se pierden todas sus cabezas.
- **Defensa en tres capas**: cada amenaza puede recibir un disparo de cada capa, por este orden.
  | Capa | Quién dispara | Cuándo actúa | Acierto (sin radar) | Recarga |
  |------|---------------|--------------|---------------------|---------|
  | Largo alcance | Lanzador | Entre el 15 % y el 60 % del vuelo del misil, incluso sobre las pantallas centrales. Con un nuclear en vuelo se reserva para él. No alcanza a las cabezas ya separadas | 55 % (30 %) | 5 s |
  | Corto alcance | Baterías | Entre 2,6 y 1,3 s antes del impacto y a menos de unos 1000 px de la batería. No ataca al nuclear entero, sí a sus cabezas, ni gasta un interceptor en lo que ya quema el láser | 78 % (45 %) | 1,4 s por batería |
  | Láser | Torreta láser | A menos de 420 px, sobre amenazas que ya caen y que no estén perseguidas por un interceptor | Quema un misil con 0,30 s de haz y una cabeza con 0,22 s, tras 0,12 s de fijación (0,40 s) | 0,7 s de haz lo sobrecalientan; se enfría en 5 s y vuelve a disparar al bajar del 35 % |

  Lo que cuenta en la defensa es el tiempo que una amenaza pasa a tiro, y los misiles llegan más o menos deprisa según el tamaño y la disposición de las pantallas. Por eso el alcance de las baterías y los tiempos del láser (fijar, quemar y calentarse) son los de la tabla cuando los misiles llegan a unos 620 px/s, como con tres pantallas de 1920x1080, y se ajustan en proporción a la velocidad de llegada a cada base; el alcance del láser y su enfriamiento no cambian. Así las rondas duran parecido con cualquier disposición y las bases siguen igualadas aunque sus pantallas tengan distinto tamaño. Destruir el lanzador, las baterías o el láser deja a la base sin esa capa.
- **Impactos**: destruyen las celdas de la rejilla en un radio (30 a 46 px el convencional), generan fuego persistente, chispas y trozos que caen con gravedad.
- **Impacto nuclear**: cráter de 54 a 66 px de radio (unas dos veces y media la superficie de uno convencional) que además revienta más hondo, destello en todas las pantallas, bola de fuego, hongo, varios incendios y un temblor mucho más fuerte.
- **Fin de ronda**: tras unos 8 segundos se limpian los misiles, el fuego y los hongos y se reconstruyen las dos bases.

Cada ejecución usa una semilla distinta, así que ninguna batalla es igual.

---

## El bloqueo de pantalla

- Todas las pantallas quedan cubiertas por la batalla; la **pantalla central** muestra un reloj grande, la fecha y una tarjeta de cristal para la contraseña.
- La tarjeta aparece en cuanto se pulsa una tecla y se atenúa sola con la inactividad.
- **Teclas**:
  | Tecla       | Acción |
  |-------------|--------|
  | Cualquiera  | Escribir la contraseña |
  | `Intro`     | Comprobarla |
  | `Retroceso` | Borrar un carácter |
  | `Esc`       | Borrar todo |
- Si la contraseña es incorrecta, se indica en la tarjeta y se puede volver a intentar.
- La contraseña se comprueba con **PAM** usando el servicio `hyprlock` (que a su vez incluye `login`). Nunca se guarda ni se escribe en disco.
- Si el compositor no admite el protocolo de bloqueo o `lock()` falla, el programa termina con error para que el script lance `hyprlock` en su lugar.

---

## Cómo funciona

- **Una capa por monitor**: tanto el protector como el bloqueo crean una superficie por pantalla. Cada una dibuja su trozo del mundo compartido según la posición del monitor en el espacio global.
- **Texturas precalculadas**: el decorado de cada pantalla (cielo, montañas, pinos) y los sprites de los misiles se dibujan una sola vez con cairo y se convierten en texturas. Cada fotograma solo pega texturas y formas simples con GSK, lo que mantiene el consumo bajo.
- **Bucle**: la simulación avanza en cada fotograma con un *tick callback* de GTK, sincronizado con el refresco de la pantalla.
- **Salida del protector**: la primera posición del ratón se ignora para que el protector no se cierre al aparecer; cualquier movimiento posterior, tecla o clic lo cierra.

---

## Estructura del código

```
src/
├── main.rs      Arranque, elección de modo, capas por monitor, bucle, dibujo de cada pantalla y modo de prueba
├── mundo.rs     Simulación: bases, estructuras, misiles, cabezas nucleares, las tres capas de la defensa, explosiones y partículas (con sus pruebas)
├── decorado.rs  Decorado nocturno y sprites precalculados con cairo
├── bloqueo.rs   Bloqueo de sesión: reloj, tarjeta de contraseña y gestión de teclas
└── pam.rs       Comprobación de la contraseña con PAM
build.rs         Enlace con libpam del sistema
```

---

## Compilación de prueba

La característica `prueba` compila una versión del bloqueo que escribe una contraseña incorrecta y **se desbloquea sola a los 12 segundos**, para poder probar el bloqueo sin riesgo de quedarse fuera:

```bash
cargo build --release --features prueba
./target/release/misiles --bloquear
```

No instales nunca esta versión como bloqueo real.

---

## Modo de prueba en ventana

Para ver la batalla sin cubrir las pantallas ni capturar el teclado, la variable de entorno `MISILES_PRUEBA` abre **una ventana normal** (ni capa, ni exclusiva, ni bloqueo; no se cierra al mover el ratón) con el mundo completo. Sin la variable (o con ella vacía), el programa se comporta como siempre. La variable solo afecta al protector: **en modo bloqueo se ignora**, así que `misiles-bloqueo` y `misiles --bloquear` bloquean siempre la sesión. Las opciones van separadas por `;`:

| Opción               | Efecto |
|----------------------|--------|
| `ventana=ANCHOxALTO` | Tamaño de la ventana |
| `mons=N`             | Simula N monitores lado a lado dentro de la ventana, cada uno de ANCHO/N (como mínimo de 160 px; si no caben, se simulan menos) |
| `t=SEGUNDOS`         | Avanza la simulación ese tiempo antes de mostrarla |
| `semilla=N`          | Fija la semilla |
| `nuclear`            | El siguiente lanzamiento de cada base es nuclear |
| `pausa`              | Deja la simulación congelada tras avanzar `t` (útil para capturas) |

```bash
MISILES_PRUEBA='ventana=1700x620;mons=3;semilla=1;nuclear;t=7.3' ./target/release/misiles
```

La ventana usa el identificador de aplicación `es.rsalas.misiles.prueba`, así que se le pueden aplicar reglas de ventana propias.

La simulación tiene además pruebas automáticas (proporción de nucleares, separación de cabezas, alcance de cada capa, calentamiento del láser, igualdad entre bases con pantallas distintas, duración de las rondas y batallas largas con 1, 2, 3 y 5 monitores):

```bash
cargo test
```

---

## Solución de problemas

**La contraseña siempre es incorrecta.** Comprueba que existe `/etc/pam.d/hyprlock` (se instala con hyprlock). Si no, crea uno con `auth include login`.

**Error al enlazar `libpam.so.0`.** Ajusta la ruta de `build.rs` a la de tu distribución (`ldconfig -p | grep libpam`).

**El bloqueo se cierra y la sesión queda bloqueada en rojo.** Activa `misc:allow_session_lock_restore = true` en Hyprland y usa el script `bloquear.sh`, que lanza `hyprlock` si Misiles falla. Desde otra consola (`Ctrl+Alt+F3`) también puedes ejecutar `hyprlock` para recuperar la sesión.

**Conectar o desconectar una pantalla.** El protector y el bloqueo se reajustan solos: con una pantalla menos, la batalla, el marcador y la tarjeta de la contraseña se recolocan en las que quedan; al conectar otra (también con la sesión bloqueada), recibe su parte de la batalla y su bloqueo. Nunca queda una pantalla sin bloqueo ni la contraseña en una pantalla que ya no está.

**El bloqueo no responde.** Si Misiles se queda colgado más de 20 segundos, él mismo se cierra y `bloquear.sh` lanza `hyprlock`, que retoma el bloqueo sin que la sesión se abra en ningún momento. Para forzarlo a mano, `Ctrl+Alt+Retroceso` (un atajo `bindl`, que funciona con la sesión bloqueada) ejecuta `rescate-bloqueo.sh`:

```ini
bindl = CTRL ALT, BackSpace, exec, ~/.config/hypr/scripts/rescate-bloqueo.sh
```

```sh
#!/bin/sh
if pidof misiles-bloqueo >/dev/null; then
    pkill -KILL -x misiles-bloqueo
    sleep 1   # bloquear.sh lanza hyprlock al verlo caer
fi
pidof hyprlock >/dev/null || exec hyprlock
```

**Con un solo monitor.** La batalla está pensada para varios monitores colocados en horizontal, con una base en cada extremo y el marcador en el del centro. Con uno solo, las dos bases comparten la pantalla en versión reducida y los misiles vuelan más altos para dar tiempo a la defensa.

---

## Autor

**Rafael Salas**

---

## Licencia

Distribuido bajo la licencia MIT. Consulta el archivo [LICENSE](LICENSE).
