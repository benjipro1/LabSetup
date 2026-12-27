//! Panel > Archivos: los registros (.log) guardados.

use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::{Extension, Form};
use serde::Deserialize;

use crate::almacen;
use crate::archivos::{self, Registro};
use crate::auth::Identidad;
use crate::historial;
use crate::respaldo;
use crate::vista;
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, Estado};

const PAGINA: usize = 25;
const RESPALDO: &str = "Descargó un respaldo";
const RESPALDO_COMPLETO: &str = "Descargó un respaldo con los instaladores";

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Filtro {
    /// Nombre del equipo o del archivo.
    q: String,
    sala: String,
    /// F1, F2 o F3.
    fase: String,
    ver: Option<usize>,
}

struct Fila {
    r: Registro,
    tamano: String,
    recibido: String,
    hace: String,
    sala: String,
    fase: String,
    origen: &'static str,
}

struct Datos {
    f: Filtro,
    salas: Vec<(String, String)>,
    filas: Vec<Fila>,
    calzan: usize,
    total: usize,
    espacio: String,
    mas: Option<usize>,
    /// Plazo vigente y los que se pueden elegir (dias, texto).
    retencion: u32,
    plazos: Vec<(u32, String)>,
    /// Plazo pedido que borraria registros ahora mismo: (dias, texto, cuantos). Falta confirmarlo.
    por_confirmar: Option<(u32, String, i64)>,
    /// Cuando se descargo el ultimo respaldo.
    respaldo: String,
    /// Lo que ocupan los instaladores del pendrive (vacio = no hay).
    instaladores: String,
    mensaje: String,
    mal: bool,
}

#[derive(Template)]
#[template(path = "admin_archivos.html")]
struct PaginaArchivos {
    comun: Comun,
    d: Datos,
}

#[derive(Template)]
#[template(path = "admin_archivos_datos.html")]
struct ArchivosDatos {
    d: Datos,
}

fn registros(n: usize) -> String {
    if n == 1 { "1 registro".into() } else { format!("{n} registros") }
}

async fn datos(st: &Arc<Estado>, f: Filtro) -> Result<Datos, Falla> {
    let def = st.cfg.retencion_dias;
    let (todos, retencion, ultimo, instaladores) = con_db(st, move |db| -> rusqlite::Result<_> {
        let ultimo = historial::ultimo(db, RESPALDO)?.into_iter().chain(historial::ultimo(db, RESPALDO_COMPLETO)?).max_by(|a, b| a.cuando.cmp(&b.cuando));
        Ok((archivos::lista(db)?, archivos::retencion(db, def)?, ultimo, almacen::lista(db, "")?.iter().filter(|a| a.presente).map(|a| a.bytes).sum::<i64>()))
    })
    .await?;
    let nombre = |r: &Registro| match (r.sala_id.is_empty(), r.sala.is_empty()) {
        (true, _) => "Sin sala".to_string(),
        (_, true) => format!("Sala {}", r.sala_id),
        _ => r.sala.clone(),
    };
    let url = |r: &Registro| if r.sala_id.is_empty() { "_".to_string() } else { r.sala_id.clone() };
    let mut salas: Vec<(String, String)> = Vec::new();
    for r in &todos {
        if !salas.iter().any(|s| s.0 == url(r)) {
            salas.push((url(r), nombre(r)));
        }
    }
    salas.sort();
    let q = f.q.trim().to_lowercase();
    let calza = |r: &&Registro| {
        (f.sala.is_empty() || url(r) == f.sala)
            && (f.fase.is_empty() || r.fase == f.fase)
            && (q.is_empty() || r.equipo.to_lowercase().contains(&q) || r.archivo.to_lowercase().contains(&q))
    };
    let calzan = todos.iter().filter(calza).count();
    let ver = f.ver.unwrap_or(PAGINA).clamp(PAGINA, archivos::MAX_ELEGIDOS);
    let filas = todos
        .iter()
        .filter(calza)
        .take(ver)
        .map(|r| Fila {
            tamano: vista::tamano(r.bytes),
            recibido: vista::fecha(&r.recibido),
            hace: vista::hace(&r.recibido),
            sala: nombre(r),
            fase: vista::numero_fase(&r.fase).map(|n| n.to_string()).unwrap_or_else(|| "¿?".into()),
            origen: if r.origen == "api" { "El PC" } else { "Pendrive" },
            r: r.clone(),
        })
        .collect();
    let mut plazos: Vec<(u32, String)> = archivos::PLAZOS.iter().map(|p| (p.0, p.1.to_string())).collect();
    if !plazos.iter().any(|p| p.0 == retencion) {
        plazos.push((retencion, archivos::plazo(retencion)));
    }
    Ok(Datos {
        salas,
        filas,
        calzan,
        total: todos.len(),
        espacio: vista::tamano(todos.iter().map(|r| r.bytes).sum()),
        mas: (calzan > ver && ver < archivos::MAX_ELEGIDOS).then_some(ver + PAGINA),
        retencion,
        plazos,
        por_confirmar: None,
        respaldo: match ultimo {
            None => "Todavía no se ha descargado ninguno.".into(),
            Some(a) if a.quien.is_empty() => format!("El último, {}.", vista::hace(&a.cuando)),
            Some(a) => format!("El último, {}, por {}.", vista::hace(&a.cuando), a.nombre),
        },
        instaladores: if instaladores > 0 { vista::tamano(instaladores) } else { String::new() },
        mensaje: String::new(),
        mal: false,
        f,
    })
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(f): Query<Filtro>) -> Pagina {
    let d = datos(&st, f).await?;
    Ok(Html(PaginaArchivos { comun: comun(&st, &id, "admin"), d }.render()?))
}

#[derive(Deserialize)]
pub struct Elegidos {
    ids: String,
}

/// Descarga los elegidos en un .zip.
pub async fn zip(State(st): State<Arc<Estado>>, Query(e): Query<Elegidos>) -> Result<Response, Falla> {
    let ids = archivos::leer_ids(&e.ids).map_err(|m| Falla(StatusCode::UNPROCESSABLE_ENTITY, m))?;
    let regs = con_db(&st, move |db| -> rusqlite::Result<_> {
        Ok(archivos::elegidos(db, &ids)?.into_iter().map(|r| { let ruta = db.ruta_log(&r.sha); (r, ruta) }).collect::<Vec<_>>())
    })
    .await?;
    if regs.is_empty() {
        return Err(Falla(StatusCode::NOT_FOUND, "Esos registros ya no están guardados.".into()));
    }
    if regs.iter().map(|r| r.0.bytes).sum::<i64>() > archivos::MAX_ZIP {
        return Err(Falla(StatusCode::PAYLOAD_TOO_LARGE, "Son demasiados datos para una descarga (máximo 200 MB). Elige menos registros.".into()));
    }
    let datos = tokio::task::spawn_blocking(move || archivos::comprimir(&regs))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
        .map_err(|m| Falla(StatusCode::INTERNAL_SERVER_ERROR, m))?;
    let nombre = format!("labsetup-registros-{}.zip", chrono::Local::now().format("%Y%m%d-%H%M"));
    Ok(([(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nombre}\""))], datos).into_response())
}

#[derive(Deserialize)]
pub struct Borrado {
    ids: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    sala: String,
    #[serde(default)]
    fase: String,
}

pub async fn borrar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(b): Form<Borrado>) -> Pagina {
    let r = match archivos::leer_ids(&b.ids) {
        Ok(ids) => Ok(con_db(&st, move |db| archivos::borrar(db, &id.quien, &ids)).await?),
        Err(m) => Err(m),
    };
    let mut d = datos(&st, Filtro { q: b.q, sala: b.sala, fase: b.fase, ver: None }).await?;
    match r {
        Ok(1) => d.mensaje = "Se borró 1 registro.".into(),
        Ok(n) => d.mensaje = format!("Se borraron {}.", registros(n)),
        Err(m) => (d.mensaje, d.mal) = (m, true),
    }
    Ok(Html(ArchivosDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct CambioRetencion {
    dias: u32,
    /// "1" cuando ya acepto que se borren los vencidos.
    #[serde(default)]
    confirmar: String,
}

pub async fn retencion(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<CambioRetencion>) -> Pagina {
    let def = st.cfg.retencion_dias;
    let vigente = con_db(&st, move |db| archivos::retencion(db, def)).await?;
    if c.dias != vigente && !archivos::PLAZOS.iter().any(|p| p.0 == c.dias) {
        return Err(Falla(StatusCode::UNPROCESSABLE_ENTITY, "Ese plazo no existe.".into()));
    }
    let vencidos = con_db(&st, move |db| archivos::vencidos(db, c.dias)).await?;
    if vencidos > 0 && c.confirmar != "1" {
        let mut d = datos(&st, Filtro::default()).await?;
        d.por_confirmar = Some((c.dias, archivos::plazo(c.dias).to_lowercase(), vencidos));
        return Ok(Html(ArchivosDatos { d }.render()?));
    }
    let borrados = con_db(&st, move |db| -> rusqlite::Result<usize> {
        archivos::cambiar_retencion(db, &id.quien, def, c.dias)?;
        archivos::limpiar(db, def)
    })
    .await?;
    let mut d = datos(&st, Filtro::default()).await?;
    d.mensaje = format!("Los registros se guardan {}.", archivos::plazo(c.dias).to_lowercase());
    if borrados > 0 {
        d.mensaje += &format!(" Se {} {} por antigüedad.", if borrados == 1 { "borró" } else { "borraron" }, registros(borrados));
    }
    Ok(Html(ArchivosDatos { d }.render()?))
}

/// Uno a la vez: lee toda la base y todos los registros.
static RESPALDANDO: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Deserialize)]
pub struct QueRespaldar {
    /// "1" = tambien los instaladores del pendrive.
    #[serde(default)]
    instaladores: String,
}

/// Descarga un respaldo completo. Se va armando mientras se descarga.
pub async fn respaldo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Query(q): Query<QueRespaldar>) -> Result<Response, Falla> {
    let turno = RESPALDANDO.try_acquire().map_err(|_| Falla(StatusCode::CONFLICT, "Ya se está descargando un respaldo. Espera a que termine.".into()))?;
    let carpeta = st.cfg.datos.clone();
    let con_instaladores = q.instaladores == "1";
    let (base, dir_logs, instaladores) = con_db(&st, move |db| -> Result<_, String> {
        let base = respaldo::copiar_base(db, &carpeta)?;
        historial::anotar(&db.con, &id.quien, historial::ARCHIVOS, if con_instaladores { RESPALDO_COMPLETO } else { RESPALDO }).map_err(|e| e.to_string())?;
        let instaladores = if con_instaladores { almacen::lista(db, "").map_err(|e| e.to_string())? } else { vec![] };
        Ok((base, db.dir_logs.clone(), instaladores.iter().map(|a| db.ruta_archivo(&a.id)).collect::<Vec<_>>()))
    })
    .await
    .map_err(|m| Falla(StatusCode::INTERNAL_SERVER_ERROR, m))?;
    let (canal, cuerpo) = respaldo::canal();
    tokio::task::spawn_blocking(move || {
        let _turno = turno;
        let avisos = canal.avisos();
        let r = respaldo::escribir(canal, &base, &dir_logs, &instaladores);
        let _ = std::fs::remove_file(&base);
        if let Err(e) = r {
            eprintln!("[respaldo] no se completó: {e}");
            let _ = avisos.blocking_send(Err(e));
        }
    });
    let nombre = format!("labsetup-respaldo-{}.zip", chrono::Local::now().format("%Y%m%d-%H%M"));
    Ok((
        [(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nombre}\""))],
        axum::body::Body::from_stream(cuerpo),
    )
        .into_response())
}
