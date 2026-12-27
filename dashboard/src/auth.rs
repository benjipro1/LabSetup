//! Autenticacion:
//! - Cloudflare Access (`LABSETUP_ACCESO`): JWT `Cf-Access-Jwt-Assertion` en todas las rutas salvo /salud.
//! - Usuario y contrasena propios (`LABSETUP_USUARIO`/`LABSETUP_CLAVE`): cookie firmada con HMAC, solo paginas.
//! - Token Bearer (`LABSETUP_TOKEN`): la API de los PCs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use hmac::{Hmac, Mac};
use jsonwebtoken::jwk::JwkSet;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

use crate::config::Acceso;
use crate::usuarios;
use crate::web::Falla;
use crate::{con_db, Estado};

pub const COOKIE: &str = "labsetup_sesion";
const DURACION_SESION: i64 = 12 * 3600;

/// Quien esta mirando (se muestra arriba a la derecha) y si es administrador.
#[derive(Clone, Debug, Default)]
pub struct Identidad {
    pub quien: String,
    /// El que se le puso en Usuarios (vacio si no tiene).
    pub nombre: String,
    pub admin: bool,
}

impl Identidad {
    /// Una persona con su cuenta. El token de servicio va en los pendrives: no puede cambiar lo que se instala.
    pub fn es_persona(&self) -> bool {
        !self.quien.is_empty() && !self.quien.starts_with(TOKEN_DE_SERVICIO)
    }
    pub fn como(&self) -> &str {
        if self.nombre.is_empty() { &self.quien } else { &self.nombre }
    }
}

/// Como se identifica un token de servicio de Access: no es una persona, no va en la lista de usuarios.
const TOKEN_DE_SERVICIO: &str = "token de servicio ";

/// Compara en tiempo constante (via sha256, para que el largo no importe).
pub fn iguales(a: &str, b: &str) -> bool {
    Sha256::digest(a.as_bytes()).ct_eq(&Sha256::digest(b.as_bytes())).into()
}

// ------------------------------------------------------------------ sesion (usuario y contrasena)

fn firma(secreto: &[u8], usuario: &str, vence: i64) -> String {
    let mut m = Hmac::<Sha256>::new_from_slice(secreto).expect("hmac");
    m.update(format!("sesion:{usuario}:{vence}").as_bytes());
    hex::encode(m.finalize().into_bytes())
}

pub fn nueva_sesion(secreto: &[u8], usuario: &str) -> String {
    let vence = chrono::Utc::now().timestamp() + DURACION_SESION;
    format!("{vence}.{}", firma(secreto, usuario, vence))
}

pub fn sesion_valida(secreto: &[u8], usuario: &str, valor: &str) -> bool {
    let Some((v, f)) = valor.split_once('.') else { return false };
    let Ok(vence) = v.parse::<i64>() else { return false };
    vence > chrono::Utc::now().timestamp() && iguales(&firma(secreto, usuario, vence), f)
}

pub fn cookie(cabeceras: &HeaderMap, nombre: &str) -> Option<String> {
    cabeceras
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == nombre)
        .map(|(_, v)| v.to_string())
}

// ------------------------------------------------------------------ Cloudflare Access

/// Claves publicas del equipo de Zero Trust, en cache (se renuevan cada hora o si llega un `kid` nuevo).
#[derive(Default)]
pub struct ClavesAccess {
    claves: Option<(Instant, JwkSet)>,
    ultimo_intento: Option<Instant>,
}

#[derive(serde::Deserialize)]
struct Reclamos {
    email: Option<String>,
    common_name: Option<String>,
}

async fn obtener_claves(equipo: &str) -> Result<JwkSet, String> {
    let url = format!("https://{equipo}/cdn-cgi/access/certs");
    let r = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("No se pudo leer {url}: {e}"))?;
    r.error_for_status().map_err(|e| e.to_string())?.json::<JwkSet>().await.map_err(|e| e.to_string())
}

async fn validar_jwt(cache: &Mutex<ClavesAccess>, equipo: &str, aud: &str, jwt: &str) -> Result<String, String> {
    use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
    let cab = decode_header(jwt).map_err(|e| format!("JWT ilegible: {e}"))?;
    let kid = cab.kid.ok_or("JWT sin kid")?;
    let mut c = cache.lock().await;
    let vieja = c.claves.as_ref().map(|(t, s)| t.elapsed() > Duration::from_secs(3600) || s.find(&kid).is_none()).unwrap_or(true);
    let puede_pedir = c.ultimo_intento.map(|t| t.elapsed() > Duration::from_secs(30)).unwrap_or(true);
    if vieja && puede_pedir {
        c.ultimo_intento = Some(Instant::now());
        match obtener_claves(equipo).await {
            Ok(s) => c.claves = Some((Instant::now(), s)),
            Err(e) => eprintln!("[access] {e}"),
        }
    }
    let jwk = c.claves.as_ref().and_then(|(_, s)| s.find(&kid)).ok_or("No se encontró la clave pública del JWT")?;
    let clave = DecodingKey::from_jwk(jwk).map_err(|e| e.to_string())?;
    let mut val = Validation::new(Algorithm::RS256);
    val.set_audience(&[aud]);
    val.set_issuer(&[format!("https://{equipo}")]);
    let d = decode::<Reclamos>(jwt, &clave, &val).map_err(|e| format!("JWT no válido: {e}"))?;
    Ok(d.claims.email.or(d.claims.common_name.map(|c| format!("{TOKEN_DE_SERVICIO}{c}"))).unwrap_or_default())
}

fn negado(motivo: &str) -> Response {
    eprintln!("[acceso] denegado: {motivo}");
    (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({ "error": format!("Acceso denegado: {motivo}") }))).into_response()
}

/// Middleware: Access (si esta configurado) en todo; usuario y contrasena en las paginas.
pub async fn proteger(State(st): State<Arc<Estado>>, mut req: Request, next: Next) -> Response {
    let ruta = req.uri().path().to_string();
    if ruta == "/salud" || ruta.starts_with("/static/") {
        return next.run(req).await;
    }
    let jwt = req
        .headers()
        .get("cf-access-jwt-assertion")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| cookie(req.headers(), "CF_Authorization"));
    let mut identidad = String::new();
    match &st.cfg.acceso {
        Acceso::No => {}
        Acceso::Confiar => {
            if jwt.is_none() {
                return negado("falta la cabecera de Cloudflare Access");
            }
            identidad = req
                .headers()
                .get("cf-access-authenticated-user-email")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
        }
        Acceso::Validar { equipo, aud } => match jwt {
            None => return negado("falta la cabecera de Cloudflare Access"),
            Some(j) => match validar_jwt(&st.claves_access, equipo, aud, &j).await {
                Ok(quien) => identidad = quien,
                Err(e) => return negado(&e),
            },
        },
    }
    if !ruta.starts_with("/api/") && ruta != "/entrar" {
        if let Some(usuario) = &st.cfg.usuario {
            let ok = cookie(req.headers(), COOKIE).map(|c| sesion_valida(&st.cfg.secreto_sesion, usuario, &c)).unwrap_or(false);
            if !ok {
                if req.headers().contains_key("hx-request") {
                    return (StatusCode::UNAUTHORIZED, [("HX-Redirect", "/entrar")]).into_response();
                }
                return Redirect::to("/entrar").into_response();
            }
            if identidad.is_empty() {
                identidad = usuario.clone();
            }
        }
    }
    // Rol y bloqueo: solo paginas (la API de los PCs se protege con su token)
    let mut admin = false;
    let mut nombre = String::new();
    if !ruta.starts_with("/api/") && !identidad.is_empty() && !identidad.starts_with(TOKEN_DE_SERVICIO) {
        let (st2, quien) = (st.clone(), identidad.clone());
        match con_db(&st, move |db| -> rusqlite::Result<_> { Ok((usuarios::ingreso(db, &st2.cfg.admins, &quien)?, usuarios::nombre(db, &quien)?)) }).await {
            Ok((p, _)) if p.bloqueado && ruta != "/salir" && ruta != "/entrar" => {
                // HX-Refresh: una pagina que ya estaba abierta se recarga y muestra este aviso
                let f = Falla(StatusCode::FORBIDDEN, "Tu acceso a este dashboard está bloqueado. Habla con un administrador.".into());
                return ([("HX-Refresh", "true")], f).into_response();
            }
            Ok((p, n)) => (admin, nombre) = (p.admin, n),
            Err(e) => return Falla::from(e).into_response(),
        }
    }
    req.extensions_mut().insert(Identidad { quien: identidad, nombre, admin });
    next.run(req).await
}

/// Revisa el token Bearer de la API. Err = respuesta lista para devolver.
pub fn revisar_token(st: &Estado, cabeceras: &HeaderMap) -> Result<(), Response> {
    let Some(token) = &st.cfg.token else {
        return Err((
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({ "error": "La API está desactivada en este dashboard (falta LABSETUP_TOKEN): sube los registros desde la página Subir." })),
        )
            .into_response());
    };
    let dado = cabeceras
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .unwrap_or("")
        .trim();
    if dado.is_empty() || !iguales(dado, token) {
        return Err((
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            axum::Json(serde_json::json!({ "error": "Token incorrecto: revisa dashboard.token en config\\secretos.json del pendrive." })),
        )
            .into_response());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn sesiones() {
        let s = b"secreto";
        let c = nueva_sesion(s, "ana");
        assert!(sesion_valida(s, "ana", &c));
        assert!(!sesion_valida(s, "otro", &c));
        assert!(!sesion_valida(b"otro", "ana", &c));
        assert!(!sesion_valida(s, "ana", "1.abc"));
    }
}
