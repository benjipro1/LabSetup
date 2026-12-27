//! Configurar > Pendrive: elegir las salas, preparar y bajar (.zip, o archivo por archivo para escribirlo directo).
//! Al escribir directo, los archivos que el navegador no deja escribir a una pagina (.ini, .dll...) van en un .zip
//! aparte dentro del pendrive, y el motor los pone en su lugar (Completar-Pendrive).

use std::collections::BTreeSet;
use std::io::Write;
use std::sync::Arc;

use askama::Template;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::json;

use crate::almacen::Rechazo;
use crate::auth::Identidad;
use crate::cifrado::{Cifrador, Llave};
use crate::claves::Tipo;
use crate::config::Acceso;
use crate::config_salas::{self, Todo};
use crate::pendrive::{self, Para, Preparado};
use crate::vista::tamano;
use crate::web::{comun, es_https, Comun, Falla, Pagina};
use crate::{con_db, historial, respaldo, usuarios, Estado};

struct SalaElegible {
    id: String,
    nombre: String,
    equipos: i64,
    /// Lo que le falta (vacio = se puede elegir).
    falta: Vec<String>,
}

#[derive(Template)]
#[template(path = "config_pendrive.html")]
struct PaginaPendrive {
    comun: Comun,
    salas: Vec<SalaElegible>,
    con_llave: bool,
    /// Los PCs no podran enviar sus reportes, y por que.
    sin_envio: &'static str,
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let t = con_db(&st, Todo::leer).await?;
    let salas = t
        .salas
        .iter()
        .map(|s| SalaElegible {
            id: s.id.clone(),
            nombre: s.nombre.clone(),
            equipos: s.nomenclatura.cantidad_equipos,
            falta: config_salas::faltas(&t, s).into_iter().filter(|f| f.grave).map(|f| f.texto).collect(),
        })
        .collect();
    let sin_envio = if st.cfg.token.is_none() {
        "Este dashboard no recibe reportes en vivo: quedan en el pendrive y se suben en Subir registros."
    } else if st.cfg.acceso != Acceso::No && !t.claves.iter().any(|c| c.tipo == Tipo::Acceso) {
        "Falta la credencial de Cloudflare en el kit base: los PCs no podrán enviar sus reportes, y habrá que subirlos desde el pendrive. La guarda un administrador."
    } else {
        ""
    };
    Ok(Html(PaginaPendrive { comun: comun(&st, &id, "configurar"), salas, con_llave: matches!(st.llave(), Llave::Lista(_)), sin_envio }.render()?))
}

fn rechazo(m: String) -> Rechazo {
    Rechazo(StatusCode::UNPROCESSABLE_ENTITY, m)
}

fn cifrador(st: &Estado) -> Result<Cifrador, Rechazo> {
    match st.llave() {
        Llave::Lista(c) => Ok(c),
        _ => Err(Rechazo(StatusCode::SERVICE_UNAVAILABLE, "El dashboard no puede leer lo guardado: revisa la llave en Administración, Kit base.".into())),
    }
}

/// La direccion con que la persona esta viendo el dashboard: ahi reportaran los PCs.
fn direccion(cab: &HeaderMap) -> Option<String> {
    let h = cab.get(header::HOST)?.to_str().ok()?;
    let ok = !h.is_empty() && h.len() <= 200 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    ok.then(|| format!("{}://{h}", if es_https(cab) { "https" } else { "http" }))
}

#[derive(Deserialize)]
pub struct Elegidas {
    salas: Vec<String>,
}

pub async fn calcular(State(st): State<Arc<Estado>>, Json(e): Json<Elegidas>) -> Result<Json<serde_json::Value>, Rechazo> {
    let t = con_db(&st, Todo::leer).await?;
    let (bytes, grande) = pendrive::peso(&t, &e.salas).map_err(rechazo)?;
    Ok(Json(json!({ "tamano": tamano(bytes), "grande": grande })))
}

/// Arma el pendrive y lo deja listo para bajar. Entrega las claves de esas salas: por eso queda en el historial.
pub async fn preparar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, cab: HeaderMap, Json(e): Json<Elegidas>) -> Result<Json<serde_json::Value>, Rechazo> {
    let c = cifrador(&st)?;
    let url = direccion(&cab).unwrap_or_default();
    let st2 = st.clone();
    let quien = id.quien.clone();
    let (piezas, salas, zip) = con_db(&st, move |db| -> Result<_, String> {
        // Los que pueden entrar, por su nombre: asi cada PC sabe a quien ofrecer
        let mut operadores: Vec<String> = usuarios::lista(db, &st2.cfg.admins).map_err(|e| e.to_string())?.into_iter().filter(|u| !u.bloqueado).map(|u| if u.nombre.is_empty() { u.correo } else { u.nombre }).collect();
        operadores.sort_by_key(|n| n.to_lowercase());
        let para = Para { nombre: id.como(), correo: &id.quien, url: &url, token: st2.cfg.token.as_deref().unwrap_or(""), operadores: &operadores };
        let r = pendrive::armar(db, &c, &e.salas, &para)?;
        historial::anotar(&db.con, &id.quien, historial::PENDRIVES, &format!("Preparó un pendrive con {}", r.1.join(", "))).map_err(|e| e.to_string())?;
        let dia = chrono::Local::now().format("%d-%m-%Y").to_string();
        let zip = pendrive::nombre_zip(&Todo::leer(db).map_err(|e| e.to_string())?, &e.salas, &dia);
        Ok((r.0, r.1, zip))
    })
    .await
    .map_err(rechazo)?;
    let bytes: i64 = piezas.iter().map(|p| p.bytes).sum();
    println!("[pendrive] {quien}: {} ({})", salas.join(", "), tamano(bytes));
    let (cual, p) = st.pendrives.guardar(&quien, zip, piezas);
    let archivos: Vec<_> = p.piezas.iter().map(|x| json!({ "ruta": x.ruta, "bytes": x.bytes, "sha256": x.sha256 })).collect();
    Ok(Json(json!({ "id": cual, "zip": p.zip, "bytes": bytes, "archivos": archivos })))
}

fn preparado(st: &Estado, id: &Identidad, cual: &str) -> Result<Arc<Preparado>, Falla> {
    st.pendrives.buscar(cual, &id.quien).ok_or_else(|| Falla(StatusCode::NOT_FOUND, "Esto ya no está disponible. Vuelve a preparar el pendrive.".into()))
}

fn bajar(cabeceras: Vec<(header::HeaderName, String)>, que: &'static str, f: impl FnOnce(respaldo::Canal) -> std::io::Result<()> + Send + 'static) -> Response {
    let (canal, cuerpo) = respaldo::canal();
    tokio::task::spawn_blocking(move || {
        let avisos = canal.avisos();
        if let Err(e) = f(canal) {
            if e.kind() != std::io::ErrorKind::BrokenPipe {
                eprintln!("[pendrive] {que}: {e}");
            }
            let _ = avisos.blocking_send(Err(std::io::Error::other("incompleto")));
        }
    });
    let mut r = axum::body::Body::from_stream(cuerpo).into_response();
    for (k, v) in cabeceras.into_iter().chain([(header::CACHE_CONTROL, "no-store".to_string())]) {
        if let Ok(v) = v.parse() {
            r.headers_mut().insert(k, v);
        }
    }
    r
}

pub async fn zip(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(cual): Path<String>) -> Result<Response, Falla> {
    let p = preparado(&st, &id, &cual)?;
    let c = cifrador(&st).map_err(|r| Falla(r.0, r.1))?;
    let cab = vec![(header::CONTENT_TYPE, "application/zip".into()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", p.zip))];
    Ok(bajar(cab, "zip", move |canal| pendrive::comprimir(&p.piezas, pendrive::CARPETA, &c, canal)))
}

/// Solo esas piezas, en un .zip sin la carpeta LabSetup.
pub async fn aparte(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(cual): Path<String>, Json(cuales): Json<BTreeSet<usize>>) -> Result<Response, Falla> {
    let p = preparado(&st, &id, &cual)?;
    let c = cifrador(&st).map_err(|r| Falla(r.0, r.1))?;
    if cuales.is_empty() || cuales.iter().any(|n| *n >= p.piezas.len()) {
        return Err(Falla(StatusCode::NOT_FOUND, "Ese archivo no existe.".into()));
    }
    let cab = vec![(header::CONTENT_TYPE, "application/zip".into())];
    Ok(bajar(cab, "aparte", move |canal| pendrive::comprimir(cuales.iter().map(|n| &p.piezas[*n]), "", &c, canal)))
}

pub async fn archivo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path((cual, n)): Path<(String, usize)>) -> Result<Response, Falla> {
    let p = preparado(&st, &id, &cual)?;
    let c = cifrador(&st).map_err(|r| Falla(r.0, r.1))?;
    let bytes = p.piezas.get(n).ok_or_else(|| Falla(StatusCode::NOT_FOUND, "Ese archivo no existe.".into()))?.bytes;
    let cab = vec![(header::CONTENT_TYPE, "application/octet-stream".into()), (header::CONTENT_LENGTH, bytes.to_string())];
    Ok(bajar(cab, "archivo", move |mut canal| {
        p.piezas[n].escribir(&c, &mut canal)?;
        canal.flush()
    }))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn direccion_con_que_se_entro() {
        let cab = |v: &[(&'static str, &'static str)]| -> HeaderMap { v.iter().map(|(k, x)| (header::HeaderName::from_static(k), x.parse().unwrap())).collect() };
        assert_eq!(direccion(&cab(&[("host", "labsetup.ejemplo.cl"), ("x-forwarded-proto", "https")])).unwrap(), "https://labsetup.ejemplo.cl");
        assert_eq!(direccion(&cab(&[("host", "192.0.2.10:8080")])).unwrap(), "http://192.0.2.10:8080");
        assert!(direccion(&cab(&[("host", "a b/c")])).is_none() && direccion(&cab(&[])).is_none());
    }
}
