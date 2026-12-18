//! whisper.cpp va dentro del programa con la biblioteca de C++ por dentro (/MT, ver vendor/whisper-rs-sys): aquí se
//! enlaza igual que la app (tauri-build hace lo mismo), con el «runtime» de Visual C++ por dentro y la parte de
//! Windows (UCRT) del sistema. Así builddesk-consola.exe no pide el Visual C++ Redistributable.
fn main() {
    static_vcruntime::metabuild();
}
