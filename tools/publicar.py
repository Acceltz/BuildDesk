"""Publica una versión de BuildDesk en las versiones (Releases) del repositorio de GitHub (BuildDesk).

Uso, desde la carpeta del repositorio y con el árbol limpio (todo guardado en git):

    python -I tools\\publicar.py            # compila, revisa y sube la versión de Cargo.toml
    python -I tools\\publicar.py --prueba   # compila, revisa y firma, sin subir nada
    python -I tools\\publicar.py --prueba --llave CARPETA   # lo mismo con una llave de prueba

0.4.5: dos ediciones en la MISMA versión de GitHub (una sola etiqueta, vX.Y.Z), con un solo comando:
- la completa, como siempre: `latest.json`, `builddesk-X.Y.Z-windows.zip` y `BuildDesk-instalar.exe`;
- la «-a» (la del cliente: lo que no está construido queda oculto), compilada con la feature `edicion-a`:
  `latest-a.json`, `builddesk-X.Y.Z-a-windows.zip` y `BuildDesk-instalar-a.exe`. Su versión firmada es «X.Y.Z-a».
Nunca una versión aparte «vX.Y.Z-a»: sería la «última» de GitHub y las copias completas leerían su latest.json.
La consola (builddesk-consola.exe) es la misma en las dos. Con `--prueba` todo queda en `prueba\\` dentro de la
carpeta de trabajo, sin tocar lo de la última publicación de verdad.

Los programas de Rust guardan por dentro las rutas de donde se compilaron (carpeta del usuario, de Rust, del
repositorio). Para que la versión publicada no lleve nada de este PC:
1. se compila una copia limpia del código (`git archive`) en una carpeta neutra junto a la raíz del disco;
2. con `--remap-path-prefix` las rutas de Rust, de la carpeta del usuario y de esa copia se cambian por nombres neutros;
3. antes de subir se buscan dentro de los .exe el nombre del PC, los usuarios de Windows en rutas y esas rutas; si
   aparece cualquiera, no se sube nada.

Nunca entra al zip la carpeta `datos` (base, claves, chats): solo los dos programas y una nota para instalar.

0.4.3 instalador: además se arma `BuildDesk-instalar.exe` (apps/instalar, compilado igual, sin rutas del PC) con el
mismo zip pegado al final, y se sube junto al zip. Es lo que bajan las personas nuevas; la actualización sola sigue
usando el zip y `latest.json` (no cambia).

Paso 4.9 (0.4.2, actualizarse solo): el zip se firma con la llave privada de `local\\llaves` (la crea una vez
`tools/llave_actualizar.py`) y se sube junto a `latest.json` (versión, notas, dirección del zip, sha256 y firma). Las
copias instaladas leen `latest.json` de la última versión, revisan la firma con la llave pública que llevan dentro y
se actualizan solas. Las notas salen de la fila de la versión en la tabla de `docs/contexto/00-LEEME-PRIMERO.md`.

0.4.3 guía: la página de la versión en GitHub lleva «Para instalar», «Lo nuevo» en lista (cada « · » de la fila,
un renglón) y, si existe, `docs/versiones/<versión>.md` (las notas largas, con imágenes de `docs/capturas/` por su
dirección en la etiqueta de la versión). Las notas cortas de `latest.json` (las que firma y muestra la tarjeta de Hoy) siguen saliendo de la fila del
00-LEEME. Antes de compilar se revisan el README, esas notas y las capturas con los mismos textos prohibidos que los
.exe, y las capturas deben ser PNG sin metadatos (solo los pedazos de la imagen); si algo falla, no se publica nada.
"""

import base64
import hashlib
import importlib.util
import json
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
# 0.4.3 instalador: el programa que instala (en target, sin el zip; en la carpeta de publicar, ya armado).
INSTALADOR = "BuildDesk-instalar.exe"
# Lo que se lee primero en la página de la versión (personas nuevas, que no saben de programas).
PARA_INSTALAR = (
    "Para instalar: baje el instalador de su edición y ábralo:\n\n"
    "- **BuildDesk-instalar.exe**: la edición completa (con todo lo que está en construcción a la vista).\n"
    "- **BuildDesk-instalar-a.exe**: la edición «-a», la de los clientes: correo, WhatsApp, contratos y Claude listos "
    "para usar, sin lo que todavía está en construcción.\n\n"
    "Windows puede mostrar «Windows protegió su PC» (BuildDesk todavía no tiene firma de un certificado): toque "
    "«Más información» y luego «Ejecutar de todas formas». Después toque «Instalar» y, al final, «Abrir BuildDesk». "
    "No pide permisos de administrador. Sus datos quedan en su carpeta de usuario, en BuildDesk.\n\n"
    "Si ya tiene BuildDesk, no tiene que hacer nada: se actualiza solo, siempre con su misma edición."
)
# 0.4.5: las dos ediciones: (sufijo, nombre para leer). La completa primero y sin sufijo (como siempre).
EDICIONES = [("", "completa"), ("-a", "-a (la de los clientes)")]


def nombres_de(version, sufijo):
    """Los tres archivos de una edición en la página de la versión: el zip, el instalador y su latest.json."""
    return (f"builddesk-{version}{sufijo}-windows.zip", f"BuildDesk-instalar{sufijo}.exe", f"latest{sufijo}.json")
# El repositorio de GitHub de donde se actualizan las copias instaladas (el mismo de `actualizar::BASE`).
GITHUB = "Acceltz/BuildDesk"


def llaves():
    """tools/llave_actualizar.py (con `python -I` la carpeta de este archivo no está en la ruta de importar)."""
    sys.dont_write_bytecode = True  # sin __pycache__ en tools\ (git quedaría con cambios y no se publicaría)
    spec = importlib.util.spec_from_file_location("llave_actualizar", Path(__file__).with_name("llave_actualizar.py"))
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


def notas_de(version):
    """La columna «Qué» de la fila de esa versión en la tabla del 00-LEEME, en texto simple (sin negritas, sin código
    ni números de decisión). Vacío si no está."""
    leeme = (REPO / "docs" / "contexto" / "00-LEEME-PRIMERO.md").read_text(encoding="utf-8")
    mayor, menor, parche = version.split(".")
    nombres = {version, f"{menor}.{parche}"} if mayor == "0" else {version}
    for linea in leeme.splitlines():
        celdas = [c.strip() for c in linea.strip().strip("|").split("|")]
        if len(celdas) < 3 or not celdas[0].startswith("Versión"):
            continue
        numeros = set(re.findall(r"\d+\.\d+(?:\.\d+)?", celdas[0]))
        if version in numeros or (not numeros.isdisjoint(nombres) and not any(n.count(".") == 2 for n in numeros)):
            texto = celdas[1].replace("**", "").replace("`", "")
            texto = re.sub(r"\s*\([^()]*n\.º[^()]*\)", "", texto)
            return re.sub(r"\s+", " ", texto).strip()
    return ""


def notas_largas(version):
    """0.4.3 guía: `docs/versiones/<versión>.md`, las notas largas de la página de la versión en GitHub (con capturas).
    `None` si no está."""
    ruta = REPO / "docs" / "versiones" / f"{version}.md"
    return ruta.read_text(encoding="utf-8").strip() if ruta.exists() else None


def lo_nuevo_en_lista(notas):
    """0.4.3 revisión: la fila del 00-LEEME separa cada punto con « · » (n.º 891). En la página de GitHub va como lista
    («- » por renglón); en latest.json queda igual, porque la app la muestra en lista."""
    # «<usuario>» sin escapar GitHub lo toma por una etiqueta de HTML y no lo muestra.
    puntos = [p.strip().replace("<", "&lt;").replace(">", "&gt;") for p in notas.split(" · ") if p.strip()]
    return "\n".join(f"- {p}" for p in puntos)


def cuerpo_de(version, notas):
    """El texto de la página de la versión en GitHub: primero cómo instalar, luego «Lo nuevo» en lista (de la fila del
    00-LEEME, lo mismo de latest.json) y, si hay `docs/versiones/<versión>.md`, las notas largas con capturas."""
    texto = f"{PARA_INSTALAR}\n\n## Lo nuevo\n\n{lo_nuevo_en_lista(notas)}\n\n"
    largas = notas_largas(version)
    if largas:
        texto += f"{largas}\n\n"
    return texto + ("También están los dos zip (descomprima y abra BuildDesk.exe; ver LEAME.txt), para quien no quiera "
                    "el instalador: el que termina en «-a» es el de la edición -a. Las copias instaladas se actualizan "
                    "solas, cada una con su edición.\n")


# Los pedazos de un PNG que se aceptan en docs/capturas: solo la imagen, sin metadatos (texto, fecha, EXIF…).
PNG_PEDAZOS = {b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND"}


def pedazos_png(ruta):
    """Los tipos de pedazo (chunk) de un PNG, en orden. Falla si no es un PNG."""
    datos = ruta.read_bytes()
    if datos[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("no es un PNG")
    i, tipos = 8, []
    while i + 8 <= len(datos):
        largo = int.from_bytes(datos[i:i + 4], "big")
        tipos.append(datos[i + 4:i + 8])
        i += 12 + largo
    return tipos


def revisar_documentos(version, textos, crudos):
    """0.4.3 guía: lo que se publica además de los programas (el README, las notas largas de la versión y las capturas
    de docs/capturas) no lleva rutas, usuarios, el nombre del PC ni la llave; y los PNG no llevan metadatos."""
    archivos = [REPO / "README.md"]
    largas = REPO / "docs" / "versiones" / f"{version}.md"
    if largas.exists():
        archivos.append(largas)
    capturas = sorted((REPO / "docs" / "capturas").glob("*")) if (REPO / "docs" / "capturas").is_dir() else []
    archivos += capturas
    malos = []
    for a in archivos:
        hallados = revisar(a, textos, crudos)
        if a.suffix.lower() == ".png":
            try:
                otros = sorted({t.decode("latin-1") for t in pedazos_png(a)} - {t.decode() for t in PNG_PEDAZOS})
            except ValueError as e:
                otros = [str(e)]
            if otros:
                hallados.append(f"metadatos {otros}")
        elif a.parent.name == "capturas":
            hallados.append("en docs/capturas solo van PNG")
        if hallados:
            malos.append(f"{a.relative_to(REPO)}: {hallados[:3]}")
    if malos:
        for m in malos:
            print(m)
        sys.exit("El README, las notas o las capturas llevan rastros del PC o metadatos. No se publica nada.")
    print(f"Revisados: README, notas y {len(capturas)} capturas, sin rastros del PC ni metadatos.")


def sha256_de(ruta):
    h = hashlib.sha256()
    with open(ruta, "rb") as f:
        for trozo in iter(lambda: f.read(1 << 20), b""):
            h.update(trozo)
    return h.hexdigest()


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


def revisar(exe, textos, crudos=()):
    """Los textos de `textos` (en UTF-8 y UTF-16) y los bytes de `crudos` que aparecen en `exe`."""
    todo = exe.read_bytes()
    hallados = [f"{len(c)} bytes secretos" for c in crudos if c and c in todo]
    datos = todo.lower()
    for t in textos:
        for cod in ("utf-8", "utf-16-le"):
            if t.encode(cod) in datos:
                hallados.append(f"{t!r} ({cod})")
    return hallados


def secretos_de(semilla):
    """N.º 770: la llave privada, como texto (base64, como está en su archivo, y hex) y como bytes, para buscarla en
    todo lo que se publica: nunca debe ir dentro de un programa ni de latest.json."""
    return {base64.b64encode(semilla).decode().lower(), semilla.hex()}, (semilla,)


def sin_llaves_en_git():
    """N.º 770: nada de `local/` ni ningún `*.llave` guardado en git (lo que se compila y se sube sale de git)."""
    malos = [f for f in salida(["git", "ls-files"], cwd=REPO).splitlines()
             if f.lower().startswith("local/") or f.lower().endswith(".llave")]
    if malos:
        sys.exit(f"Hay archivos de local/ o llaves guardados en git ({', '.join(malos[:3])}). No se publica nada.")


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


def armar_instalador(solo, zip_ruta, destino):
    """0.4.3 instalador: el programa que instala y, pegado al final, el zip de la versión (Windows corre el .exe igual
    y el instalador lee el zip desde el final). Se revisa que el zip se lea y traiga los dos programas."""
    with open(destino, "wb") as f:
        f.write(solo.read_bytes())
        f.write(zip_ruta.read_bytes())
    with zipfile.ZipFile(destino) as z:
        nombres = set(z.namelist())
        if not set(PROGRAMAS) <= nombres or z.testzip() is not None:
            sys.exit(f"{destino.name} no quedó bien armado. No se publica nada.")
    return destino


def main():
    # Sin depender de `-X utf8` ni de la consola: todo lo que se escribe sale en UTF-8 («✓», «…», tildes).
    for flujo in (sys.stdout, sys.stderr):
        flujo.reconfigure(encoding="utf-8", errors="replace")
    prueba = "--prueba" in sys.argv
    carpeta_llave = REPO / "local" / "llaves"
    if "--llave" in sys.argv:
        i = sys.argv.index("--llave")
        if i + 1 >= len(sys.argv):
            sys.exit("Falta la carpeta después de --llave.")
        carpeta_llave = Path(sys.argv[i + 1])
    if salida(["git", "status", "--porcelain"], cwd=REPO):
        sys.exit("Hay cambios sin guardar en git: guárdelos antes de publicar.")
    sin_llaves_en_git()
    version = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    etiqueta = f"v{version}"
    rutas = rutas_del_pc()

    # 0. Antes de compilar (tarda): la llave para firmar y las notas de la versión.
    llave = llaves()
    semilla = llave.leer_privada(carpeta_llave)
    if llave.publica_de(semilla) != llave.publica_del_programa():
        aviso = ("La llave para firmar no es la que va dentro del programa (apps/escritorio/llave-actualizar.pub): "
                 "las copias instaladas no aceptarían esta versión.")
        if not prueba:
            sys.exit(aviso + " No se publica nada.")
        print("Aviso (prueba): " + aviso)
    notas = notas_de(version)
    if not notas:
        aviso = f"Falta la fila de la versión {version} en la tabla de docs/contexto/00-LEEME-PRIMERO.md (sus notas)."
        if not prueba:
            sys.exit(aviso)
        print("Aviso (prueba): " + aviso)
        notas = f"BuildDesk {version}."
    # 0.4.3 guía: el README, las notas largas y las capturas también se revisan (van a GitHub con el código).
    textos_docs = prohibidos(rutas) | secretos_de(semilla)[0]
    revisar_documentos(version, textos_docs, secretos_de(semilla)[1])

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
    correr(["cargo", "build", "--release", "--locked", "-p", "escritorio", "-p", "tablero", "-p", "instalar"],
           cwd=fuente, env=entorno)
    # 0.4.5: cada edición en su carpeta (la segunda compilación pisa el BuildDesk.exe de target).
    salida_dir = obra / "target" / "release"
    lugar = obra / "prueba" if prueba else obra  # la prueba no pisa lo de la última publicación de verdad
    carpetas = {s: lugar / f"edicion{s or '-completa'}" for s, _ in EDICIONES}
    for c in carpetas.values():
        if c.exists():
            shutil.rmtree(c)
        c.mkdir(parents=True)
    for p in PROGRAMAS + [INSTALADOR]:
        shutil.copy2(salida_dir / p, carpetas[""] / p)
    correr(["cargo", "build", "--release", "--locked", "-p", "escritorio", "--features", "edicion-a"],
           cwd=fuente, env=entorno)
    shutil.copy2(salida_dir / PROGRAMAS[0], carpetas["-a"] / PROGRAMAS[0])
    for p in PROGRAMAS[1:] + [INSTALADOR]:  # la consola y el instalador son los mismos en las dos
        shutil.copy2(carpetas[""] / p, carpetas["-a"] / p)

    # 3. Revisar que no quede nada de este PC (en los programas de las dos ediciones).
    textos = prohibidos(rutas)  # la carpeta neutra puede quedar (no dice nada del PC)
    secretos, crudos = secretos_de(semilla)  # n.º 770: y nunca la llave privada
    textos |= secretos
    problemas = {f"{p} ({n})": revisar(carpetas[s] / p, textos, crudos)
                 for s, n in EDICIONES for p in PROGRAMAS + [INSTALADOR]}
    if any(problemas.values()):
        for p, h in problemas.items():
            if h:
                print(f"{p} lleva rastros del PC: {len(h)} distintos, por ejemplo {h[:3]}")
        sys.exit("No se publica nada.")
    print("Revisado: los programas de las dos ediciones no llevan rutas, usuarios ni el nombre de este PC.")
    # Cada BuildDesk.exe dice su edición (el de la -a, «BuildDesk X.Y.Z-a»): no se cruzan.
    for s, n in EDICIONES:
        dice = salida([str(carpetas[s] / PROGRAMAS[0]), "--version"])
        if dice != f"BuildDesk {version}{s}":
            sys.exit(f"El BuildDesk.exe de la edición {n} dice «{dice}». No se publica nada.")
    print("Revisado: cada BuildDesk.exe dice su versión y su edición.")

    subir = []
    for s, n in EDICIONES:
        subir += armar_edicion(version, s, n, notas, carpetas[s], lugar, etiqueta, llave, semilla, textos, crudos)

    # 0.4.3 instalador: primero cómo instalar (para personas nuevas), luego lo nuevo y el zip para quien lo quiera.
    # 0.4.3 guía: «lo nuevo» son las notas largas con capturas (docs/versiones/<versión>.md) si las hay.
    texto = cuerpo_de(version, notas)
    if prueba:
        origen = "la fila del 00-LEEME y docs/versiones" if notas_largas(version) else "la fila del 00-LEEME"
        print(f"Página de la versión ({len(texto)} letras, de {origen}):\n{texto}")
        print("Se subirían: " + ", ".join(a.name for a in subir))
        print("Prueba: no se subió nada.")
        return

    # 6. Subir: primero el código, luego la versión (UNA sola, con las dos ediciones) con sus seis archivos.
    correr(["git", "push", "origin", "HEAD:main"], cwd=REPO)
    correr(["gh", "release", "create", etiqueta, *map(str, subir), "--title",
            f"BuildDesk {version}", "--notes", texto, "--target", salida(["git", "rev-parse", "HEAD"], cwd=REPO)],
           cwd=REPO)
    print(f"Publicada {etiqueta} (las dos ediciones).")


def armar_edicion(version, sufijo, nombre, notas, programas, lugar, etiqueta, llave, semilla, textos, crudos):
    """0.4.5: el zip, el instalador y el latest.json firmado de una edición (en `lugar`). Devuelve los tres archivos."""
    zip_nombre, inst_nombre, json_nombre = nombres_de(version, sufijo)
    v = f"{version}{sufijo}"
    # 4. El zip: los dos programas y la nota para instalar; nunca la carpeta de datos.
    zip_ruta = lugar / zip_nombre
    nota = (
        f"BuildDesk {v} (edición {nombre})\r\n\r\n"
        "1. Descomprima en una carpeta propia, fuera de OneDrive o Dropbox (por ejemplo C:\\BuildDesk).\r\n"
        f"   Más fácil: baje {inst_nombre} de la misma página y ábralo (instala y crea los accesos).\r\n"
        "2. Abra BuildDesk.exe. Sus datos (la base y las claves) van a la carpeta de su usuario de Windows, en\r\n"
        "   BuildDesk\\datos. Para tenerlos al lado del programa (una memoria USB), cree antes una carpeta\r\n"
        "   llamada datos junto a BuildDesk.exe.\r\n"
        "3. Desde la 0.4.2 BuildDesk se actualiza solo desde GitHub (Sistema > General > Actualizaciones),\r\n"
        "   siempre con su misma edición.\r\n"
        "   A mano: cierre la app y cambie solo los dos .exe; la carpeta datos se queda.\r\n"
        "   Si viene de una versión de antes de la 0.3.2 (cuando se llamaba Tablero de obras), copie los dos .exe\r\n"
        "   nuevos en la misma carpeta y borre tablero-app.exe y tablero.exe; la carpeta datos se queda igual.\r\n\r\n"
        "Hace falta WebView2 (ya viene en Windows 10 y 11). El envío de WhatsApp y correo viene apagado.\r\n\r\n"
        "Audios a texto: el programa trae Whisper por dentro y baja solo su modelo (574 MB, una vez) la primera vez\r\n"
        "que se abre; los audios de los chats de trabajo esperan y se pasan a texto cuando termina.\r\n"
    )
    with zipfile.ZipFile(zip_ruta, "w", zipfile.ZIP_DEFLATED) as z:
        for p in PROGRAMAS:
            z.write(programas / p, p)
        z.writestr("LEAME.txt", nota)
    print(f"Listo: {zip_ruta} ({zip_ruta.stat().st_size // (1024 * 1024)} MB)")

    # 4b. 0.4.3 instalador: el instalador con el zip pegado al final (el mismo zip, ya revisado).
    instalador = armar_instalador(programas / INSTALADOR, zip_ruta, lugar / inst_nombre)
    if revisar(instalador, textos, crudos):
        sys.exit(f"{inst_nombre} lleva rastros del PC. No se publica nada.")
    print(f"Listo: {instalador} ({instalador.stat().st_size // (1024 * 1024)} MB), revisado")

    # 5. Firmar y escribir latest.json (lo que leen las copias instaladas para actualizarse solas). La versión firmada
    # lleva la edición («X.Y.Z-a»): la firma de una edición no sirve para la otra.
    sha = sha256_de(zip_ruta)
    mensaje = llave.mensaje(v, sha, notas)
    firma = llave.firmar(semilla, mensaje)
    if not llave.verificar(llave.publica_de(semilla), mensaje, firma):
        sys.exit("La firma no salió bien. No se publica nada.")
    ultima = {
        "version": v,
        "notas": notas,
        "zip": f"https://github.com/{GITHUB}/releases/download/{etiqueta}/{zip_nombre}",
        "sha256": sha,
        "firma": base64.b64encode(firma).decode(),
    }
    json_ruta = lugar / json_nombre
    json_ruta.write_text(json.dumps(ultima, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    # La misma revisión de rastros que los programas (las notas salen del repositorio, pero por si acaso).
    if revisar(json_ruta, textos, crudos):
        sys.exit(f"{json_nombre} lleva rastros del PC. No se publica nada.")
    print(f"Firmado: {json_ruta} (versión {v}, sha256 {sha[:12]}…)")
    return [instalador, zip_ruta, json_ruta]


if __name__ == "__main__":
    main()
