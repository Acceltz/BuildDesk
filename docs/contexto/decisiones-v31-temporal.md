# Decisiones de la versión 3.1: nada en la carpeta temporal de Windows

Pedido del usuario (2026-12-16): «no quiero nada en carpeta temporal del computador, revisa que no esté de esa manera».

- Lo que encontré: el programa solo usaba la carpeta temporal de Windows en un sitio a propósito (la copia cifrada del
  celular se abría en `%TEMP%\tablero-copia-celular`), pero además SQLite (tablas temporales del borrado y del
  conector), Claude y los programas que abre el Tablero escriben ahí por su cuenta.
- Decisión: al arrancar, `tablero-app.exe` y `tablero.exe` cambian `TMP` y `TEMP` de su propio proceso a
  `datos\temporal` (`Carpeta::usar_temporal_propia`, lo primero de `main`, antes de abrir hilos). Así todo lo temporal
  —SQLite, la copia del celular, Claude y lo que ellos abran— queda dentro de la carpeta de datos, sin tocar nada de
  Windows ni de otros programas. `tablero estado` no lo hace (no escribe nada) y si la carpeta de datos no existe
  tampoco (no la crea).
- La app, al abrir, borra de `datos\temporal` lo que lleva más de un día sin tocarse (lo que dejó un cierre a mitad);
  lo abierto por otro proceso se deja.
- Claude no puede leer `datos\temporal` (ahí puede estar la copia del celular ya descifrada): va en la lista de
  carpetas privadas de `programa::permisos`.
- La copia completa (exportar) y los respaldos no llevan `datos\temporal`.
- Las pruebas siguen usando carpetas temporales de Windows (son del desarrollo, no del programa instalado).
