//! Panel > Equipos: todos los PCs con reportes, los ocultos y las alertas de nombres y series.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::{Extension, Form};
use serde::Deserialize;

use crate::auth::Identidad;
use crate::db::Fila;
use crate::equipos::{self, Alerta};
use crate::vista::{self, EnLista};
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, Estado};

const PAGINA: usize = 25;

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Filtro {
    /// Nombre, serie o tecnico.
    q: String,
    sala: String,
    /// Clase del estado: ok, f2, f1, error o sin (solo reporto en una ronda anterior).
    estado: String,
    /// "1" = ver los ocultos.
    ocultos: String,
    ver: Option<usize>,
}

struct Datos {
    f: Filtro,
    salas: Vec<(String, String)>,
    equipos: Vec<EnLista>,
    /// Cuantos calzan con los filtros.
    calzan: usize,
    total: usize,
    n_salas: usize,
    antiguos: usize,
    n_ocultos: usize,
    viendo_ocultos: bool,
    mas: Option<usize>,
    alertas: Vec<Alerta>,
    mensaje: String,
    mal: bool,
    /// Equipo recien ocultado o mostrado, para deshacer. El segundo valor es lo que hay que mandar.
    deshacer: Option<(String, bool)>,
}

impl Datos {
    fn filtrado(&self) -> bool {
        !(self.f.q.trim().is_empty() && self.f.sala.is_empty() && self.f.estado.is_empty())
    }
}

#[derive(Template)]
#[template(path = "admin_equipos.html")]
struct PaginaEquipos {
    comun: Comun,
    d: Datos,
}

#[derive(Template)]
#[template(path = "admin_equipos_datos.html")]
struct EquiposDatos {
    d: Datos,
}

/// `vigentes`: ejecuciones de la ronda actual. Aqui se ven tambien los equipos que solo reportaron en una anterior.
fn armar(filas: Vec<Fila>, vigentes: HashSet<String>, ocultos: BTreeSet<String>, descartadas: BTreeSet<String>, activa_min: i64, f: Filtro) -> Datos {
    let (escondidas, visibles): (Vec<Fila>, Vec<Fila>) = filas.into_iter().partition(|x| ocultos.contains(&x.equipo));
    let viendo_ocultos = f.ocultos == "1" && !ocultos.is_empty();
    let alertas = equipos::alertas(&visibles).into_iter().filter(|a| !descartadas.contains(&a.clave)).collect();
    let salas = vista::salas(&visibles, &[], activa_min);
    let pcs = || salas.iter().flat_map(|s| s.pcs.iter());
    let ultima = pcs().map(|p| equipos::version(&p.version)).max().unwrap_or_default();
    let (total, n_salas) = (pcs().count(), salas.len());
    let antiguos = pcs().filter(|p| equipos::version(&p.version) < ultima).count();
    let mostradas = if viendo_ocultos { vista::salas(&escondidas, &[], activa_min) } else { salas };
    let nombres = mostradas.iter().map(|s| (s.url_id.clone(), s.nombre.clone())).collect();
    let q = f.q.trim().to_lowercase();
    let mut lista: Vec<EnLista> = mostradas
        .into_iter()
        .filter(|s| f.sala.is_empty() || s.url_id == f.sala)
        .flat_map(|s| {
            let (sala, sala_url) = (s.nombre, s.url_id);
            s.pcs.into_iter().map(move |pc| EnLista { pc, sala: sala.clone(), sala_url: sala_url.clone() })
        })
        .map(|mut e| {
            if !viendo_ocultos && !vigentes.contains(&e.pc.run_id) {
                (e.pc.etiqueta, e.pc.clase) = ("Ronda anterior", "sin");
            }
            e
        })
        .filter(|e| f.estado.is_empty() || e.pc.clase == f.estado)
        .filter(|e| q.is_empty() || [&e.pc.equipo, &e.pc.serie, &e.pc.tecnico].iter().any(|t| t.to_lowercase().contains(&q)))
        .collect();
    let calzan = lista.len();
    let ver = f.ver.unwrap_or(PAGINA).clamp(PAGINA, 5000);
    lista.truncate(ver);
    Datos {
        f,
        salas: nombres,
        equipos: lista,
        calzan,
        total,
        n_salas,
        antiguos,
        n_ocultos: ocultos.len(),
        viendo_ocultos,
        mas: (calzan > ver).then_some(ver + PAGINA),
        alertas,
        mensaje: String::new(),
        mal: false,
        deshacer: None,
    }
}

async fn datos(st: &Arc<Estado>, f: Filtro) -> Result<Datos, Falla> {
    let (filas, vigentes, ocultos, descartadas) = con_db(st, |db| -> rusqlite::Result<_> {
        let vigentes = db.visibles()?.into_iter().map(|f| f.run_id).collect();
        Ok((db.ejecuciones()?, vigentes, equipos::ocultos(db)?, equipos::descartadas(db)?))
    })
    .await?;
    Ok(armar(filas, vigentes, ocultos, descartadas, st.cfg.activa_min, f))
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(f): Query<Filtro>) -> Pagina {
    let d = datos(&st, f).await?;
    Ok(Html(PaginaEquipos { comun: comun(&st, &id, "admin"), d }.render()?))
}

// Los filtros viajan con cada cambio, para volver a la misma lista. `flatten` no sirve con formularios que traen
// numeros, asi que van escritos.
#[derive(Deserialize)]
pub struct CambioOculto {
    equipo: String,
    ocultar: bool,
    #[serde(default)]
    q: String,
    #[serde(default)]
    sala: String,
    #[serde(default)]
    estado: String,
    #[serde(default)]
    ocultos: String,
}

pub async fn ocultar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<CambioOculto>) -> Pagina {
    let (quien, equipo) = (id.quien.clone(), c.equipo.clone());
    let r = con_db(&st, move |db| equipos::ocultar(db, &quien, &equipo, c.ocultar)).await?;
    let mut d = datos(&st, Filtro { q: c.q, sala: c.sala, estado: c.estado, ocultos: c.ocultos, ver: None }).await?;
    match r {
        Ok(m) => (d.mensaje, d.deshacer) = (m, Some((c.equipo, !c.ocultar))),
        Err(m) => (d.mensaje, d.mal) = (m, true),
    }
    Ok(Html(EquiposDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct Descarte {
    clave: String,
}

pub async fn descartar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<Descarte>) -> Pagina {
    let quien = id.quien.clone();
    let hecho = con_db(&st, move |db| -> rusqlite::Result<bool> {
        let Some(a) = equipos::alertas(&db.sin_ocultos()?).into_iter().find(|a| a.clave == c.clave) else { return Ok(false) };
        equipos::descartar(db, &quien, &a)?;
        Ok(true)
    })
    .await?;
    if !hecho {
        return Err(Falla(StatusCode::NOT_FOUND, "Esa alerta ya no existe.".into()));
    }
    let mut d = datos(&st, Filtro::default()).await?;
    d.mensaje = "Alerta descartada. Vuelve a aparecer solo si cambia algo.".into();
    Ok(Html(EquiposDatos { d }.render()?))
}
