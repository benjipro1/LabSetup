//! Quien hizo cada equipo. El nombre lo elige la persona en el PC al empezar cada fase (`tecnico` en el reporte);
//! `pendriveDe` es quien preparo el pendrive. Se junta por nombre: es lo unico que manda el PC.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::response::Html;
use axum::Extension;
use chrono::{DateTime, Local, TimeZone, Utc};
use serde::Deserialize;
use serde_json::Value;

use crate::auth::Identidad;
use crate::db::Fila;
use crate::vista::{self, EstadoPc};
use crate::web::{comun, Comun, Pagina};
use crate::{con_db, Estado};

pub const SIN_NOMBRE: &str = "Sin nombre";

/// De quien es el pendrive con que se hizo. Vacio en los reportes de antes de la 2.1.
pub fn pendrive_de(contenido: &str) -> String {
    serde_json::from_str::<Value>(contenido).ok().and_then(|v| v["pendriveDe"].as_str().map(|s| s.trim().to_string())).unwrap_or_default()
}

fn nombre(f: &Fila) -> &str {
    if f.tecnico.is_empty() { SIN_NOMBRE } else { &f.tecnico }
}

pub struct Trabajo {
    pub equipo: String,
    pub sala: String,
    pub sala_url: String,
    pub fase: &'static str,
    pub etiqueta: &'static str,
    pub clase: &'static str,
    pub cuando: String,
    /// "Propio", "De ..." o vacio si el reporte no lo dice (antes de la 2.1).
    pub pendrive: String,
}

pub struct Persona {
    pub nombre: String,
    pub equipos: usize,
    /// Equipos en que termino bien cada fase.
    pub fases: [usize; 3],
    /// Ejecuciones que terminaron con error o cortadas.
    pub errores: usize,
    pub salas: String,
    pub ultimo: String,
    pub hace: String,
    /// De lo mas reciente a lo mas antiguo.
    pub trabajos: Vec<Trabajo>,
}

fn sala(f: &Fila) -> (String, String) {
    match (f.sala_id.is_empty(), f.sala_nombre.is_empty()) {
        (true, _) => ("Sin sala".into(), "_".into()),
        (_, true) => (format!("Sala {}", f.sala_id), f.sala_id.clone()),
        _ => (f.sala_nombre.clone(), f.sala_id.clone()),
    }
}

/// `filas` viene de lo mas reciente a lo mas antiguo. Primero quien hizo mas equipos.
pub fn personas<'a>(filas: impl IntoIterator<Item = &'a Fila>) -> Vec<Persona> {
    let mut orden: Vec<&str> = Vec::new();
    let mut por: HashMap<&str, Vec<&Fila>> = HashMap::new();
    for f in filas {
        let n = nombre(f);
        por.entry(n).or_insert_with(|| { orden.push(n); Vec::new() }).push(f);
    }
    let mut v: Vec<Persona> = orden
        .into_iter()
        .map(|n| {
            let suyas = &por[n];
            let distintos = |c: &dyn Fn(&Fila) -> bool| suyas.iter().filter(|f| c(f)).map(|f| f.equipo.as_str()).collect::<BTreeSet<_>>().len();
            Persona {
                nombre: n.into(),
                equipos: distintos(&|_| true),
                fases: ["F1", "F2", "F3"].map(|x| distintos(&|f| f.fase == x && f.resultado == "ok")),
                errores: suyas.iter().filter(|f| f.resultado != "ok").count(),
                salas: suyas.iter().map(|f| sala(f).0).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", "),
                ultimo: vista::fecha(&suyas[0].momento),
                hace: vista::hace(&suyas[0].momento),
                trabajos: suyas
                    .iter()
                    .map(|f| {
                        let (sala, sala_url) = sala(f);
                        let e = EstadoPc::de(f);
                        let p = pendrive_de(&f.contenido);
                        Trabajo {
                            equipo: f.equipo.clone(),
                            sala,
                            sala_url,
                            fase: match f.fase.as_str() {
                                "F1" => "Fase 1",
                                "F2" => "Fase 2",
                                "F3" => "Verificación",
                                _ => "Sin fase",
                            },
                            etiqueta: match (e, f.resultado.as_str()) {
                                (_, "cortado") => "Cortado",
                                (EstadoPc::Error, _) => "Con error",
                                _ => "Bien",
                            },
                            clase: if e == EstadoPc::Error { "error" } else { "ok" },
                            cuando: vista::fecha(&f.momento),
                            pendrive: if p.is_empty() { p } else if p == f.tecnico { "Propio".into() } else { format!("De {p}") },
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    v.sort_by(|a, b| b.equipos.cmp(&a.equipos).then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase())));
    v
}

/// Desde cuando cuenta un periodo. None = todo.
fn desde(periodo: &str) -> Option<DateTime<Utc>> {
    match periodo {
        "hoy" => Local::now().date_naive().and_hms_opt(0, 0, 0).and_then(|d| Local.from_local_datetime(&d).earliest()).map(|d| d.with_timezone(&Utc)),
        "7" => Some(Utc::now() - chrono::Duration::days(7)),
        "todo" => None,
        _ => Some(Utc::now() - chrono::Duration::days(30)),
    }
}

fn vale(f: &Fila, desde: Option<DateTime<Utc>>) -> bool {
    desde.is_none_or(|d| DateTime::parse_from_rfc3339(&f.momento).is_ok_and(|m| m >= d))
}

const PERIODOS: [(&str, &str); 4] = [("hoy", "Hoy"), ("7", "Últimos 7 días"), ("30", "Últimos 30 días"), ("todo", "Todo")];

#[derive(Deserialize, Default)]
pub struct Filtro {
    #[serde(default)]
    periodo: String,
    #[serde(default)]
    sala: String,
}

#[derive(Template)]
#[template(path = "admin_trabajo.html")]
struct Pantalla {
    comun: Comun,
    personas: Vec<Persona>,
    periodos: [(&'static str, &'static str); 4],
    salas: Vec<(String, String)>,
    periodo: String,
    sala: String,
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(f): Query<Filtro>) -> Pagina {
    let filas = con_db(&st, |db| db.sin_ocultos()).await?;
    let mut salas: Vec<(String, String)> = Vec::new();
    for f in &filas {
        let (n, u) = sala(f);
        if !salas.iter().any(|s| s.0 == u) {
            salas.push((u, n));
        }
    }
    salas.sort_by(|a, b| a.1.cmp(&b.1));
    let periodo = PERIODOS.iter().find(|p| p.0 == f.periodo).map_or("30", |p| p.0).to_string();
    let d = desde(&periodo);
    let personas = personas(filas.iter().filter(|x| vale(x, d) && (f.sala.is_empty() || sala(x).1 == f.sala)));
    Ok(Html(Pantalla { comun: comun(&st, &id, "admin"), personas, periodos: PERIODOS, salas, periodo, sala: f.sala }.render()?))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::vista::pruebas::fila;

    #[test]
    fn cuenta_por_persona() {
        let de = |quien: &str, mut f: Fila| { f.tecnico = quien.into(); f };
        let mut prestado = de("Beto", fila("PC3", "alumno", "F2", "ok", 1));
        prestado.contenido = r#"{"pendriveDe":"Ana"}"#.into();
        let filas = vec![
            prestado,
            de("Ana", fila("PC1", "alumno", "F2", "ok", 2)),
            de("Ana", fila("PC1", "alumno", "F2", "errores", 3)),
            de("Ana", fila("PC1", "alumno", "F1", "ok", 4)),
            de("Ana", fila("PC2", "alumno", "F1", "ok", 5)),
            de("", fila("PC4", "alumno", "F3", "ok", 60 * 24 * 40)),
        ];
        let p = personas(&filas);
        assert_eq!(p.iter().map(|x| (x.nombre.as_str(), x.equipos, x.fases, x.errores)).collect::<Vec<_>>(), [("Ana", 2, [2, 1, 0], 1), ("Beto", 1, [0, 1, 0], 0), (SIN_NOMBRE, 1, [0, 0, 1], 0)]);
        assert_eq!((p[1].trabajos[0].pendrive.as_str(), p[0].trabajos[0].pendrive.as_str()), ("De Ana", ""));
        assert_eq!(p[0].trabajos.iter().map(|t| t.etiqueta).collect::<Vec<_>>(), ["Bien", "Con error", "Bien", "Bien"]);
        assert_eq!(filas.iter().filter(|f| vale(f, desde("30"))).count(), 5);
        assert_eq!(filas.iter().filter(|f| vale(f, desde("todo"))).count(), 6);
        assert!(desde("hoy").unwrap() <= Utc::now() && desde("hoy").unwrap() > Utc::now() - chrono::Duration::hours(26));
    }
}
