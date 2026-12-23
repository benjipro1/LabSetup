//! "Descargar configurador": entrega el LabSetup.exe de la ultima version publicada con la direccion de este dashboard
//! agregada al final del archivo (docs/formato-datos.md, "Inicio de sesion"). Asi el programa ya sabe donde iniciar
//! sesion y nadie tiene que escribirla. Lo que va despues del programa Windows lo ignora: funciona igual que el original.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Redirect, Response};

use crate::web::es_https;
use crate::Estado;

pub const PUBLICADO: &str = "https://github.com/benjipro1/LabSetup/releases/latest/download/LabSetup.exe";
/// La busca `Sesion.DireccionIncluida` (configurador/src/Sesion.cs): si cambia una, cambiar la otra.
const MARCA: &str = "\nLABSETUP-DASHBOARD=";
const MAX: usize = 50 * 1024 * 1024;
/// Cada cuanto se pregunta por una version nueva.
const VIGENCIA: Duration = Duration::from_secs(600);

pub type Copia = tokio::sync::Mutex<Option<(Instant, Bytes)>>;

fn revisar(b: Bytes) -> Result<Bytes, String> {
    if b.len() > MAX || !b.starts_with(b"MZ") {
        return Err("lo recibido no es un programa".into());
    }
    Ok(b)
}

async fn bajar(url: &str) -> Result<Bytes, String> {
    let c = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let r = c.get(url).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    if r.content_length().is_some_and(|n| n > MAX as u64) {
        return Err("pesa demasiado".into());
    }
    revisar(r.bytes().await.map_err(|e| e.to_string())?)
}

async fn programa(st: &Estado) -> Result<Bytes, String> {
    if !st.cfg.programa.starts_with("http") {
        return revisar(tokio::fs::read(&st.cfg.programa).await.map_err(|e| e.to_string())?.into());
    }
    let mut copia = st.programa.lock().await;
    if let Some((t, b)) = copia.as_ref() {
        if t.elapsed() < VIGENCIA {
            return Ok(b.clone());
        }
    }
    match (bajar(&st.cfg.programa).await, copia.as_ref()) {
        (Ok(b), _) => {
            *copia = Some((Instant::now(), b.clone()));
            Ok(b)
        }
        // Sin conexion con GitHub: sirve la que ya se tenia
        (Err(e), Some((_, b))) => {
            eprintln!("[programa] se entrega la copia anterior: {e}");
            Ok(b.clone())
        }
        (Err(e), None) => Err(e),
    }
}

/// La direccion con que la persona esta viendo el dashboard.
fn direccion(cab: &HeaderMap) -> Option<String> {
    let h = cab.get(header::HOST)?.to_str().ok()?;
    let ok = !h.is_empty() && h.len() <= 200 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    ok.then(|| format!("{}://{h}", if es_https(cab) { "https" } else { "http" }))
}

fn con_direccion(exe: &[u8], direccion: &str) -> Vec<u8> {
    [exe, MARCA.as_bytes(), direccion.as_bytes(), b"\n"].concat()
}

pub async fn descargar(State(st): State<Arc<Estado>>, cab: HeaderMap) -> Response {
    let (exe, dir) = match (programa(&st).await, direccion(&cab)) {
        (Ok(e), Some(d)) => (e, d),
        (e, _) => {
            // Que igual lo pueda bajar: el programa pedira la direccion
            eprintln!("[programa] se manda a GitHub: {}", e.err().unwrap_or_else(|| "no se sabe la dirección del dashboard".into()));
            return Redirect::to(PUBLICADO).into_response();
        }
    };
    (
        [
            (header::CONTENT_TYPE, "application/vnd.microsoft.portable-executable"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"LabSetup.exe\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        con_direccion(&exe, &dir),
    )
        .into_response()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cab(v: &[(&'static str, &'static str)]) -> HeaderMap {
        v.iter().map(|(k, x)| (header::HeaderName::from_static(k), x.parse().unwrap())).collect()
    }

    #[test]
    fn direccion_con_que_se_entro() {
        assert_eq!(direccion(&cab(&[("host", "labsetup.ejemplo.cl"), ("x-forwarded-proto", "https")])).unwrap(), "https://labsetup.ejemplo.cl");
        assert_eq!(direccion(&cab(&[("host", "192.0.2.10:8080")])).unwrap(), "http://192.0.2.10:8080");
        assert!(direccion(&cab(&[("host", "a b/c")])).is_none());
        assert!(direccion(&cab(&[])).is_none());
    }

    #[test]
    fn va_al_final_del_programa() {
        let v = con_direccion(b"MZ\x00\x01", "https://labsetup.ejemplo.cl");
        assert!(v.starts_with(b"MZ\x00\x01") && v.ends_with(b"\nLABSETUP-DASHBOARD=https://labsetup.ejemplo.cl\n"));
        assert!(revisar(Bytes::from_static(b"<html>")).is_err());
    }
}
