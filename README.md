# Misiles

**Protector y bloqueo de pantalla para Hyprland con una batalla de misiles entre monitores.** Dos bases enfrentadas, una en la pantalla de la izquierda y otra en la de la derecha, se lanzan misiles balísticos que cruzan físicamente de un monitor a otro, mientras sus baterías intentan interceptarlos. Como bloqueo de pantalla, la batalla sigue de fondo y en la pantalla central aparece un reloj y una tarjeta de cristal para la contraseña.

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
- [Solución de problemas](#solución-de-problemas)
- [Autor](#autor)

---

## Características

- **Un único mundo repartido entre monitores**: la simulación usa las coordenadas globales de Hyprland, así que un misil que sale de la pantalla izquierda atraviesa la del centro y cae en la de la derecha, respetando el tamaño y la posición real de cada monitor.
- **Bases destructibles**: cada base es una rejilla de celdas con silos, baterías antiaéreas, radar, centro de mando y depósitos. Los impactos abren cráteres, derriban estructuras y dejan fuego, humo y escombros.
- **Interceptores** con un 70 % de acierto, explosiones con chispas y partículas.
- **Rondas**: cuando una base pierde todos sus silos, el rival suma un punto; a los pocos segundos todo se reconstruye y empieza otra ronda.
- **Marcador** en la pantalla central con el resultado y el porcentaje de misiles interceptados; bajo cada base, sus silos, baterías y estado del radar.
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
  | Batería    | Dispara interceptores contra los misiles entrantes |
  | Radar      | Detecta los misiles; sin radar la defensa empeora |
  | Mando      | Centro de mando de la base |
  | Depósito   | Almacén; arde al ser alcanzado |
- **Misiles**: siguen trayectorias balísticas en coordenadas globales y dejan estela de humo.
- **Impactos**: destruyen las celdas de la rejilla en un radio, generan fuego persistente, chispas y trozos que caen con gravedad.
- **Fin de ronda**: tras unos 8 segundos se limpian los misiles y el fuego y se reconstruyen las dos bases.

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
├── main.rs      Arranque, elección de modo, capas por monitor, bucle y dibujo de cada pantalla
├── mundo.rs     Simulación: bases, estructuras, misiles, interceptores, explosiones y partículas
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

## Solución de problemas

**La contraseña siempre es incorrecta.** Comprueba que existe `/etc/pam.d/hyprlock` (se instala con hyprlock). Si no, crea uno con `auth include login`.

**Error al enlazar `libpam.so.0`.** Ajusta la ruta de `build.rs` a la de tu distribución (`ldconfig -p | grep libpam`).

**El bloqueo se cierra y la sesión queda bloqueada en rojo.** Activa `misc:allow_session_lock_restore = true` en Hyprland y usa el script `bloquear.sh`, que lanza `hyprlock` si Misiles falla. Desde otra consola (`Ctrl+Alt+F3`) también puedes ejecutar `hyprlock` para recuperar la sesión.

**Con un solo monitor.** La batalla está pensada para varios monitores colocados en horizontal, con una base en cada extremo y el marcador en el del centro.

---

## Autor

**Rafael Salas**

---

## Licencia

Distribuido bajo la licencia MIT. Consulta el archivo [LICENSE](LICENSE).
