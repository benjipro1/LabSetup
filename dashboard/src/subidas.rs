//! Subir archivos del pendrive desde el navegador (`static/subidas.js`): iniciar, un envio por trozo y terminar.
//! Como se guardan esta en almacen.rs.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;

use crate::almacen::{self, Rechazo};
use crate::auth::Identidad;
use crate::cifrado::{Cifrador, Llave};
use crate::vista::tamano;
use crate::programas::RESERVADOS;
use crate::{con_db, kit, Estado};

impl IntoResponse for Rechazo {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

type Respuesta = Result<Json<serde_json::Value>, Rechazo>;

/// Otra pagina web no puede poner esta cabecera (igual que en el panel).
pub async fn desde_la_pagina(req: Request, next: Next) -> Response {
    if !req.headers().contains_key("hx-request") {
        return Rechazo(StatusCode::FORBIDDEN, "Los archivos se suben desde el dashboard.".into()).into_response();
    }
    next.run(req).await
}

/// El kit base es de los administradores; lo de los programas y las salas, de cualquier persona con cuenta.
fn permitido(id: &Identidad, ruta: &str) -> Result<(), Rechazo> {
    let del_kit = !ruta.to_lowercase().starts_with("salas/") && ruta.split('/').nth(1).is_none_or(|c| RESERVADOS.contains(&c.to_lowercase().as_str()));
    match (id.admin, del_kit, id.es_persona()) {
        (true, _, _) | (_, false, true) => Ok(()),
        (_, true, _) => Err(Rechazo(StatusCode::FORBIDDEN, "Solo un administrador puede subir estos archivos.".into())),
        _ => Err(Rechazo(StatusCode::FORBIDDEN, "Para subir archivos hay que entrar con una cuenta.".into())),
    }
}

/// Lo mismo, para una subida en curso.
async fn permitida(st: &Arc<Estado>, id: &Identidad, subida: &str) -> Result<(), Rechazo> {
    if id.admin {
        return Ok(());
    }
    let subida = subida.to_string();
    let ruta = con_db(st, move |db| almacen::ruta_de(db, &subida)).await?;
    // Si ya no esta, quien la pide lo sabra despues; una persona cualquiera no aprende nada con eso
    permitido(id, ruta.as_deref().unwrap_or("programas/x/x"))
}

fn cifrador(st: &Estado) -> Result<Cifrador, Rechazo> {
    match st.llave() {
        Llave::Lista(c) => Ok(c),
        _ => Err(Rechazo(StatusCode::SERVICE_UNAVAILABLE, "El dashboard no puede guardar archivos: revisa la llave en Administración, Kit base.".into())),
    }
}

/// Trabajo de disco fuera del hilo de async. Sigue hasta el final aunque el navegador se desconecte.
async fn en_disco<T: Send + 'static>(f: impl FnOnce() -> Result<T, Rechazo> + Send + 'static) -> Result<T, Rechazo> {
    tokio::task::spawn_blocking(f).await.map_err(|e| Rechazo(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

#[derive(Deserialize)]
pub struct Inicio {
    ruta: String,
    bytes: i64,
    /// Fecha del archivo en el PC de quien lo sube: con el tamano, dice si es el mismo de antes.
    huella: String,
}

pub async fn iniciar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Json(i): Json<Inicio>) -> Respuesta {
    permitido(&id, &i.ruta)?;
    cifrador(&st)?;
    let libre = almacen::espacio(&st.cfg.datos).map(|e| e.0);
    let huella: String = i.huella.chars().take(100).collect();
    let s = con_db(&st, move |db| almacen::iniciar(db, &id.quien, &i.ruta, i.bytes, &huella, libre)).await?;
    Ok(Json(serde_json::json!({ "id": s.id, "trozo": almacen::TROZO, "recibidos": s.recibidos, "lista": s.lista })))
}

pub async fn trozo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path((subida, n)): Path<(String, i64)>, datos: Bytes) -> Respuesta {
    permitida(&st, &id, &subida).await?;
    let c = cifrador(&st)?;
    let recibidos = en_disco(move || almacen::recibir(|| st.base(), &subida, &c, n, &datos)).await?;
    Ok(Json(serde_json::json!({ "recibidos": recibidos })))
}

#[derive(Deserialize)]
pub struct Final {
    sha256: String,
}

pub async fn terminar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(subida): Path<String>, Json(f): Json<Final>) -> Respuesta {
    permitida(&st, &id, &subida).await?;
    let c = cifrador(&st)?;
    let sha = f.sha256.trim().to_lowercase();
    en_disco(move || {
        let (s, donde) = {
            let db = st.base();
            // Si la respuesta anterior se perdio en el camino, ya esta listo
            if almacen::lista(&db, "")?.iter().any(|a| a.id == subida && a.sha256 == sha) {
                return Ok(());
            }
            (almacen::subida(&db, &subida)?, db.ruta_archivo(&subida))
        };
        match almacen::comprobar(&s, &donde, &c, &sha) {
            Ok(()) => {}
            Err(e) => {
                // Distinto al original: no sirve seguirlo
                if e.0 == StatusCode::UNPROCESSABLE_ENTITY {
                    almacen::descartar(&st.base(), &subida)?;
                }
                return Err(e);
            }
        }
        // Lo de un programa o una sala queda en el historial al guardarlos
        let anotar = kit::pieza(&s.ruta).map(|p| format!("Subió {} ({})", p.nombre, tamano(s.bytes)));
        println!("[subidas] {}: {} ({})", id.quien, s.ruta, tamano(s.bytes));
        almacen::publicar(&st.base(), &id.quien, &s, &sha, anotar.as_deref())?;
        Ok(())
    })
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn descartar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(subida): Path<String>) -> Respuesta {
    permitida(&st, &id, &subida).await?;
    con_db(&st, move |db| almacen::descartar(db, &subida)).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
