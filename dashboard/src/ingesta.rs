//! Recepcion de reportes y logs, comun a la API y a la pagina "Subir registros".
//! Reglas (docs/formato-datos.md): unico por runId + revision; log unico por sha256; nunca se sobrescribe.

use axum::http::StatusCode;
use serde_json::Value;

use crate::db::Db;
use crate::reporte::{self, MAX_BYTES};

#[derive(Debug, PartialEq)]
pub enum Ingreso {
    /// Reporte nuevo (o revision nueva de un runId ya recibido).
    Nuevo { equipo: String, con_log: bool },
    /// El mismo reporte otra vez. `log_guardado`: llego ahora el log que faltaba.
    YaExiste { equipo: String, log_guardado: bool },
}

#[derive(Debug)]
pub struct Rechazo {
    pub codigo: StatusCode,
    pub motivo: String,
}

fn rechazo(codigo: StatusCode, motivo: impl Into<String>) -> Rechazo {
    Rechazo { codigo, motivo: motivo.into() }
}

fn error_interno(e: impl std::fmt::Display) -> Rechazo {
    rechazo(StatusCode::INTERNAL_SERVER_ERROR, format!("Error interno del dashboard: {e}"))
}

/// Ingresa un reporte (ya parseado) con su log opcional.
pub fn reporte(db: &Db, v: &Value, log: Option<&[u8]>, origen: &str) -> Result<Ingreso, Rechazo> {
    let r = reporte::validar(v).map_err(|e| rechazo(StatusCode::UNPROCESSABLE_ENTITY, format!("Reporte no válido: {e}")))?;
    if let Some(l) = log {
        if l.len() > MAX_BYTES {
            return Err(rechazo(StatusCode::PAYLOAD_TOO_LARGE, "El log pesa más de 10 MB"));
        }
        let sha = reporte::sha256_hex(l);
        if sha != r.log_sha256 {
            return Err(rechazo(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("El log no coincide con el reporte: su sha256 es {sha} y el reporte dice {}", r.log_sha256),
            ));
        }
    }
    let contenido = reporte::canonico(v);
    let hash = reporte::sha256_hex(contenido.as_bytes());
    let equipo = r.equipo.to_uppercase();

    match db.hash_reporte(&r.run_id, r.revision).map_err(error_interno)? {
        Some(h) if h != hash => Err(rechazo(
            StatusCode::CONFLICT,
            format!(
                "Ya se recibió la revisión {} de la ejecución {} ({}) con otro contenido. No se sobrescribe.",
                r.revision, r.run_id, equipo
            ),
        )),
        Some(_) => {
            let mut log_guardado = false;
            if let Some(l) = log {
                if db.estado_log(&r.log_sha256).map_err(error_interno)?.is_none() {
                    db.guardar_log(&r.log_sha256, l).map_err(error_interno)?;
                    log_guardado = true;
                }
            }
            Ok(Ingreso::YaExiste { equipo, log_guardado })
        }
        None => {
            if let Some(l) = log {
                if db.estado_log(&r.log_sha256).map_err(error_interno)?.is_none() {
                    db.guardar_log(&r.log_sha256, l).map_err(error_interno)?;
                }
            }
            db.insertar_reporte(&r, &contenido, &hash, origen).map_err(error_interno)?;
            Ok(Ingreso::Nuevo { equipo, con_log: log.is_some() })
        }
    }
}

/// Resultado de subir un .log suelto.
#[derive(Debug, PartialEq)]
pub enum IngresoLog {
    Guardado { equipo: String, fase: String },
    YaExiste { equipo: String },
    BorradoPorRetencion,
    SinReporte,
}

pub fn log_suelto(db: &Db, datos: &[u8]) -> Result<IngresoLog, Rechazo> {
    if datos.len() > MAX_BYTES {
        return Err(rechazo(StatusCode::PAYLOAD_TOO_LARGE, "El archivo pesa más de 10 MB"));
    }
    let sha = reporte::sha256_hex(datos);
    let ejec = db.ejecucion_de_log(&sha).map_err(error_interno)?;
    match (db.estado_log(&sha).map_err(error_interno)?, ejec) {
        (Some(Some(_)), _) => Ok(IngresoLog::BorradoPorRetencion),
        (Some(None), Some((equipo, _))) => Ok(IngresoLog::YaExiste { equipo }),
        (Some(None), None) => Ok(IngresoLog::YaExiste { equipo: String::new() }),
        (None, Some((equipo, fase))) => {
            db.guardar_log(&sha, datos).map_err(error_interno)?;
            Ok(IngresoLog::Guardado { equipo, fase })
        }
        (None, None) => Ok(IngresoLog::SinReporte),
    }
}

/// Interpreta un .json subido: un reporte, o el cuerpo de la API `{"reporte": ..., "log": "<base64>"}`.
pub fn json_subido(db: &Db, datos: &[u8]) -> Result<Ingreso, Rechazo> {
    if datos.len() > MAX_BYTES {
        return Err(rechazo(StatusCode::PAYLOAD_TOO_LARGE, "El archivo pesa más de 10 MB"));
    }
    let v: Value = serde_json::from_slice(reporte::sin_bom(datos))
        .map_err(|e| rechazo(StatusCode::UNPROCESSABLE_ENTITY, format!("No es un JSON válido: {e}")))?;
    if v.get("reporte").is_some() {
        cuerpo_api(db, &v, "subida")
    } else {
        reporte(db, &v, None, "subida")
    }
}

/// Cuerpo de la API: `{"reporte": {...}, "log": "<base64>"}` (log opcional).
pub fn cuerpo_api(db: &Db, v: &Value, origen: &str) -> Result<Ingreso, Rechazo> {
    use base64::Engine;
    let rep = v
        .get("reporte")
        .ok_or_else(|| rechazo(StatusCode::UNPROCESSABLE_ENTITY, "Falta «reporte» en el cuerpo"))?;
    let log = match v.get("log") {
        Some(Value::String(s)) if !s.is_empty() => {
            let limpio: String = s.chars().filter(|c| !c.is_whitespace()).collect();
            Some(
                base64::engine::general_purpose::STANDARD
                    .decode(limpio.as_bytes())
                    .map_err(|_| rechazo(StatusCode::UNPROCESSABLE_ENTITY, "«log» no es base64 válido"))?,
            )
        }
        Some(Value::String(_)) | Some(Value::Null) | None => None,
        Some(_) => return Err(rechazo(StatusCode::UNPROCESSABLE_ENTITY, "«log» debe ser texto en base64")),
    };
    reporte(db, rep, log.as_deref(), origen)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use base64::Engine;

    fn db() -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("labsetup-prueba-{}", rand::random::<u64>()));
        (Db::abrir(&dir).unwrap(), dir)
    }

    fn con_log(log: &[u8]) -> Value {
        let mut v: Value = serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap();
        v["log"]["sha256"] = reporte::sha256_hex(log).into();
        v["log"]["bytes"] = log.len().into();
        v
    }

    #[test]
    fn reglas_de_duplicados() {
        let (db, dir) = db();
        let log = b"registro de prueba\r\n";
        let v = con_log(log);
        assert!(matches!(reporte(&db, &v, Some(log), "api"), Ok(Ingreso::Nuevo { con_log: true, .. })));
        assert!(matches!(reporte(&db, &v, Some(log), "api"), Ok(Ingreso::YaExiste { log_guardado: false, .. })));
        // Mismo runId + revision con otro contenido -> 409
        let mut otro = v.clone();
        otro["errores"] = 3.into();
        assert_eq!(reporte(&db, &otro, None, "api").unwrap_err().codigo, StatusCode::CONFLICT);
        // Revision nueva -> se acepta y se muestra la mas alta
        let mut r2 = v.clone();
        r2["revision"] = 2.into();
        r2["modulos"]["deepfreeze"] = "ok".into();
        assert!(matches!(reporte(&db, &r2, None, "api"), Ok(Ingreso::Nuevo { .. })));
        let e = db.ejecuciones().unwrap();
        assert_eq!((e.len(), e[0].revision, e[0].revisiones), (1, 2, 2));
        // Log que no coincide -> 422
        let mut r3 = v.clone();
        r3["revision"] = 3.into();
        assert_eq!(reporte(&db, &r3, Some(b"otro"), "api").unwrap_err().codigo, StatusCode::UNPROCESSABLE_ENTITY);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn log_despues_del_reporte() {
        let (db, dir) = db();
        let log = b"log que llega despues";
        assert!(matches!(log_suelto(&db, log), Ok(IngresoLog::SinReporte)));
        let v = con_log(log);
        let json = serde_json::to_vec(&v).unwrap();
        assert!(matches!(json_subido(&db, &json), Ok(Ingreso::Nuevo { con_log: false, .. })));
        assert!(matches!(log_suelto(&db, log), Ok(IngresoLog::Guardado { .. })));
        assert!(matches!(log_suelto(&db, log), Ok(IngresoLog::YaExiste { .. })));
        // El cuerpo de la API tambien se puede subir como .json
        let cuerpo = serde_json::json!({ "reporte": v, "log": base64::engine::general_purpose::STANDARD.encode(log) });
        assert!(matches!(json_subido(&db, cuerpo.to_string().as_bytes()), Ok(Ingreso::YaExiste { .. })));
        // Retencion: el log se borra y queda marcado
        assert_eq!(db.aplicar_retencion("9999-01-01T00:00:00Z").unwrap(), 1);
        assert!(matches!(log_suelto(&db, log), Ok(IngresoLog::BorradoPorRetencion)));
        std::fs::remove_dir_all(dir).ok();
    }
}
