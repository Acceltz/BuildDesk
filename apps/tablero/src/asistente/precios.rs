//! Versión 0.4.3: el precio público de cada modelo de Claude, en un solo lugar, para el «equivaldría a US$ X» del
//! panel de uso. El usuario paga una suscripción: no se le cobra esto; es solo para dar una idea del tamaño.
//!
//! Sale de la página oficial de precios (platform.claude.com/docs/en/about-claude/pricing) el día de [`FECHA`]. Si
//! Anthropic cambia un precio o saca un modelo, se cambia aquí (y la fecha). Un modelo que no está sale como «sin
//! precio conocido».

/// Cuándo se copiaron los precios.
pub const FECHA: &str = "2026-12-18";

/// Precio en dólares por millón de tokens: entrada, escritura en caché de 5 minutos, de 1 hora, lectura de caché y
/// salida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Precio {
    pub entrada: f64,
    pub escritura_5m: f64,
    pub escritura_1h: f64,
    pub lectura: f64,
    pub salida: f64,
}

const fn p(
    entrada: f64,
    escritura_5m: f64,
    escritura_1h: f64,
    lectura: f64,
    salida: f64,
) -> Precio {
    Precio {
        entrada,
        escritura_5m,
        escritura_1h,
        lectura,
        salida,
    }
}

/// [modelo, precio]. Claude Haiku 5.5 cambia de precio con más de 100.000 tokens de entrada ([`HAIKU_55_GRANDE`]).
const PRECIOS: &[(&str, Precio)] = &[
    ("claude-fable-5-2", p(8.0, 10.0, 16.0, 0.20, 40.0)),
    ("claude-mythos-5-2", p(8.0, 10.0, 16.0, 0.20, 40.0)),
    ("claude-fable-5-1", p(10.0, 12.5, 20.0, 0.25, 50.0)),
    ("claude-mythos-5-1", p(10.0, 12.5, 20.0, 0.25, 50.0)),
    ("claude-fable-5", p(10.0, 12.5, 20.0, 1.0, 50.0)),
    ("claude-mythos-5", p(10.0, 12.5, 20.0, 1.0, 50.0)),
    ("claude-opus-5-5", p(4.0, 5.0, 8.0, 0.20, 20.0)),
    ("claude-opus-5", p(5.0, 6.25, 10.0, 0.50, 25.0)),
    ("claude-opus-4-8", p(5.0, 6.25, 10.0, 0.50, 25.0)),
    ("claude-opus-4-7", p(5.0, 6.25, 10.0, 0.50, 25.0)),
    ("claude-opus-4-6", p(5.0, 6.25, 10.0, 0.50, 25.0)),
    ("claude-opus-4-5", p(5.0, 6.25, 10.0, 0.50, 25.0)),
    ("claude-opus-4-1", p(15.0, 18.75, 30.0, 1.50, 75.0)),
    ("claude-opus-4", p(15.0, 18.75, 30.0, 1.50, 75.0)),
    ("claude-sonnet-5-5", p(2.0, 2.5, 4.0, 0.10, 10.0)),
    ("claude-sonnet-5", p(2.0, 2.5, 4.0, 0.20, 10.0)),
    ("claude-sonnet-4-6", p(3.0, 3.75, 6.0, 0.30, 15.0)),
    ("claude-sonnet-4-5", p(3.0, 3.75, 6.0, 0.30, 15.0)),
    ("claude-sonnet-4", p(3.0, 3.75, 6.0, 0.30, 15.0)),
    ("claude-haiku-5-5", p(0.10, 0.125, 0.20, 0.01, 0.50)),
    ("claude-haiku-4-5", p(1.0, 1.25, 2.0, 0.10, 5.0)),
];

/// Claude Haiku 5.5 con más de 100.000 tokens de entrada en el pedido (contando lo de la caché).
const HAIKU_55_GRANDE: Precio = p(0.50, 0.625, 1.0, 0.05, 2.50);
/// Desde cuántos tokens de entrada un pedido a Claude Haiku 5.5 es «grande».
pub const HAIKU_55_LIMITE: i64 = 100_000;

/// El modelo sin fecha ni marcas: `claude-opus-4-5-20251101` → `claude-opus-4-5`; `claude-opus-5-5[1m]` →
/// `claude-opus-5-5`.
pub fn base(modelo: &str) -> &str {
    let m = modelo.trim();
    let m = m.split('[').next().unwrap_or(m);
    match m.rsplit_once('-') {
        Some((antes, fecha)) if fecha.len() == 8 && fecha.bytes().all(|b| b.is_ascii_digit()) => {
            antes
        }
        _ => m,
    }
}

/// El precio de un modelo (`grande`: el pedido pasó de [`HAIKU_55_LIMITE`] tokens de entrada). `None`: sin precio
/// conocido.
pub fn de(modelo: &str, grande: bool) -> Option<Precio> {
    let b = base(modelo);
    if b == "claude-haiku-5-5" && grande {
        return Some(HAIKU_55_GRANDE);
    }
    PRECIOS.iter().find(|(m, _)| *m == b).map(|(_, p)| *p)
}

/// Tokens de un grupo de mensajes del mismo modelo.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    pub entrada: i64,
    pub salida: i64,
    /// Toda la escritura en caché (la de 5 minutos y la de 1 hora).
    pub escritura: i64,
    /// La parte de `escritura` que fue a la caché de 1 hora.
    pub escritura_1h: i64,
    pub lectura: i64,
}

impl Tokens {
    pub fn total(&self) -> i64 {
        self.entrada + self.salida + self.escritura + self.lectura
    }
}

/// Lo que costaría en dólares con el precio público. `None`: modelo sin precio conocido.
pub fn costo(modelo: &str, grande: bool, t: &Tokens) -> Option<f64> {
    let p = de(modelo, grande)?;
    let escritura_1h = t.escritura_1h.clamp(0, t.escritura);
    let millon = 1_000_000.0;
    Some(
        (t.entrada as f64 * p.entrada
            + (t.escritura - escritura_1h) as f64 * p.escritura_5m
            + escritura_1h as f64 * p.escritura_1h
            + t.lectura as f64 * p.lectura
            + t.salida as f64 * p.salida)
            / millon,
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_precio_sale_del_modelo_sin_fecha_y_uno_desconocido_no_tiene() {
        assert_eq!(base("claude-opus-4-5-20251101"), "claude-opus-4-5");
        assert_eq!(base("claude-opus-5-5[1m]"), "claude-opus-5-5");
        assert_eq!(base("claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(de("claude-opus-4-5-20251101", false).unwrap().entrada, 5.0);
        assert_eq!(de("claude-opus-4", false).unwrap().entrada, 15.0);
        assert!(de("<synthetic>", false).is_none());
        assert!(de("otro-modelo", false).is_none());
        // Un millón de cada uno en Opus 5.5: 4 + 20 + 0,2 + (medio millón a 5 y medio a 8 = 6,5).
        let t = Tokens {
            entrada: 1_000_000,
            salida: 1_000_000,
            escritura: 1_000_000,
            escritura_1h: 500_000,
            lectura: 1_000_000,
        };
        let c = costo("claude-opus-5-5", false, &t).unwrap();
        assert!((c - 30.7).abs() < 1e-9, "{c}");
        // Haiku 5.5 grande cuesta más.
        assert!(
            costo("claude-haiku-5-5", true, &t).unwrap()
                > costo("claude-haiku-5-5", false, &t).unwrap()
        );
        assert_eq!(t.total(), 4_000_000);
    }
}
