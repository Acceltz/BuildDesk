-- 0030 · Versión 3.5: subetiquetas, carpetas que lee el Claude de cada etiqueta y la sesión de cada borrador del
-- Vigilante. NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en
-- todas las tablas.

-- 1. Subetiquetas (08-decisiones, n.º 400): una etiqueta puede tener subetiquetas («Cotizaciones» → «Empresa A»), y
--    una subetiqueta no tiene hijas (un solo nivel; lo cuida nucleo::etiquetas). NULL: etiqueta de primer nivel.
ALTER TABLE etiquetas ADD COLUMN madre_id TEXT REFERENCES etiquetas(id);
CREATE INDEX etiquetas_por_madre ON etiquetas (organizacion_id, madre_id);

-- Lo que tiene cada etiqueta contando sus subetiquetas, sin repetir filas: un chat con «Empresa A» está también
-- en «Cotizaciones» para filtrar (y para el Claude de la madre). Se usa en vez de `etiquetados` donde se filtra.
CREATE VIEW etiquetados_con_madre AS
    SELECT organizacion_id, etiqueta_id, objeto_tipo, objeto_id FROM etiquetados
    UNION
    SELECT x.organizacion_id, e.madre_id, x.objeto_tipo, x.objeto_id
    FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE e.madre_id IS NOT NULL;

-- Las etiquetas que tienen Claude: las de primer nivel con «Claude para esta etiqueta» prendido (claude_etiquetas,
-- 0025) y todas las subetiquetas de esas (cada una con su propia conversación; no tienen interruptor aparte: se
-- prenden y se apagan con su madre). Personal nunca.
CREATE VIEW claude_etiquetas_activas AS
    SELECT e.organizacion_id, e.id AS etiqueta_id FROM etiquetas e
    WHERE LOWER(e.nombre) <> 'personal'
      AND EXISTS (SELECT 1 FROM claude_etiquetas k
                  WHERE k.organizacion_id = e.organizacion_id AND k.etiqueta_id = COALESCE(e.madre_id, e.id));

-- Las etiquetas con el Vigilante: la que lo tiene prendido (claude_vigilante_etiquetas, 0029) o cuya madre lo tiene.
CREATE VIEW claude_vigilante_activas AS
    SELECT e.organizacion_id, e.id AS etiqueta_id FROM etiquetas e
    WHERE LOWER(e.nombre) <> 'personal'
      AND EXISTS (SELECT 1 FROM claude_vigilante_etiquetas v
                  WHERE v.organizacion_id = e.organizacion_id AND (v.etiqueta_id = e.id OR v.etiqueta_id = e.madre_id));

-- 2. Las carpetas del PC que el Claude de cada etiqueta o subetiqueta puede LEER (n.º 402; nunca escribir). La
--    madre lee también las de sus subetiquetas; una subetiqueta solo las suyas. Sin llave a etiquetas, como
--    claude_etiquetas: se cruza siempre con etiquetas, y al borrar la etiqueta se borran.
CREATE TABLE claude_etiqueta_carpetas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL,
    ruta             TEXT NOT NULL,   -- la carpeta completa, como la escogió el usuario
    creada           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, etiqueta_id, ruta)
);

-- 3. La sesión de Claude Code en que el Vigilante escribió un borrador (n.º 401): una nueva para cada borrador, para
--    abrirla con «Abrir en terminal» y ver cómo lo pensó. NULL en lo demás.
ALTER TABLE propuestas ADD COLUMN sesion TEXT;
