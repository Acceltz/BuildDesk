"""La llave con que se firman las versiones de BuildDesk (paso 4.9, actualizarse solo desde GitHub).

Uso, desde la carpeta del repositorio (una sola vez):

    python -I tools\\llave_actualizar.py                 # crea la llave en local\\llaves y pone la pública en el programa
    python -I tools\\llave_actualizar.py --carpeta X     # la crea en la carpeta X (para pruebas), sin tocar el programa
    python -I tools\\llave_actualizar.py --probar        # revisa que la firma salga como la de Ed25519 (RFC 8032)

- La llave PRIVADA queda en `local\\llaves\\actualizar.llave` (la carpeta `local` nunca va al repositorio). Con ella
  `tools/publicar.py` firma cada versión. Guarde una copia aparte (una USB guardada): si se pierde, las copias ya
  instaladas no aceptan más versiones hasta que se instale a mano una versión con la llave nueva.
- La llave PÚBLICA va dentro del programa (`apps/escritorio/llave-actualizar.pub`): con ella BuildDesk revisa que
  la versión que se baja sea de verdad la que se publicó. Esa sí va al repositorio.
- Nunca se reemplaza una llave que ya existe.

Ed25519 en Python puro, sin librerías de afuera: la implementación de referencia del RFC 8032, sección 6 (Copyright
(c) 2017 IETF Trust y las personas identificadas como autores del código; licencia BSD simplificada del IETF Trust,
https://trustee.ietf.org/license-info). La firma es lenta (menos de un segundo), pero solo se firma un mensaje corto
por versión.
"""

import base64
import hashlib
import os
import secrets
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
CARPETA = REPO / "local" / "llaves"
PRIVADA = "actualizar.llave"
PUBLICA = "actualizar.pub"
EN_EL_PROGRAMA = REPO / "apps" / "escritorio" / "llave-actualizar.pub"

# ---------------------------------------------------------------- Ed25519 (RFC 8032, sección 6)

_p = 2**255 - 19
_q = 2**252 + 27742317777372353535851937790883648493


def _inv(x):
    return pow(x, _p - 2, _p)


_d = -121665 * _inv(121666) % _p
_raiz_m1 = pow(2, (_p - 1) // 4, _p)


def _sumar(P, Q):
    A, B = (P[1] - P[0]) * (Q[1] - Q[0]) % _p, (P[1] + P[0]) * (Q[1] + Q[0]) % _p
    C, D = 2 * P[3] * Q[3] * _d % _p, 2 * P[2] * Q[2] % _p
    E, F, G, H = B - A, D - C, D + C, B + A
    return (E * F, G * H, F * G, E * H)


def _multiplicar(s, P):
    Q = (0, 1, 1, 0)
    while s > 0:
        if s & 1:
            Q = _sumar(Q, P)
        P = _sumar(P, P)
        s >>= 1
    return Q


def _iguales(P, Q):
    return (P[0] * Q[2] - Q[0] * P[2]) % _p == 0 and (P[1] * Q[2] - Q[1] * P[2]) % _p == 0


def _x(y, signo):
    if y >= _p:
        return None
    x2 = (y * y - 1) * _inv(_d * y * y + 1)
    if x2 == 0:
        return None if signo else 0
    x = pow(x2, (_p + 3) // 8, _p)
    if (x * x - x2) % _p != 0:
        x = x * _raiz_m1 % _p
    if (x * x - x2) % _p != 0:
        return None
    if (x & 1) != signo:
        x = _p - x
    return x


_gy = 4 * _inv(5) % _p
_gx = _x(_gy, 0)
_G = (_gx, _gy, 1, _gx * _gy % _p)


def _comprimir(P):
    zinv = _inv(P[2])
    x, y = P[0] * zinv % _p, P[1] * zinv % _p
    return int.to_bytes(y | ((x & 1) << 255), 32, "little")


def _descomprimir(s):
    if len(s) != 32:
        return None
    y = int.from_bytes(s, "little")
    signo = y >> 255
    y &= (1 << 255) - 1
    x = _x(y, signo)
    return None if x is None else (x, y, 1, x * y % _p)


def _h(*partes):
    return int.from_bytes(hashlib.sha512(b"".join(partes)).digest(), "little") % _q


def _expandir(semilla):
    h = hashlib.sha512(semilla).digest()
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]


def publica_de(semilla: bytes) -> bytes:
    a, _ = _expandir(semilla)
    return _comprimir(_multiplicar(a, _G))


def firmar(semilla: bytes, mensaje: bytes) -> bytes:
    a, prefijo = _expandir(semilla)
    A = _comprimir(_multiplicar(a, _G))
    r = _h(prefijo, mensaje)
    R = _comprimir(_multiplicar(r, _G))
    s = (r + _h(R, A, mensaje) * a) % _q
    return R + int.to_bytes(s, 32, "little")


def verificar(publica: bytes, mensaje: bytes, firma: bytes) -> bool:
    if len(publica) != 32 or len(firma) != 64:
        return False
    A, R = _descomprimir(publica), _descomprimir(firma[:32])
    if A is None or R is None:
        return False
    s = int.from_bytes(firma[32:], "little")
    if s >= _q:
        return False
    h = _h(firma[:32], publica, mensaje)
    return _iguales(_multiplicar(s, _G), _sumar(R, _multiplicar(h, A)))


# ---------------------------------------------------------------- lo de BuildDesk


def mensaje(version: str, sha256: str, notas: str) -> bytes:
    """Lo que se firma: igual que `actualizar::mensaje` en el programa (versión, sha256 del zip y notas)."""
    return f"BuildDesk\n{version.strip()}\n{sha256.strip().lower()}\n{notas}".encode("utf-8")


def _sin_comentarios(texto: str) -> str:
    return next((l.strip() for l in texto.splitlines() if l.strip() and not l.lstrip().startswith("#")), "")


def leer_privada(carpeta: Path) -> bytes:
    """La semilla de 32 bytes de la llave privada de `carpeta` (sale con un mensaje claro si no está)."""
    ruta = Path(carpeta) / PRIVADA
    if not ruta.is_file():
        sys.exit(f"No está la llave para firmar ({ruta.name} en {ruta.parent.name}). Créela una vez con "
                 "«python -I tools\\llave_actualizar.py» y guarde una copia aparte.")
    semilla = base64.b64decode(_sin_comentarios(ruta.read_text(encoding="utf-8")))
    if len(semilla) != 32:
        sys.exit(f"{ruta.name} está dañada.")
    return semilla


def publica_del_programa() -> bytes:
    """La llave pública que va dentro del programa (vacía si todavía no se creó)."""
    linea = _sin_comentarios(EN_EL_PROGRAMA.read_text(encoding="utf-8"))
    return base64.b64decode(linea) if linea else b""


def crear(carpeta: Path, en_el_programa: bool):
    carpeta = Path(carpeta)
    if (carpeta / PRIVADA).exists():
        sys.exit(f"Ya existe una llave en {carpeta}: no se reemplaza (las copias instaladas dejarían de actualizarse).")
    carpeta.mkdir(parents=True, exist_ok=True)
    semilla = secrets.token_bytes(32)
    publica = base64.b64encode(publica_de(semilla)).decode()
    privada = carpeta / PRIVADA
    with open(privada, "x", encoding="utf-8", newline="\n") as f:
        f.write("# Llave PRIVADA para firmar las versiones de BuildDesk. No la comparta ni la suba a ningún lado.\n"
                "# Guarde una copia aparte: si se pierde, las copias instaladas ya no aceptan versiones nuevas.\n")
        f.write(base64.b64encode(semilla).decode() + "\n")
    (carpeta / PUBLICA).write_text(publica + "\n", encoding="utf-8", newline="\n")
    print(f"Llave creada en {carpeta}.")
    if en_el_programa:
        viejo = EN_EL_PROGRAMA.read_text(encoding="utf-8")
        comentarios = "".join(l + "\n" for l in viejo.splitlines() if l.lstrip().startswith("#"))
        EN_EL_PROGRAMA.write_text(comentarios + publica + "\n", encoding="utf-8", newline="\n")
        print(f"La llave pública quedó en {EN_EL_PROGRAMA.relative_to(REPO)}: guárdela en git antes de compilar.")
    print(f"Llave pública: {publica}")
    print("IMPORTANTE: guarde una copia de la llave privada en otro lugar (una USB guardada).")


def probar():
    """El primer ejemplo del RFC 8032 (7.1) y una firma de BuildDesk que se revisa con su pública."""
    semilla = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    assert publica_de(semilla).hex() == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    firma = firmar(semilla, b"")
    assert firma.hex() == ("e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e3970"
                           "1cf9b46bd25bf5f0595bbe24655141438e7a100b")
    m = mensaje("0.5.0", "ab" * 32, "Notas")
    f = firmar(semilla, m)
    assert verificar(publica_de(semilla), m, f)
    assert not verificar(publica_de(semilla), m + b"x", f)
    # 0.4.5: la edición -a firma su versión con el «-a»: la firma de una edición no sirve para la otra.
    m_a = mensaje("0.5.0-a", "ab" * 32, "Notas")
    assert not verificar(publica_de(semilla), m_a, f)
    assert verificar(publica_de(semilla), m_a, firmar(semilla, m_a))
    print("Ed25519: bien (RFC 8032).")


def main():
    # 0.4.5: siempre en UTF-8 (las tildes salían dañadas al pasar la salida a otro programa).
    for flujo in (sys.stdout, sys.stderr):
        flujo.reconfigure(encoding="utf-8", errors="replace")
    args = sys.argv[1:]
    if "--probar" in args:
        return probar()
    if "--carpeta" in args:
        i = args.index("--carpeta")
        if i + 1 >= len(args):
            sys.exit("Falta la carpeta después de --carpeta.")
        return crear(Path(args[i + 1]), en_el_programa=False)
    if args:
        sys.exit(__doc__)
    if publica_del_programa():
        sys.exit("El programa ya tiene una llave pública: no se crea otra (las copias instaladas dejarían de "
                 "actualizarse). Si de verdad se perdió la privada, borre a mano la línea de la llave en "
                 f"{EN_EL_PROGRAMA.relative_to(REPO)} y vuelva a correr esto.")
    os.makedirs(CARPETA, exist_ok=True)
    crear(CARPETA, en_el_programa=True)


if __name__ == "__main__":
    main()
