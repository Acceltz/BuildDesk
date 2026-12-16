// Recompila cuando se agrega una migración (sqlx::migrate! las mete en el ejecutable).
fn main() {
    println!("cargo:rerun-if-changed=migraciones");
}
