"""Publica una versión de BuildDesk en las versiones (Releases) del repositorio de GitHub (BuildDesk).

Uso, desde la carpeta del repositorio y con el árbol limpio (todo guardado en git):

    python -I tools\\publicar.py            # compila, revisa y sube la versión de Cargo.toml
    python -I tools\\publicar.py --prueba   # compila y revisa, sin subir nada

Los programas de Rust guardan por dentro las rutas de donde se compilaron (carpeta del usuario, de Rust, del
repositorio). Para que la versión publicada no lleve nada de este PC:
1. se compila una copia limpia del código (`git archive`) en una carpeta neutra junto a la raíz del disco;
2. con `--remap-path-prefix` las rutas de Rust, de la carpeta del usuario y de esa copia se cambian por nombres neutros;
3. antes de subir se buscan dentro de los .exe el nombre del PC, los usuarios de Windows en rutas y esas rutas; si
   aparece cualquiera, no se sube nada.

Nunca entra al zip la carpeta `datos` (base, claves, chats): solo los dos programas y una nota para instalar.
"""

import os
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PROGRAMAS = ["BuildDesk.exe", "builddesk-consola.exe"]


def correr(args, **kw):
    print(">", " ".join(str(a) for a in args))
    subprocess.run(args, check=True, **kw)


def salida(args, **kw):
    return subprocess.run(args, check=True, capture_output=True, text=True, **kw).stdout.strip()


def rutas_del_pc():
    """Las rutas de este PC que no deben quedar dentro de los programas."""
    casa = Path(os.environ.get("USERPROFILE") or Path.home())
    cargo = Path(os.environ.get("CARGO_HOME") or casa / ".cargo")
    rustup = Path(os.environ.get("RUSTUP_HOME") or casa / ".rustup")
    return {"usuario": casa, "cargo": cargo, "rustup": rustup}


def prohibidos(rutas):
    """Lo que se busca dentro de los .exe (sin distinguir mayúsculas)."""
    textos = set()
    for r in list(rutas.values()) + [REPO]:
        s = str(r)
        textos |= {s, s.replace("\\", "/"), s.replace("\\", "\\\\")}
    nombres = {os.environ.get("USERNAME", "")} | {
        p.name for r in rutas.values() for p in [r, *r.parents] if p.parent.name.lower() == "users"
    }
    for n in filter(None, nombres):
        textos |= {f"users\\{n}", f"users/{n}", f"users\\\\{n}"}
    textos |= {os.environ.get("COMPUTERNAME", ""), REPO.parent.name}
    correo = subprocess.run(["git", "config", "user.email"], capture_output=True, text=True, cwd=REPO).stdout.strip()
    textos.add(correo)
    return {t.lower() for t in textos if len(t) >= 4}


def revisar(exe, textos):
    datos = exe.read_bytes().lower()
    hallados = []
    for t in textos:
        for cod in ("utf-8", "utf-16-le"):
            if t.encode(cod) in datos:
                hallados.append(f"{t!r} ({cod})")
    return hallados


def con_cmake(entorno):
    """whisper.cpp (dentro del programa, paso 4.5f) se compila con CMake, que trae Visual Studio Build Tools: si no está
    en el PATH, se agrega el de la instalación de Visual Studio (la busca vswhere, sin rutas fijas de este PC)."""
    if shutil.which("cmake", path=entorno.get("PATH")):
        return entorno
    programas = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"))
    vswhere = programas / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    if vswhere.exists():
        vs = salida([str(vswhere), "-latest", "-products", "*", "-property", "installationPath"])
        cmake = Path(vs) / "Common7" / "IDE" / "CommonExtensions" / "Microsoft" / "CMake" / "CMake" / "bin"
        if (cmake / "cmake.exe").exists():
            return dict(entorno, PATH=f"{cmake}{os.pathsep}{entorno.get('PATH', '')}")
    sys.exit("Falta CMake (viene con Visual Studio Build Tools, «Desarrollo para el escritorio con C++»).")


def main():
    prueba = "--prueba" in sys.argv
    if salida(["git", "status", "--porcelain"], cwd=REPO):
        sys.exit("Hay cambios sin guardar en git: guárdelos antes de publicar.")
    version = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    etiqueta = f"v{version}"
    rutas = rutas_del_pc()

    # 1. Copia limpia del código en una carpeta neutra (su ruta queda dentro de los programas).
    obra = Path(REPO.anchor) / "tablero-publicar"
    fuente = obra / "tablero"
    if fuente.exists():
        shutil.rmtree(fuente)
    fuente.mkdir(parents=True)
    archivo = obra / "fuente.tar"
    correr(["git", "archive", "--format=tar", "-o", str(archivo), "HEAD"], cwd=REPO)
    with tarfile.open(archivo) as t:
        t.extractall(fuente, filter="data")
    archivo.unlink()

    # 2. Compilar cambiando las rutas por nombres neutros (la última regla que calza es la que vale).
    banderas = []
    for nombre, r in [("usuario", rutas["usuario"]), ("cargo", rutas["cargo"]), ("rustup", rutas["rustup"]),
                      ("tablero", fuente)]:
        banderas.append(f"--remap-path-prefix={r}={nombre}")
    # El código en C de algunas librerías (aws-lc) guarda su ruta sin que Rust la cambie: por eso las librerías se
    # bajan aparte a una carpeta neutra (CARGO_HOME propio), y no se usan las de la carpeta del usuario.
    entorno = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(banderas), CARGO_TARGET_DIR=str(obra / "target"),
                   CARGO_HOME=str(obra / "cargo"))
    entorno.pop("RUSTFLAGS", None)
    # whisper.cpp para procesadores con AVX2, FMA, F16C y BMI2 (casi todos los Intel Core y AMD Ryzen de los últimos
    # años, no todos los Pentium y Celeron baratos), no solo para el de este PC. La misma variable le dice a BuildDesk
    # que revise el procesador al arrancar (whisper::procesador_sirve) y apague Whisper con aviso si no sirve.
    entorno["GGML_NATIVE"] = "OFF"
    entorno = con_cmake(entorno)
    correr(["cargo", "build", "--release", "--locked", "-p", "escritorio", "-p", "tablero"], cwd=fuente, env=entorno)

    # 3. Revisar que no quede nada de este PC.
    salida_dir = obra / "target" / "release"
    textos = prohibidos(rutas)  # la carpeta neutra puede quedar (no dice nada del PC)
    problemas = {p: revisar(salida_dir / p, textos) for p in PROGRAMAS}
    if any(problemas.values()):
        for p, h in problemas.items():
            if h:
                print(f"{p} lleva rastros del PC: {len(h)} distintos, por ejemplo {h[:3]}")
        sys.exit("No se publica nada.")
    print("Revisado: los programas no llevan rutas, usuarios ni el nombre de este PC.")

    # 4. El zip: los dos programas y la nota para instalar; nunca la carpeta de datos.
    zip_ruta = obra / f"builddesk-{version}-windows.zip"
    nota = (
        f"BuildDesk {version}\r\n\r\n"
        "1. Descomprima en una carpeta propia, fuera de OneDrive o Dropbox (por ejemplo C:\\BuildDesk).\r\n"
        "2. Abra BuildDesk.exe. La primera vez crea la carpeta datos al lado, con la base y las claves.\r\n"
        "3. Para actualizar: cierre la app y cambie solo los dos .exe; la carpeta datos se queda.\r\n"
        "   Si viene de una versión de antes de la 0.3.2 (cuando se llamaba Tablero de obras), copie los dos .exe\r\n"
        "   nuevos en la misma carpeta y borre tablero-app.exe y tablero.exe; la carpeta datos se queda igual.\r\n\r\n"
        "Hace falta WebView2 (ya viene en Windows 10 y 11). El envío de WhatsApp y correo viene apagado.\r\n\r\n"
        "Audios a texto: el programa trae Whisper por dentro, pero no su modelo (574 MB). Para que los audios de los\r\n"
        "chats de trabajo se pasen a texto, ponga ggml-large-v3-turbo-q5_0.bin en una carpeta whisper al lado de\r\n"
        "BuildDesk.exe.\r\n"
    )
    with zipfile.ZipFile(zip_ruta, "w", zipfile.ZIP_DEFLATED) as z:
        for p in PROGRAMAS:
            z.write(salida_dir / p, p)
        z.writestr("LEAME.txt", nota)
    print(f"Listo: {zip_ruta} ({zip_ruta.stat().st_size // (1024 * 1024)} MB)")
    if prueba:
        print("Prueba: no se subió nada.")
        return

    # 5. Subir: primero el código, luego la versión con su zip.
    correr(["git", "push", "origin", "HEAD:main"], cwd=REPO)
    notas = f"BuildDesk {version}. Descargue el zip, descomprima y abra BuildDesk.exe (ver LEAME.txt)."
    correr(["gh", "release", "create", etiqueta, str(zip_ruta), "--title", f"BuildDesk {version}",
            "--notes", notas, "--target", salida(["git", "rev-parse", "HEAD"], cwd=REPO)], cwd=REPO)
    print(f"Publicada {etiqueta}.")


if __name__ == "__main__":
    main()
