//! El ícono de BuildDesk, el manifiesto (`asInvoker`: nunca pide administrador; los cuadros modernos de Windows) y
//! los datos del archivo («Instalar BuildDesk» y la versión) dentro de BuildDesk-instalar.exe.

use std::path::PathBuf;

fn main() {
    let aqui = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let icono = aqui.join("../escritorio/icons/icon.ico");
    let manifiesto = aqui.join("instalar.manifest");
    println!("cargo:rerun-if-changed={}", icono.display());
    println!("cargo:rerun-if-changed={}", manifiesto.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u16> = version
        .split('.')
        .map(|x| x.parse().unwrap_or(0))
        .chain([0, 0, 0, 0])
        .take(4)
        .collect();
    let numeros = format!("{},{},{},{}", n[0], n[1], n[2], n[3]);
    let ruta = |p: PathBuf| p.display().to_string().replace('\\', "\\\\");
    let rc = format!(
        "#pragma code_page(65001)\n\
         1 ICON \"{icono}\"\n\
         1 24 \"{manifiesto}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {numeros}\n\
         PRODUCTVERSION {numeros}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"0c0a04b0\"\n\
             BEGIN\n\
               VALUE \"FileDescription\", \"Instalar BuildDesk\"\n\
               VALUE \"ProductName\", \"BuildDesk\"\n\
               VALUE \"FileVersion\", \"{version}\"\n\
               VALUE \"ProductVersion\", \"{version}\"\n\
               VALUE \"OriginalFilename\", \"BuildDesk-instalar.exe\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x0c0a, 1200\n\
           END\n\
         END\n",
        icono = ruta(icono),
        manifiesto = ruta(manifiesto),
    );
    let salida = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("instalar.rc");
    std::fs::write(&salida, rc).unwrap();
    embed_resource::compile(&salida, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
