//! Pantallas: avance por sala, detalle de sala y de PC, logs, subir registros, exportar y entrada.

use std::sync::Arc;

use askama::Template;
use axum::body::Bytes;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form, Json};
use serde::Deserialize;

use crate::auth::{self, Identidad};
use crate::db::Fila;
use crate::distribucion::Distribucion;
use crate::exportar;
use crate::historial;
use crate::ingesta::{self, Ingreso, IngresoLog};
use crate::personas;
use crate::reporte;
use crate::salas::{self, Conocida};
use crate::vista::{self, EnLista, Evento, Item, PasoVista, Puesto, Resumen, SalaVista};
use crate::{con_db, Estado, VERSION};

// ------------------------------------------------------------------ comun

pub struct Comun {
    pub titulo: String,
    pub identidad: String,
    /// Como se muestra la persona: su nombre o, si no tiene, su correo.
    pub nombre: String,
    pub admin: bool,
    /// Entro con su cuenta: puede configurar salas.
    pub persona: bool,
    pub modo: String,
    pub version: &'static str,
    pub seccion: &'static str,
    pub con_salir: bool,
    /// Cambia con el contenido de los estilos y scripts: tras actualizar, el navegador no usa los antiguos.
    pub recursos: &'static str,
}

fn recursos() -> &'static str {
    static HUELLA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HUELLA.get_or_init(|| reporte::sha256_hex(concat!(include_str!("../static/app.css"), include_str!("../static/app.js"), include_str!("../static/sala.js"), include_str!("../static/archivos.js"), include_str!("../static/subidas.js"), include_str!("../static/kit.js"), include_str!("../static/configurar.js"), include_str!("../static/pendrive.js"), include_str!("../static/importar.js")).as_bytes())[..10].to_string())
}

pub fn comun(st: &Estado, id: &Option<Extension<Identidad>>, seccion: &'static str) -> Comun {
    Comun {
        titulo: st.cfg.titulo.clone(),
        identidad: id.as_ref().map(|i| i.0.quien.clone()).unwrap_or_default(),
        nombre: id.as_ref().map(|i| if i.0.nombre.is_empty() { i.0.quien.clone() } else { i.0.nombre.clone() }).unwrap_or_default(),
        admin: id.as_ref().is_some_and(|i| i.0.admin),
        persona: id.as_ref().is_some_and(|i| i.0.es_persona()),
        modo: st.cfg.modo(),
        version: VERSION,
        seccion,
        con_salir: st.cfg.usuario.is_some(),
        recursos: recursos(),
    }
}

/// Error que se muestra como pagina.
pub struct Falla(pub StatusCode, pub String);

impl IntoResponse for Falla {
    fn into_response(self) -> Response {
        let t = PaginaError { titulo: if self.0 == StatusCode::FORBIDDEN { "Sin acceso" } else { "No se pudo mostrar" }, mensaje: self.1, recursos: recursos() };
        (self.0, Html(t.render().unwrap_or_else(|e| e.to_string()))).into_response()
    }
}

impl From<rusqlite::Error> for Falla {
    fn from(e: rusqlite::Error) -> Falla {
        Falla(StatusCode::INTERNAL_SERVER_ERROR, format!("Error de la base de datos: {e}"))
    }
}

impl From<askama::Error> for Falla {
    fn from(e: askama::Error) -> Falla {
        Falla(StatusCode::INTERNAL_SERVER_ERROR, format!("Error al mostrar la página: {e}"))
    }
}

fn no_existe(que: &str) -> Falla {
    Falla(StatusCode::NOT_FOUND, format!("No existe {que}."))
}

pub type Pagina = Result<Html<String>, Falla>;

#[derive(Template)]
#[template(path = "error.html")]
struct PaginaError {
    titulo: &'static str,
    mensaje: String,
    recursos: &'static str,
}

/// Lo que cuenta en las salas, y las salas que se muestran aunque no tengan reportes vigentes.
async fn vigentes(st: &Arc<Estado>) -> Result<(Vec<Fila>, Vec<Conocida>), Falla> {
    Ok(con_db(st, |db| -> rusqlite::Result<_> { Ok((db.visibles()?, salas::conocidas(db)?)) }).await?)
}

// ------------------------------------------------------------------ avance

#[derive(Deserialize, Default)]
pub struct FiltroAvance {
    /// "" (todas), "activas" o "error".
    #[serde(default)]
    f: String,
    /// Busqueda de sala o equipo: manda sobre `f`.
    #[serde(default)]
    q: String,
}

/// Lo que se actualiza solo en el inicio (`/fragmento/avance`).
struct DatosAvance {
    /// Va como fragmento de htmx: los filtros, que estan fuera, se reemplazan aparte.
    parcial: bool,
    f: &'static str,
    q: String,
    hay: bool,
    en_vivo: bool,
    r: Resumen,
    salas: Vec<SalaVista>,
    /// Con error (si se pidio verlos) o los que calzan con la busqueda.
    lista: Vec<EnLista>,
    lista_total: usize,
    eventos: Vec<Evento>,
}

const MAX_LISTA: usize = 20;

fn datos_avance((filas, conocidas): &(Vec<Fila>, Vec<Conocida>), st: &Estado, p: FiltroAvance) -> DatosAvance {
    let todas = vista::salas(filas, conocidas, st.cfg.activa_min);
    let r = vista::resumen(&todas, filas, st.cfg.activa_min);
    let q = p.q.trim().chars().take(60).collect::<String>();
    let f = match (q.is_empty(), p.f.as_str()) {
        (true, "activas") => "activas",
        (true, "error") => "error",
        _ => "",
    };
    let mut lista = if !q.is_empty() {
        vista::buscar_equipos(&todas, &q)
    } else if f == "error" {
        vista::con_error(&todas)
    } else {
        vec![]
    };
    let hay = !todas.is_empty();
    let salas = todas
        .into_iter()
        .filter(|s| match f {
            _ if !q.is_empty() => vista::sala_calza(s, &q) || lista.iter().any(|e| e.sala_url == s.url_id),
            "activas" => s.activa,
            "error" => s.n_error > 0,
            _ => true,
        })
        .collect();
    let lista_total = lista.len();
    lista.truncate(MAX_LISTA);
    DatosAvance { parcial: false, f, q, hay, en_vivo: st.cfg.token.is_some(), r, salas, lista, lista_total, eventos: vista::actividad(filas, 8) }
}

#[derive(Template)]
#[template(path = "avance.html")]
struct Avance {
    comun: Comun,
    d: DatosAvance,
}

#[derive(Template)]
#[template(path = "avance_fragmento.html")]
struct AvanceFragmento {
    d: DatosAvance,
}

pub async fn avance(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(p): Query<FiltroAvance>) -> Pagina {
    let d = datos_avance(&vigentes(&st).await?, &st, p);
    Ok(Html(Avance { comun: comun(&st, &id, "avance"), d }.render()?))
}

pub async fn avance_fragmento(State(st): State<Arc<Estado>>, Query(p): Query<FiltroAvance>) -> Pagina {
    let mut d = datos_avance(&vigentes(&st).await?, &st, p);
    d.parcial = true;
    Ok(Html(AvanceFragmento { d }.render()?))
}

// ------------------------------------------------------------------ sala

/// Lo que se actualiza solo en la pagina de una sala (`/fragmento/sala/{id}`).
struct DatosSala {
    s: SalaVista,
    puestos: Vec<Puesto>,
    /// PC del profesor y equipos cuyo nombre no calza con la sala.
    otros: Vec<Puesto>,
    distribucion: String,
    guardada: bool,
    /// Se puede editar en Configurar.
    configurada: bool,
    /// (direccion, nombre) de todas las salas, para cambiar de una a otra.
    salas: Vec<(String, String)>,
}

impl DatosSala {
    /// Hay equipos (que no son el del profesor) cuyo nombre no calza con los numeros de la sala.
    fn con_otros(&self) -> bool {
        self.otros.iter().any(|p| p.pc.as_ref().is_some_and(|pc| pc.tipo != "profesor"))
    }
    /// Todos los equipos, en el orden de la tabla.
    fn listas(&self) -> [&Vec<Puesto>; 2] {
        [&self.otros, &self.puestos]
    }
    /// Clave en la pagina de un numero sin datos (los que tienen datos usan su nombre).
    fn clave_sin(&self, n: &i64) -> String {
        format!("n{n}")
    }
    fn contadores(&self) -> [(&'static str, &'static str); 3] {
        [("filas", "Filas"), ("izq", "Puestos a la izquierda"), ("der", "Puestos a la derecha")]
    }
}

#[derive(Template)]
#[template(path = "sala.html")]
struct PaginaSala {
    comun: Comun,
    d: DatosSala,
}

#[derive(Template)]
#[template(path = "sala_datos.html")]
struct SalaDatos {
    d: DatosSala,
}

async fn datos_sala(st: &Arc<Estado>, sala: &str) -> Result<DatosSala, Falla> {
    let id = if sala == "_" { String::new() } else { sala.to_string() };
    let (filas, conocidas, dist, configurada) = con_db(st, move |db| -> rusqlite::Result<_> {
        Ok((db.visibles()?, salas::conocidas(db)?, db.distribucion(&id)?, crate::config_salas::una(db, &id)?.is_some()))
    })
    .await?;
    let salas = vista::salas(&filas, &conocidas, st.cfg.activa_min);
    let nombres: Vec<_> = salas.iter().map(|s| (s.url_id.clone(), s.nombre.clone())).collect();
    let s = salas
        .into_iter()
        .find(|s| s.url_id == sala)
        .ok_or_else(|| no_existe(&format!("la sala {sala} (todavía no llega ningún reporte de ella)")))?;
    let (puestos, otros) = vista::puestos(&s);
    let guardada = dist.is_some();
    let d = dist.unwrap_or_else(|| Distribucion::por_defecto(s.mapa));
    Ok(DatosSala { s, puestos, otros, distribucion: serde_json::to_string(&d).unwrap_or_default(), guardada, configurada, salas: nombres })
}

pub async fn sala(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(sala): Path<String>) -> Pagina {
    let d = datos_sala(&st, &sala).await?;
    Ok(Html(PaginaSala { comun: comun(&st, &id, "avance"), d }.render()?))
}

pub async fn sala_fragmento(State(st): State<Arc<Estado>>, Path(sala): Path<String>) -> Pagina {
    let d = datos_sala(&st, &sala).await?;
    Ok(Html(SalaDatos { d }.render()?))
}

/// Guarda la distribucion (JSON). Exigir JSON evita que otra pagina la cambie con un formulario.
pub async fn guardar_distribucion(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(sala): Path<String>, Json(nueva): Json<Distribucion>) -> Response {
    let mal = |c: StatusCode, m: String| (c, Json(serde_json::json!({ "error": m }))).into_response();
    let d = match datos_sala(&st, &sala).await {
        Ok(d) => d,
        Err(Falla(c, m)) => return mal(c, m),
    };
    if d.s.mapa == 0 {
        return mal(StatusCode::UNPROCESSABLE_ENTITY, "Esta sala no tiene equipos numerados.".into());
    }
    let nueva = match nueva.validar(d.s.mapa) {
        Ok(n) => n,
        Err(m) => return mal(StatusCode::UNPROCESSABLE_ENTITY, m),
    };
    let (sala_id, sala, por) = (d.s.id.clone(), d.s.nombre.clone(), id.map(|i| i.0.quien).unwrap_or_default());
    println!("[sala] distribución de {sala_id}: {} filas, {} + {} puestos", nueva.filas, nueva.izq, nueva.der);
    match con_db(&st, move |db| db.guardar_distribucion(&sala_id, &sala, &nueva, &por)).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => mal(StatusCode::INTERNAL_SERVER_ERROR, format!("Error de la base de datos: {e}")),
    }
}

// ------------------------------------------------------------------ equipo

pub struct EjecVista {
    pub run_id: String,
    pub revision: i64,
    pub revisiones: i64,
    pub anteriores: String,
    pub fase: String,
    pub resultado: String,
    pub clase: &'static str,
    pub tipo: String,
    pub tecnico: String,
    pub pendrive_de: String,
    pub inicio: String,
    pub duracion: String,
    pub hace: String,
    pub version: String,
    pub origen: String,
    pub recibido: String,
    pub sala_nombre: String,
    pub sala_url: String,
    pub equipo_anterior: String,
    pub serie: String,
    pub errores: i64,
    pub avisos: i64,
    pub modulos: Vec<Item>,
    pub programas: Vec<Item>,
    pub pasos: Vec<PasoVista>,
    pub log_archivo: String,
    pub log_sha: String,
    pub log_tamano: String,
    /// "ok", "falta" o "borrado"
    pub log_estado: &'static str,
    pub abierta: bool,
}

#[derive(Template)]
#[template(path = "equipo.html")]
struct PaginaEquipo {
    comun: Comun,
    equipo: String,
    sala_nombre: String,
    sala_url: String,
    estado: String,
    clase: &'static str,
    ejecuciones: Vec<EjecVista>,
}

pub async fn equipo(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(nombre): Path<String>) -> Pagina {
    let nombre = nombre.to_uppercase();
    let n = nombre.clone();
    let (filas, revs) = con_db(&st, move |db| -> rusqlite::Result<_> {
        let filas = db.ejecuciones_de_equipo(&n)?;
        let mut revs = Vec::new();
        for f in &filas {
            revs.push(if f.revisiones > 1 { db.revisiones(&f.run_id)? } else { vec![] });
        }
        Ok((filas, revs))
    })
    .await?;
    let Some(ultima) = filas.first() else { return Err(no_existe(&format!("el equipo {nombre} (todavía no llega ningún reporte suyo)"))) };
    let estado = vista::EstadoPc::de(ultima);
    let sala_de = |f: &Fila| if f.sala_id.is_empty() { ("Sin sala".to_string(), "_".to_string()) } else { (if f.sala_nombre.is_empty() { format!("Sala {}", f.sala_id) } else { f.sala_nombre.clone() }, f.sala_id.clone()) };
    let (sala_nombre, sala_url) = filas.iter().find(|f| !f.sala_id.is_empty()).map(sala_de).unwrap_or_else(|| sala_de(ultima));
    let ejecuciones = filas
        .iter()
        .zip(revs)
        .enumerate()
        .map(|(i, (f, revs))| {
            let (sn, su) = sala_de(f);
            EjecVista {
                run_id: f.run_id.clone(),
                revision: f.revision,
                revisiones: f.revisiones,
                anteriores: revs
                    .iter()
                    .filter(|r| r.0 != f.revision)
                    .map(|r| format!("revisión {} ({}, recibida {})", r.0, r.2, vista::fecha(&r.1)))
                    .collect::<Vec<_>>()
                    .join("; "),
                fase: if f.fase.is_empty() { "¿?".into() } else { f.fase.clone() },
                resultado: f.resultado.clone(),
                clase: vista::clase(&f.resultado),
                tipo: f.tipo_equipo.clone(),
                tecnico: f.tecnico.clone(),
                pendrive_de: personas::pendrive_de(&f.contenido),
                inicio: vista::fecha(if f.inicio.is_empty() { &f.momento } else { &f.inicio }),
                duracion: vista::duracion(&f.inicio, &f.fin),
                hace: vista::hace(&f.momento),
                version: f.version.clone(),
                origen: if f.origen == "api" { "enviado por el PC".into() } else { "subido a mano".into() },
                recibido: vista::fecha(&f.recibido),
                sala_nombre: sn,
                sala_url: su,
                equipo_anterior: f.equipo_anterior.clone(),
                serie: f.serie.clone(),
                errores: f.errores,
                avisos: f.avisos,
                modulos: vista::modulos(&f.contenido),
                programas: vista::programas(&f.contenido),
                pasos: vista::pasos(&f.contenido),
                log_archivo: f.log_archivo.clone(),
                log_sha: f.log_sha256.clone(),
                log_tamano: vista::tamano(f.log_bytes),
                log_estado: match &f.log_estado {
                    None => "falta",
                    Some(None) => "ok",
                    Some(Some(_)) => "borrado",
                },
                abierta: i == 0,
            }
        })
        .collect();
    Ok(Html(
        PaginaEquipo {
            comun: comun(&st, &id, "avance"),
            equipo: nombre,
            sala_nombre,
            sala_url,
            estado: if ultima.resultado == "cortado" { "Cortado".into() } else { estado.etiqueta().into() },
            clase: estado.clase(),
            ejecuciones,
        }
        .render()?,
    ))
}

// ------------------------------------------------------------------ logs

#[derive(Template)]
#[template(path = "log.html")]
struct PaginaLog {
    comun: Comun,
    nombre: String,
    sha: String,
    equipo: String,
    tamano: String,
    texto: String,
}

fn sha_valido(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

async fn leer_log(st: &Arc<Estado>, sha: &str) -> Result<(String, String, Vec<u8>), Falla> {
    let sha = sha.to_lowercase();
    if !sha_valido(&sha) {
        return Err(no_existe("ese registro"));
    }
    let s = sha.clone();
    let (estado, nombre, equipo, ruta) = con_db(st, move |db| -> rusqlite::Result<_> {
        Ok((db.estado_log(&s)?, db.nombre_log(&s)?, db.ejecucion_de_log(&s)?, db.ruta_log(&s)))
    })
    .await?;
    match estado {
        None => Err(no_existe("ese registro: todavía no se ha subido")),
        Some(Some(fecha)) => Err(Falla(StatusCode::GONE, format!("Ese registro se borró el {}. El reporte del equipo se conserva.", vista::fecha(&fecha)))),
        Some(None) => {
            let datos = tokio::fs::read(&ruta).await.map_err(|e| Falla(StatusCode::INTERNAL_SERVER_ERROR, format!("No se pudo leer el registro: {e}")))?;
            Ok((nombre.unwrap_or_else(|| format!("{sha}.log")), equipo.map(|e| e.0).unwrap_or_default(), datos))
        }
    }
}

pub async fn ver_log(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(sha): Path<String>) -> Pagina {
    let (nombre, equipo, datos) = leer_log(&st, &sha).await?;
    Ok(Html(
        PaginaLog {
            comun: comun(&st, &id, "avance"),
            nombre,
            sha: sha.to_lowercase(),
            equipo,
            tamano: vista::tamano(datos.len() as i64),
            texto: reporte::log_a_texto(&datos),
        }
        .render()?,
    ))
}

pub fn nombre_descarga(n: &str) -> String {
    n.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect()
}

pub async fn descargar_log(State(st): State<Arc<Estado>>, Path(sha): Path<String>) -> Result<Response, Falla> {
    let (nombre, _, datos) = leer_log(&st, &sha).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", nombre_descarga(&nombre))),
        ],
        datos,
    )
        .into_response())
}

// ------------------------------------------------------------------ subir registros

pub struct ResultadoArchivo {
    pub archivo: String,
    pub estado: &'static str,
    pub clase: &'static str,
    pub detalle: String,
    pub enlace: String,
}

#[derive(Template)]
#[template(path = "subir.html")]
struct PaginaSubir {
    comun: Comun,
    hay: bool,
    resultados: Vec<ResultadoArchivo>,
    resumen: String,
    ignorados: usize,
}

#[derive(Template)]
#[template(path = "subir_resultado.html")]
struct SubirResultado {
    hay: bool,
    resultados: Vec<ResultadoArchivo>,
    resumen: String,
    ignorados: usize,
}

pub async fn subir_form(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    Ok(Html(PaginaSubir { comun: comun(&st, &id, "subir"), hay: false, resultados: vec![], resumen: String::new(), ignorados: 0 }.render()?))
}

fn procesar(db: &crate::db::Db, archivos: Vec<(String, Bytes)>) -> (Vec<ResultadoArchivo>, usize) {
    let mut res = Vec::new();
    let mut ignorados = 0;
    let ext = |n: &str| n.rsplit('.').next().unwrap_or("").to_lowercase();
    // Primero los reportes, para que los .log encuentren a su reporte
    let (mut jsons, mut logs): (Vec<_>, Vec<_>) = archivos.into_iter().filter(|(n, _)| {
        let e = ext(n);
        let sirve = e == "json" || e == "log";
        if !sirve {
            ignorados += 1;
        }
        sirve
    }).partition(|(n, _)| ext(n) == "json");
    jsons.sort_by(|a, b| a.0.cmp(&b.0));
    logs.sort_by(|a, b| a.0.cmp(&b.0));
    for (archivo, datos) in jsons {
        let r = match ingesta::json_subido(db, &datos) {
            Ok(Ingreso::Nuevo { equipo, con_log }) => ResultadoArchivo {
                archivo,
                estado: "Nuevo",
                clase: "ok",
                detalle: format!("Reporte de {equipo}{}", if con_log { " con su registro" } else { "" }),
                enlace: format!("/equipo/{equipo}"),
            },
            Ok(Ingreso::YaExiste { equipo, log_guardado }) => ResultadoArchivo {
                archivo,
                estado: "Ya estaba",
                clase: "igual",
                detalle: format!("Reporte de {equipo}{}", if log_guardado { "; se guardó su registro" } else { "" }),
                enlace: format!("/equipo/{equipo}"),
            },
            Err(e) => ResultadoArchivo { archivo, estado: "Rechazado", clase: "error", detalle: e.motivo, enlace: String::new() },
        };
        res.push(r);
    }
    for (archivo, datos) in logs {
        let r = match ingesta::log_suelto(db, &datos) {
            Ok(IngresoLog::Guardado { equipo, fase }) => ResultadoArchivo {
                archivo,
                estado: "Nuevo",
                clase: "ok",
                detalle: format!("Registro de {equipo} ({fase})"),
                enlace: format!("/equipo/{equipo}"),
            },
            Ok(IngresoLog::YaExiste { equipo }) => ResultadoArchivo {
                archivo,
                estado: "Ya estaba",
                clase: "igual",
                detalle: if equipo.is_empty() { "Registro".into() } else { format!("Registro de {equipo}") },
                enlace: if equipo.is_empty() { String::new() } else { format!("/equipo/{equipo}") },
            },
            Ok(IngresoLog::Borrado) => ResultadoArchivo {
                archivo,
                estado: "Ya estaba",
                clase: "igual",
                detalle: "Ese registro ya se borró antes; no se vuelve a guardar".into(),
                enlace: String::new(),
            },
            Ok(IngresoLog::SinReporte) => ResultadoArchivo {
                archivo,
                estado: "Sin reporte",
                clase: "aviso",
                detalle: "No hay ningún reporte de este registro. Sube también su .json (carpeta logs\\reportes del pendrive).".into(),
                enlace: String::new(),
            },
            Err(e) => ResultadoArchivo { archivo, estado: "Rechazado", clase: "error", detalle: e.motivo, enlace: String::new() },
        };
        res.push(r);
    }
    (res, ignorados)
}

pub async fn subir(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, cab: HeaderMap, mut multipart: Multipart) -> Result<Response, Falla> {
    let mut archivos = Vec::new();
    loop {
        match multipart.next_field().await {
            Ok(Some(campo)) => {
                let nombre = campo.file_name().unwrap_or("").to_string();
                let datos = campo.bytes().await.map_err(|e| Falla(StatusCode::BAD_REQUEST, format!("No se pudo leer «{nombre}»: {e}")))?;
                if !nombre.is_empty() && !datos.is_empty() {
                    archivos.push((nombre, datos));
                }
            }
            Ok(None) => break,
            Err(e) => return Err(Falla(StatusCode::BAD_REQUEST, format!("No se pudieron recibir los archivos: {e}"))),
        }
    }
    let total = archivos.len();
    let (resultados, ignorados) = con_db(&st, move |db| procesar(db, archivos)).await;
    let cuenta = |c: &str| resultados.iter().filter(|r| r.clase == c).count();
    let resumen = format!(
        "{} archivo(s) revisados: {} nuevo(s), {} ya estaban, {} sin reporte y {} rechazado(s).",
        total - ignorados,
        cuenta("ok"),
        cuenta("igual"),
        cuenta("aviso"),
        cuenta("error")
    );
    println!("[subir] {resumen}");
    let nuevos = cuenta("ok");
    if nuevos > 0 {
        let quien = id.as_ref().map(|i| i.0.quien.clone()).unwrap_or_default();
        let que = if nuevos == 1 { "Subió 1 archivo del pendrive".to_string() } else { format!("Subió {nuevos} archivos del pendrive") };
        con_db(&st, move |db| historial::anotar(&db.con, &quien, historial::ARCHIVOS, &que)).await?;
    }
    let hay = true;
    if cab.contains_key("hx-request") {
        return Ok(Html(SubirResultado { hay, resultados, resumen, ignorados }.render()?).into_response());
    }
    Ok(Html(PaginaSubir { comun: comun(&st, &id, "subir"), hay, resultados, resumen, ignorados }.render()?).into_response())
}

// ------------------------------------------------------------------ exportar

#[derive(Template)]
#[template(path = "exportar.html")]
struct PaginaExportar {
    comun: Comun,
    salas: Vec<SalaVista>,
}

pub async fn exportar_pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let (filas, conocidas) = vigentes(&st).await?;
    let salas = vista::salas(&filas, &conocidas, st.cfg.activa_min);
    Ok(Html(PaginaExportar { comun: comun(&st, &id, "exportar"), salas }.render()?))
}

#[derive(Deserialize)]
pub struct FiltroSala {
    sala: Option<String>,
}

pub async fn exportar(State(st): State<Arc<Estado>>, Path(archivo): Path<String>, Query(q): Query<FiltroSala>) -> Result<Response, Falla> {
    // Equipos: como va la ronda actual. Ejecuciones: todo lo que ha corrido, tambien en rondas anteriores.
    let (filas, todas) = con_db(&st, |db| -> rusqlite::Result<_> { Ok((db.visibles()?, db.sin_ocultos()?)) }).await?;
    let sala = q.sala.filter(|s| !s.is_empty());
    let id_sala = sala.as_deref().map(|s| if s == "_" { "" } else { s });
    let salas = vista::salas(&filas, &[], st.cfg.activa_min);
    let pcs: Vec<(String, &vista::PcVista)> = salas
        .iter()
        .filter(|s| id_sala.map(|i| s.id == i).unwrap_or(true))
        .flat_map(|s| s.pcs.iter().map(move |p| (if s.id.is_empty() { "Sin sala".to_string() } else { s.id.clone() }, p)))
        .collect();
    let ejec: Vec<Fila> = todas.iter().filter(|f| id_sala.map(|i| f.sala_id == i).unwrap_or(true)).cloned().collect();
    let base = format!(
        "labsetup-{}-{}",
        match id_sala {
            None => "todas".to_string(),
            Some("") => "sin-sala".to_string(),
            Some(i) => format!("sala{i}"),
        },
        chrono::Local::now().format("%Y%m%d-%H%M")
    );
    let (tipo, nombre, datos) = match archivo.as_str() {
        "equipos.csv" => ("text/csv; charset=utf-8", format!("{base}-equipos.csv"), exportar::csv(&exportar::tabla_equipos(&pcs))),
        "ejecuciones.csv" => ("text/csv; charset=utf-8", format!("{base}-ejecuciones.csv"), exportar::csv(&exportar::tabla_ejecuciones(&ejec))),
        "labsetup.xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            format!("{base}.xlsx"),
            exportar::xlsx(&[("Equipos", &exportar::tabla_equipos(&pcs)), ("Ejecuciones", &exportar::tabla_ejecuciones(&ejec)), ("Por persona", &exportar::tabla_personas(&personas::personas(&ejec)))])
                .map_err(|e| Falla(StatusCode::INTERNAL_SERVER_ERROR, format!("No se pudo armar el Excel: {e}")))?,
        ),
        _ => return Err(no_existe("ese archivo para exportar")),
    };
    Ok(([(header::CONTENT_TYPE, tipo.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nombre}\""))], datos).into_response())
}

// ------------------------------------------------------------------ entrar / salir

#[derive(Template)]
#[template(path = "entrar.html")]
struct PaginaEntrar {
    comun: Comun,
    error: String,
}

#[derive(Deserialize)]
pub struct Entrada {
    usuario: String,
    clave: String,
}

pub async fn entrar_form(State(st): State<Arc<Estado>>) -> Response {
    if st.cfg.usuario.is_none() {
        return Redirect::to("/").into_response();
    }
    match (PaginaEntrar { comun: comun(&st, &None, "entrar"), error: String::new() }).render() {
        Ok(h) => Html(h).into_response(),
        Err(e) => Falla::from(e).into_response(),
    }
}

pub fn es_https(cab: &HeaderMap) -> bool {
    let h = |n: &str| cab.get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    h("x-forwarded-proto") == "https" || h("cf-visitor").contains("https")
}

pub async fn entrar(State(st): State<Arc<Estado>>, cab: HeaderMap, Form(f): Form<Entrada>) -> Response {
    let (Some(u), Some(c)) = (&st.cfg.usuario, &st.cfg.clave) else { return Redirect::to("/").into_response() };
    if auth::iguales(f.usuario.trim(), u) & auth::iguales(&f.clave, c) {
        let cookie = format!(
            "{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=43200{}",
            auth::COOKIE,
            auth::nueva_sesion(&st.cfg.secreto_sesion, u),
            if es_https(&cab) { "; Secure" } else { "" }
        );
        return ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response();
    }
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    eprintln!("[entrar] usuario o contraseña incorrectos (usuario «{}»)", f.usuario.trim());
    let t = PaginaEntrar { comun: comun(&st, &None, "entrar"), error: "Usuario o contraseña incorrectos.".into() };
    match t.render() {
        Ok(h) => (StatusCode::UNAUTHORIZED, Html(h)).into_response(),
        Err(e) => Falla::from(e).into_response(),
    }
}

pub async fn salir() -> Response {
    ([(header::SET_COOKIE, format!("{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0", auth::COOKIE))], Redirect::to("/entrar")).into_response()
}

// ------------------------------------------------------------------ archivos estaticos (embebidos)

pub async fn estatico(Path(archivo): Path<String>) -> Response {
    let (tipo, datos): (&str, &'static [u8]) = match archivo.as_str() {
        "app.css" => ("text/css; charset=utf-8", include_bytes!("../static/app.css")),
        "app.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/app.js")),
        "archivos.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/archivos.js")),
        "subidas.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/subidas.js")),
        "configurar.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/configurar.js")),
        "pendrive.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/pendrive.js")),
        "importar.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/importar.js")),
        "kit.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/kit.js")),
        "sala.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/sala.js")),
        "inter.woff2" => ("font/woff2", include_bytes!("../static/inter.woff2")),
        "inter-LICENSE.txt" => ("text/plain; charset=utf-8", include_bytes!("../static/inter-LICENSE.txt")),
        "htmx.min.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/htmx.min.js")),
        "favicon.svg" => ("image/svg+xml", include_bytes!("../static/favicon.svg")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "public, max-age=86400")], datos).into_response()
}
