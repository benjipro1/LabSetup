//! Panel > Salas: agregar las que no empiezan todavia, quitarlas si no tienen reportes e iniciar rondas.

use std::sync::Arc;

use askama::Template;
use axum::extract::State;
use axum::response::Html;
use axum::{Extension, Form};
use serde::Deserialize;

use crate::auth::Identidad;
use crate::salas::{self, Conocida};
use crate::vista;
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, Estado};

struct Fila {
    id: String,
    url: String,
    nombre: String,
    prefijo: String,
    avance: String,
    total: usize,
    distribucion: String,
    ronda: String,
    /// Tiene reportes vigentes: se puede empezar otra ronda.
    reportes: usize,
    /// Agregada a mano y sin reportes: se puede quitar.
    manual: bool,
}

/// Lo escrito en el formulario, para no perderlo si hay un error.
#[derive(Deserialize, Default)]
pub struct Nueva {
    nombre: String,
    id: String,
    prefijo: String,
    cantidad: String,
}

struct Datos {
    salas: Vec<Fila>,
    nueva: Nueva,
    abierto: bool,
    mensaje: String,
    mal: bool,
    /// Ronda recien iniciada, para deshacerla.
    deshacer: Option<i64>,
}

#[derive(Template)]
#[template(path = "admin_salas.html")]
struct PaginaSalas {
    comun: Comun,
    d: Datos,
}

#[derive(Template)]
#[template(path = "admin_salas_datos.html")]
struct SalasDatos {
    d: Datos,
}

fn solo_dia(t: &str) -> String {
    vista::fecha(t).split(' ').next().unwrap_or_default().to_string()
}

async fn datos(st: &Arc<Estado>) -> Result<Datos, Falla> {
    let (filas, conocidas, dist, rondas, primeros) = con_db(st, |db| -> rusqlite::Result<_> {
        Ok((db.visibles()?, salas::conocidas(db)?, db.distribuciones()?, salas::rondas(db)?, salas::primeros(db)?))
    })
    .await?;
    let mut lista: Vec<Fila> = vista::salas(&filas, &conocidas, st.cfg.activa_min)
        .into_iter()
        .map(|s| Fila {
            avance: if s.pcs.is_empty() { "0%".into() } else { format!("{}%, {} de {}", s.pct, s.n_verif, s.total) },
            total: s.total,
            distribucion: dist.get(&s.id).map(|d| d.resumen()).unwrap_or_else(|| "Por número".into()),
            ronda: match (rondas.get(&s.id), primeros.get(&s.id)) {
                (Some(r), _) => format!("{}, desde {}", r.numero + 1, solo_dia(&r.desde)),
                (None, Some(p)) => format!("1, desde {}", solo_dia(p)),
                _ => "Sin reportes".into(),
            },
            reportes: s.pcs.len(),
            manual: conocidas.iter().any(|c| c.manual && c.id == s.id),
            url: s.url_id,
            nombre: s.nombre,
            prefijo: s.prefijo,
            id: s.id,
        })
        .collect();
    lista.sort_by(|a, b| (a.id.is_empty(), &a.id).cmp(&(b.id.is_empty(), &b.id)));
    Ok(Datos { salas: lista, nueva: Nueva::default(), abierto: false, mensaje: String::new(), mal: false, deshacer: None })
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let d = datos(&st).await?;
    Ok(Html(PaginaSalas { comun: comun(&st, &id, "admin"), d }.render()?))
}

pub async fn agregar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(n): Form<Nueva>) -> Pagina {
    let c = Conocida { id: n.id.clone(), nombre: n.nombre.clone(), prefijo: n.prefijo.clone(), cantidad: n.cantidad.trim().parse().unwrap_or(0), manual: true };
    // Revisar y guardar va junto: dos personas podrian agregar la misma a la vez
    let r = con_db(&st, move |db| -> rusqlite::Result<Result<Conocida, String>> {
        let otras: Vec<_> = vista::salas(&db.ejecuciones()?, &salas::conocidas(db)?, 0).into_iter().filter(|s| !s.id.is_empty()).map(|s| (s.id, s.nombre, s.prefijo)).collect();
        match salas::validar(c, &otras) {
            Ok(c) => salas::agregar(db, &id.quien, &c).map(|_| Ok(c)),
            Err(m) => Ok(Err(m)),
        }
    })
    .await?;
    let mut d = datos(&st).await?;
    match r {
        Ok(c) => d.mensaje = format!("{} agregada. Ya aparece en el inicio en 0%.", c.nombre),
        Err(m) => (d.mensaje, d.mal, d.nueva, d.abierto) = (m, true, n, true),
    }
    Ok(Html(SalasDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct Cual {
    id: String,
}

pub async fn quitar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<Cual>) -> Pagina {
    let r = con_db(&st, move |db| salas::quitar(db, &id.quien, &c.id)).await?;
    let mut d = datos(&st).await?;
    match r {
        Some(n) => d.mensaje = format!("{n} ya no aparece."),
        None => (d.mensaje, d.mal) = ("Esa sala no se puede quitar: ya tiene reportes.".into(), true),
    }
    Ok(Html(SalasDatos { d }.render()?))
}

pub async fn ronda(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<Cual>) -> Pagina {
    let sala = datos(&st).await?.salas.into_iter().find(|s| s.id == c.id && !s.id.is_empty() && s.reportes > 0);
    let Some(s) = sala else {
        let mut d = datos(&st).await?;
        (d.mensaje, d.mal) = ("Esa sala no tiene reportes en la ronda actual.".into(), true);
        return Ok(Html(SalasDatos { d }.render()?));
    };
    let nombre = s.nombre.clone();
    let ronda = con_db(&st, move |db| salas::nueva_ronda(db, &id.quien, &s.id, &s.nombre)).await?;
    let mut d = datos(&st).await?;
    (d.mensaje, d.deshacer) = (format!("Ronda nueva en {nombre}. La sala parte en 0%."), Some(ronda));
    Ok(Html(SalasDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct CualRonda {
    ronda: i64,
}

pub async fn deshacer(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<CualRonda>) -> Pagina {
    let r = con_db(&st, move |db| salas::deshacer_ronda(db, &id.quien, c.ronda)).await?;
    let mut d = datos(&st).await?;
    (d.mensaje, d.mal) = match r {
        Ok(m) => (m, false),
        Err(m) => (m, true),
    };
    Ok(Html(SalasDatos { d }.render()?))
}
