# Decisiones de la versión 3.1: las pruebas borran su carpeta

Pedido del usuario (2026-12-16): «Las pruebas del Tablero están dejando carpetas .tmp* con copias de tablero.db en la
carpeta Temp de Windows. Ya hay 16.845, unos 26 GB. Arregla las pruebas para que borren su carpeta al terminar, borra
las que quedaron».

- Causa: `tempfile::tempdir()` borra su carpeta al soltarla, pero en Windows no puede si algo la tiene abierta (la base
  SQLite todavía se está cerrando, un `tablero.exe` hijo) y calla el error.
- Decisión: paquete `crates/pruebas` (solo para las pruebas, no va en el programa): `::pruebas::carpeta()` crea la
  carpeta de cada prueba dentro de `%TEMP%\tablero-pruebas`; si al soltarla no se puede borrar, se anota y un
  PowerShell sin ventana la borra cuando termina el proceso de pruebas (reintenta unos segundos por si un hijo tarda en
  soltarla). Lo de corridas cortadas a mitad (más de un día) se borra la próxima vez.
- Se escribe `::pruebas::` (con `::` delante) porque varios archivos tienen su propio `mod pruebas`.
- La prueba `todas_las_pruebas_usan_esta_carpeta` falla si alguien vuelve a usar `tempfile::tempdir()` o
  `tempfile::TempDir`.
- Comprobado: después de `cargo test --workspace` (479 pruebas) la carpeta `tablero-pruebas` queda vacía y no aparece
  ninguna `.tmp*`. Se borraron las 16.845 que había (unos 23 GB liberados en C:); todas eran de pruebas del Tablero.
