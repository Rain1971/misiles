//! Comprobación de contraseña con PAM (servicio «hyprlock», que incluye «login»).
use std::ffi::{CString, c_char, c_int, c_void};

#[repr(C)]
struct Mensaje {
    estilo: c_int,
    texto: *const c_char,
}
#[repr(C)]
struct Respuesta {
    resp: *mut c_char,
    codigo: c_int,
}
type Conv = unsafe extern "C" fn(c_int, *mut *const Mensaje, *mut *mut Respuesta, *mut c_void) -> c_int;
#[repr(C)]
struct Conversacion {
    conv: Conv,
    datos: *mut c_void,
}

unsafe extern "C" {
    fn pam_start(servicio: *const c_char, usuario: *const c_char, conv: *const Conversacion, h: *mut *mut c_void) -> c_int;
    fn pam_authenticate(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(h: *mut c_void, estado: c_int) -> c_int;
    fn calloc(n: usize, t: usize) -> *mut c_void;
    fn strdup(s: *const c_char) -> *mut c_char;
}

const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_REFRESH_CRED: c_int = 0x0010;

unsafe extern "C" fn conversar(n: c_int, msgs: *mut *const Mensaje, resp: *mut *mut Respuesta, datos: *mut c_void) -> c_int {
    if n <= 0 || msgs.is_null() || resp.is_null() {
        return PAM_CONV_ERR;
    }
    unsafe {
        let r = calloc(n as usize, std::mem::size_of::<Respuesta>()) as *mut Respuesta;
        if r.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..n as usize {
            let m = *msgs.add(i);
            if !m.is_null() && ((*m).estilo == PAM_PROMPT_ECHO_OFF || (*m).estilo == PAM_PROMPT_ECHO_ON) {
                (*r.add(i)).resp = strdup(datos as *const c_char);
            }
        }
        *resp = r;
    }
    0
}

/// Devuelve true si la contraseña es la del usuario. Bloquea (PAM tarda ~2 s al fallar).
pub fn comprobar(usuario: &str, clave: String) -> bool {
    let mut bytes = clave.into_bytes();
    let ok = (|| {
        let u = CString::new(usuario).ok()?;
        let c = CString::new(bytes.clone()).ok()?;
        let conv = Conversacion { conv: conversar, datos: c.as_ptr() as *mut c_void };
        let mut h: *mut c_void = std::ptr::null_mut();
        let r = unsafe {
            if pam_start(c"hyprlock".as_ptr(), u.as_ptr(), &conv, &mut h) != 0 {
                return Some(false);
            }
            let r = pam_authenticate(h, 0);
            if r == 0 {
                pam_setcred(h, PAM_REFRESH_CRED);
            }
            pam_end(h, r);
            r
        };
        let mut c = c.into_bytes();
        c.fill(0);
        Some(r == 0)
    })()
    .unwrap_or(false);
    bytes.fill(0);
    ok
}
