fn main() {
    // PAM sin cabeceras de desarrollo: se enlaza directamente la biblioteca del sistema
    println!("cargo:rustc-link-arg-bins=/usr/lib/x86_64-linux-gnu/libpam.so.0");
}
