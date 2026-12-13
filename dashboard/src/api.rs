//! API de los PCs (docs/formato-datos.md, "Envio al dashboard").
//!   POST /api/v1/reportes  {"reporte": {...}, "log": "<base64>"}  -> 201 nuevo, 200 ya existe, 409, 413, 422
//!   GET  /api/v1/ping      prueba de conexion y token (la usan COMPROBAR.bat y PROBAR-CONEXION.bat)

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::ingesta::{self, Ingreso};
use crate::{auth, con_db, reporte, Estado, VERSION};

pub async fn reportes(State(st): State<Arc<Estado>>, cab: HeaderMap, cuerpo: Bytes) -> Response {
    if let Err(r) = auth::revisar_token(&st, &cab) {
        eprintln!("[api] token rechazado");
        return r;
    }
    let v: Value = match serde_json::from_slice(reporte::sin_bom(&cuerpo)) {
        Ok(v) => v,
        Err(e) => return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": format!("El cuerpo no es un JSON válido: {e}") }))).into_response(),
    };
    let quien = format!(
        "{} {} r{}",
        v["reporte"]["equipo"].as_str().unwrap_or("?"),
        v["reporte"]["fase"].as_str().unwrap_or("?"),
        v["reporte"]["revision"]
    );
    match con_db(&st, move |db| ingesta::cuerpo_api(db, &v, "api")).await {
        Ok(Ingreso::Nuevo { equipo, con_log }) => {
            println!("[api] 201 nuevo {quien}{}", if con_log { "" } else { " (sin log)" });
            (StatusCode::CREATED, Json(json!({ "resultado": "nuevo", "equipo": equipo }))).into_response()
        }
        Ok(Ingreso::YaExiste { equipo, log_guardado }) => {
            println!("[api] 200 ya existe {quien}");
            let msg = if log_guardado { "ya existe; se guardó su log" } else { "ya existe" };
            (StatusCode::OK, Json(json!({ "resultado": msg, "equipo": equipo }))).into_response()
        }
        Err(r) => {
            println!("[api] {} {quien}: {}", r.codigo.as_u16(), r.motivo);
            (r.codigo, Json(json!({ "error": r.motivo }))).into_response()
        }
    }
}

pub async fn ping(State(st): State<Arc<Estado>>, cab: HeaderMap) -> Response {
    if let Err(r) = auth::revisar_token(&st, &cab) {
        return r;
    }
    Json(json!({ "ok": true, "servicio": "labsetup-dashboard", "version": VERSION })).into_response()
}
