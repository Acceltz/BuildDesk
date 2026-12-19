//! 0.4.4 (agente «claude»): «Pensando…» con lo que Claude va haciendo, para que nadie crea que no hace nada en las
//! tareas largas. Sale de los `tool_use` de `stream-json` (`programa::describir`), en español sencillo, con solo el
//! nombre del archivo, y junta lo seguido del mismo tipo («Leyendo 3 archivos», «Buscando en 3 carpetas»,
//! «Preparando 5 mensajes»). Cada paso cuenta (el contador de la pantalla).
//!
//! Lo de los agentes y el Vigilante, que corren en el servicio dentro de la app, queda en memoria ([`anotar`],
//! [`en_curso`]) para que su vista lo muestre; nada se guarda en la base.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;

/// El nombre amable de una herramienta del conector de BuildDesk (lo que se ve mientras Claude la usa).
pub fn amable(herramienta: &str) -> String {
    match herramienta {
        "correos" | "leer_correo" | "buscar" => "Revisando correos de trabajo",
        "chats" | "leer_chat" | "mensajes" => "Leyendo chats de WhatsApp",
        "archivos_del_chat" | "leer_archivo" => "Leyendo archivos de los chats",
        "anotar_archivo" => "Anotando el resumen de un archivo",
        "pendientes" => "Mirando lo pendiente",
        "contratos" => "Mirando los contratos",
        "personas" => "Buscando personas",
        "etiquetas" => "Mirando las etiquetas",
        "nota" => "Leyendo la nota del chat",
        "proponer" => "Preparando una propuesta",
        "desplegar_agente" => "Abriendo un agente",
        "agentes" => "Mirando cómo van los agentes",
        "crear_lista" | "agregar_a_lista" | "listas" | "lista" => "Armando una lista",
        "lista_mensaje" => "Preparando un mensaje",
        "enviar" => "Preparando un mensaje",
        "ajustes" | "acciones" => "Mirando los ajustes",
        "mostrar" => "Abriéndole lo pedido",
        "borrar" => "Preguntándole antes de borrar",
        "cambiar_etiqueta" | "etiquetar" => "Ordenando etiquetas",
        "cambiar_correos" => "Ordenando correos",
        "cambiar_chats" => "Ordenando chats",
        "cambiar_etiqueta_claude" | "cambiar_ajuste" => "Ajustando BuildDesk",
        _ => "Consultando BuildDesk",
    }
    .to_string()
}

/// Lo que se junta de lo seguido: el plural (con {n}) del grupo de un paso.
fn grupo(paso: &str) -> Option<&'static str> {
    let empieza = |p: &str| paso.starts_with(p);
    Some(if empieza("Leyendo la página") {
        "Leyendo {n} páginas"
    } else if empieza("Leyendo archivos de") {
        "Leyendo archivos de los chats ({n})"
    } else if empieza("Leyendo chats") {
        "Leyendo chats de WhatsApp ({n})"
    } else if empieza("Leyendo ") {
        "Leyendo {n} archivos"
    } else if empieza("Escribiendo ") {
        "Escribiendo {n} archivos"
    } else if empieza("Cambiando ") {
        "Cambiando {n} archivos"
    } else if empieza("Buscando en internet") {
        "Buscando en internet ({n} búsquedas)"
    } else if empieza("Buscando archivos") || empieza("Buscando «") {
        "Buscando en {n} carpetas"
    } else if empieza("Preparando un mensaje") {
        "Preparando {n} mensajes"
    } else if empieza("Revisando correos") {
        "Revisando correos de trabajo ({n})"
    } else {
        return None;
    })
}

/// Cómo va una respuesta: cuántos pasos y lo que se ve ahora.
#[derive(Debug, Default, Clone)]
pub struct Progreso {
    pub pasos: u32,
    grupo: Option<&'static str>,
    seguidos: u32,
    pub texto: String,
}

impl Progreso {
    /// Suma un paso (lo que dice `programa::describir`) y devuelve lo que se ve.
    pub fn sumar(&mut self, paso: &str) -> String {
        self.pasos += 1;
        let grupo = grupo(paso);
        if grupo.is_some() && grupo == self.grupo {
            self.seguidos += 1;
        } else {
            self.seguidos = 1;
        }
        self.grupo = grupo;
        self.texto = match grupo {
            Some(g) if self.seguidos > 1 => g.replace("{n}", &self.seguidos.to_string()),
            _ => paso.to_string(),
        };
        self.texto.clone()
    }
}

/// Lo que hace un agente o el Vigilante ahora, para su vista.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EnCurso {
    /// `agente:<id>` o `vigilante:<etiqueta>`.
    pub clave: String,
    pub texto: String,
    pub pasos: u32,
    /// Desde hace cuántos segundos trabaja.
    pub segundos: u64,
}

struct Vivo {
    progreso: Progreso,
    desde: Instant,
}

static VIVOS: Mutex<Option<HashMap<String, Vivo>>> = Mutex::new(None);

/// Empieza (o vuelve a empezar) lo de `clave`: «Pensando…».
pub fn empezar(clave: &str) {
    if let Ok(mut v) = VIVOS.lock() {
        v.get_or_insert_with(HashMap::new).insert(
            clave.to_string(),
            Vivo {
                progreso: Progreso {
                    texto: "Pensando…".into(),
                    ..Default::default()
                },
                desde: Instant::now(),
            },
        );
    }
}

/// Un paso de lo de `clave`.
pub fn anotar(clave: &str, paso: &str) {
    if let Ok(mut v) = VIVOS.lock()
        && let Some(x) = v.get_or_insert_with(HashMap::new).get_mut(clave)
    {
        x.progreso.sumar(paso);
    }
}

/// Terminó (bien o mal): ya no se muestra.
pub fn terminar(clave: &str) {
    if let Ok(mut v) = VIVOS.lock()
        && let Some(m) = v.as_mut()
    {
        m.remove(clave);
    }
}

/// Lo que está en curso ahora.
pub fn en_curso() -> Vec<EnCurso> {
    let Ok(v) = VIVOS.lock() else {
        return Vec::new();
    };
    let mut l: Vec<EnCurso> = v
        .iter()
        .flatten()
        .map(|(clave, x)| EnCurso {
            clave: clave.clone(),
            texto: x.progreso.texto.clone(),
            pasos: x.progreso.pasos,
            segundos: x.desde.elapsed().as_secs(),
        })
        .collect();
    l.sort_by(|a, b| a.clave.cmp(&b.clave));
    l
}

/// Mientras vive, lo de `clave` está en curso; al soltarse (terminó, falló o se detuvo) deja de estarlo.
pub struct Mientras(String);

impl Mientras {
    pub fn de(clave: String) -> Self {
        empezar(&clave);
        Self(clave)
    }

    pub fn paso(&self, texto: String) {
        anotar(&self.0, &texto);
    }
}

impl Drop for Mientras {
    fn drop(&mut self) {
        terminar(&self.0);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_seguido_del_mismo_tipo_se_junta_y_cada_paso_cuenta() {
        let mut p = Progreso::default();
        assert_eq!(p.sumar("Leyendo acta-12.pdf"), "Leyendo acta-12.pdf");
        assert_eq!(p.sumar("Leyendo informe.docx"), "Leyendo 2 archivos");
        assert_eq!(p.sumar("Leyendo plano.pdf"), "Leyendo 3 archivos");
        assert_eq!(
            p.sumar("Buscando «acta» en archivos"),
            "Buscando «acta» en archivos"
        );
        assert_eq!(
            p.sumar("Buscando archivos «*.pdf»"),
            "Buscando en 2 carpetas"
        );
        assert_eq!(
            p.sumar("Escribiendo informe.docx"),
            "Escribiendo informe.docx"
        );
        for _ in 0..5 {
            p.sumar(&amable("enviar"));
        }
        assert_eq!(p.texto, "Preparando 5 mensajes");
        assert_eq!(p.pasos, 11);
        assert_eq!(p.sumar(&amable("correos")), "Revisando correos de trabajo");
        // Una página no es un archivo del PC.
        let mut q = Progreso::default();
        q.sumar("Leyendo la página https://x.example");
        assert_eq!(
            q.sumar("Leyendo la página https://y.example"),
            "Leyendo 2 páginas"
        );
        assert_eq!(q.sumar("Leyendo acta.pdf"), "Leyendo acta.pdf");
    }

    #[test]
    fn lo_de_los_agentes_se_ve_mientras_trabajan() {
        let clave = "agente:prueba-progreso".to_string();
        {
            let m = Mientras::de(clave.clone());
            let ahora = en_curso().into_iter().find(|e| e.clave == clave).unwrap();
            assert_eq!((ahora.texto.as_str(), ahora.pasos), ("Pensando…", 0));
            m.paso("Leyendo acta.pdf".into());
            m.paso("Leyendo informe.pdf".into());
            let ahora = en_curso().into_iter().find(|e| e.clave == clave).unwrap();
            assert_eq!(
                (ahora.texto.as_str(), ahora.pasos),
                ("Leyendo 2 archivos", 2)
            );
        }
        assert!(en_curso().iter().all(|e| e.clave != clave));
    }
}
