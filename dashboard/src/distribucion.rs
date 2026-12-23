//! Distribucion de los puestos de una sala: filas, puestos a cada lado del pasillo, orden de los numeros y
//! puestos vacios. Se edita en la pagina de la sala y se guarda en el dashboard (no viaja en los reportes).
//! Quien ubica cada numero en su puesto es `static/sala.js`; aqui solo se valida y se guarda.

use serde::{Deserialize, Serialize};

pub const MAX_FILAS: i64 = 20;
pub const MAX_LADO: i64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orden {
    /// De izquierda a derecha en todas las filas.
    #[serde(rename = "id")]
    IzquierdaDerecha,
    /// De derecha a izquierda en todas las filas.
    #[serde(rename = "di")]
    DerechaIzquierda,
    /// Ida y vuelta: una fila hacia la derecha y la siguiente hacia la izquierda.
    #[serde(rename = "iv")]
    IdaVuelta,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Distribucion {
    pub filas: i64,
    /// Puestos a la izquierda y a la derecha del pasillo, mirando hacia la pizarra. 0 en un lado = sin pasillo.
    pub izq: i64,
    pub der: i64,
    pub orden: Orden,
    /// Puestos donde no hay equipo, como "fila-columna" desde 0 (ej. "0-3").
    #[serde(default)]
    pub vacios: Vec<String>,
}

impl Distribucion {
    /// Mientras nadie indique la distribucion: una cuadricula por numero.
    pub fn por_defecto(total: i64) -> Distribucion {
        let total = total.clamp(1, MAX_FILAS * MAX_LADO * 2);
        let ancho = ((total + MAX_FILAS - 1) / MAX_FILAS).max(6);
        Distribucion { filas: (total + ancho - 1) / ancho, izq: ancho - ancho / 2, der: ancho / 2, orden: Orden::IzquierdaDerecha, vacios: vec![] }
    }

    /// "5 filas, 4 y 3 puestos" (o "4 filas de 5 puestos" sin pasillo).
    pub fn resumen(&self) -> String {
        let filas = if self.filas == 1 { "1 fila".to_string() } else { format!("{} filas", self.filas) };
        if self.izq == 0 || self.der == 0 {
            format!("{filas} de {} puestos", self.izq + self.der)
        } else {
            format!("{filas}, {} y {} puestos", self.izq, self.der)
        }
    }

    /// Revisa los valores y que quepan los `total` equipos. Devuelve la distribucion lista para guardar.
    pub fn validar(mut self, total: i64) -> Result<Distribucion, String> {
        if !(1..=MAX_FILAS).contains(&self.filas) {
            return Err(format!("Las filas deben ser entre 1 y {MAX_FILAS}."));
        }
        if !(0..=MAX_LADO).contains(&self.izq) || !(0..=MAX_LADO).contains(&self.der) || self.izq + self.der == 0 {
            return Err(format!("Cada lado puede tener entre 0 y {MAX_LADO} puestos, y debe haber al menos uno."));
        }
        let ancho = self.izq + self.der;
        let mut vacios: Vec<(i64, i64)> = Vec::new();
        for v in &self.vacios {
            let p = v.split_once('-').and_then(|(f, c)| Some((f.parse::<i64>().ok()?, c.parse::<i64>().ok()?)));
            match p {
                // Los que quedaron fuera al achicar la sala se descartan
                Some((f, c)) if f >= 0 && c >= 0 => {
                    if f < self.filas && c < ancho {
                        vacios.push((f, c));
                    }
                }
                _ => return Err(format!("Puesto vacío no válido: «{}».", v.chars().take(20).collect::<String>())),
            }
        }
        vacios.sort_unstable();
        vacios.dedup();
        let faltan = total - (self.filas * ancho - vacios.len() as i64);
        if faltan > 0 {
            return Err(if faltan == 1 { format!("Falta 1 puesto para los {total} equipos.") } else { format!("Faltan {faltan} puestos para los {total} equipos.") });
        }
        self.vacios = vacios.iter().map(|(f, c)| format!("{f}-{c}")).collect();
        Ok(self)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn d(filas: i64, izq: i64, der: i64, vacios: &[&str]) -> Distribucion {
        Distribucion { filas, izq, der, orden: Orden::IzquierdaDerecha, vacios: vacios.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn por_defecto_siempre_cabe() {
        for total in [0, 1, 6, 7, 30, 35, 120, 121, 399, 400] {
            let x = Distribucion::por_defecto(total);
            assert!(x.clone().validar(total).is_ok(), "{total}: {x:?}");
        }
    }

    #[test]
    fn valida_puestos() {
        assert!(d(5, 4, 3, &[]).validar(35).is_ok());
        assert_eq!(d(5, 4, 3, &["0-3"]).validar(35).unwrap_err(), "Falta 1 puesto para los 35 equipos.");
        assert_eq!(d(4, 4, 3, &[]).validar(35).unwrap_err(), "Faltan 7 puestos para los 35 equipos.");
        // Repetidos y fuera de la sala no cuentan
        assert_eq!(d(5, 4, 4, &["4-7", "4-7", "9-0"]).validar(35).unwrap().vacios, vec!["4-7"]);
        assert!(d(5, 4, 3, &["x"]).validar(10).is_err());
        assert!(d(0, 4, 3, &[]).validar(0).is_err());
        assert!(d(5, 0, 0, &[]).validar(0).is_err());
        assert!(d(5, 11, 0, &[]).validar(0).is_err());
    }

    #[test]
    fn formato_json() {
        assert_eq!((d(5, 4, 3, &[]).resumen(), d(1, 5, 0, &[]).resumen()), ("5 filas, 4 y 3 puestos".into(), "1 fila de 5 puestos".into()));
        let j = r#"{"filas":5,"izq":4,"der":3,"orden":"iv","vacios":["0-3"]}"#;
        let x: Distribucion = serde_json::from_str(j).unwrap();
        assert_eq!(x.orden, Orden::IdaVuelta);
        assert_eq!(serde_json::to_string(&x).unwrap(), j);
        assert!(serde_json::from_str::<Distribucion>(r#"{"filas":5,"izq":4,"der":3,"orden":"otro"}"#).is_err());
    }
}
