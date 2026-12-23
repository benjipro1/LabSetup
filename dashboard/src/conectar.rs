//! Iniciar sesion en LabSetup.exe con la cuenta del dashboard (docs/formato-datos.md, "Inicio de sesion").
//!
//! El programa abre el navegador en /conectar?puerto=N&estado=X y espera en 127.0.0.1:N. Aqui ya se sabe quien es
//! (Cloudflare Access o usuario y contrasena): la persona confirma su nombre y el navegador vuelve al programa con
//! su nombre y su correo. El `estado` lo inventa el programa: asi descarta respuestas que no pidio. No se entrega
//! ningun token ni clave.

use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form};
use serde::Deserialize;

use crate::auth::{Identidad, TOKEN_DE_SERVICIO};
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, historial, usuarios, Estado};

const MAX_NOMBRE: usize = 60;

/// Lo que manda el programa.
#[derive(Clone, Deserialize, Default)]
pub struct Pedido {
    #[serde(default)]
    pub puerto: String,
    #[serde(default)]
    pub estado: String,
}

impl Pedido {
    pub fn valido(&self) -> bool {
        self.puerto.parse::<u16>().is_ok_and(|p| p >= 1024)
            && (16..=64).contains(&self.estado.len())
            && self.estado.chars().all(|c| c.is_ascii_alphanumeric())
    }

    /// Direccion del programa en este PC, con la cuenta. Siempre 127.0.0.1: no sirve para mandar datos a otro lado.
    fn respuesta(&self, nombre: &str, correo: &str) -> Option<String> {
        let base = format!("http://127.0.0.1:{}/cuenta", self.puerto);
        reqwest::Url::parse_with_params(&base, [("estado", self.estado.as_str()), ("nombre", nombre), ("correo", correo)]).ok().map(String::from)
    }
}

#[derive(Deserialize)]
pub struct Confirmacion {
    #[serde(flatten)]
    pedido: Pedido,
    #[serde(default)]
    nombre: String,
}

#[derive(Template)]
#[template(path = "conectar.html")]
struct PaginaConectar {
    comun: Comun,
    pedido: Pedido,
    nombre: String,
    error: &'static str,
    listo: bool,
}

/// Correo de la cuenta; vacio si el dashboard no distingue personas (sin acceso o con un usuario compartido).
fn correo(id: &Option<Extension<Identidad>>) -> Result<String, Falla> {
    let quien = id.as_ref().map(|i| i.0.quien.clone()).unwrap_or_default();
    if quien.starts_with(TOKEN_DE_SERVICIO) {
        return Err(Falla(StatusCode::FORBIDDEN, "Un token de servicio no es una persona: entra con tu cuenta.".into()));
    }
    Ok(if quien.contains('@') { usuarios::normalizar(&quien) } else { String::new() })
}

fn sin_pedido() -> Falla {
    Falla(StatusCode::BAD_REQUEST, "Esta página se abre desde LabSetup.exe: pulsa ahí «Iniciar sesión».".into())
}

/// El formulario lo tiene que mandar esta misma pagina, no otra web.
fn misma_pagina(cab: &HeaderMap) -> bool {
    let h = |n: &str| cab.get(n).and_then(|v| v.to_str().ok());
    match (h("sec-fetch-site"), h("origin"), h("host")) {
        (Some(s), _, _) => s == "same-origin",
        (None, Some(o), Some(host)) => o.split_once("://").is_some_and(|(_, o)| o.eq_ignore_ascii_case(host)),
        (None, _, _) => true,
    }
}

fn limpiar(nombre: &str) -> Result<String, &'static str> {
    let n = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        Err("Escribe tu nombre.")
    } else if n.chars().count() > MAX_NOMBRE || n.chars().any(char::is_control) {
        Err("El nombre puede tener hasta 60 caracteres.")
    } else {
        Ok(n)
    }
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(pedido): Query<Pedido>) -> Pagina {
    if !pedido.valido() {
        return Err(sin_pedido());
    }
    let c = correo(&id)?;
    let nombre = con_db(&st, move |db| usuarios::nombre(db, &c)).await?;
    Ok(Html(PaginaConectar { comun: comun(&st, &id, "conectar"), pedido, nombre, error: "", listo: false }.render()?))
}

pub async fn confirmar(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, cab: HeaderMap, Form(f): Form<Confirmacion>) -> Result<Response, Falla> {
    if !misma_pagina(&cab) || !f.pedido.valido() {
        return Err(sin_pedido());
    }
    let c = correo(&id)?;
    let nombre = match limpiar(&f.nombre) {
        Ok(n) => n,
        Err(error) => {
            let p = PaginaConectar { comun: comun(&st, &id, "conectar"), pedido: f.pedido, nombre: f.nombre, error, listo: false };
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, Html(p.render()?)).into_response());
        }
    };
    let destino = f.pedido.respuesta(&nombre, &c).ok_or_else(sin_pedido)?;
    con_db(&st, move |db| -> rusqlite::Result<()> {
        if c.is_empty() {
            return Ok(());
        }
        let t = db.con.unchecked_transaction()?;
        usuarios::guardar_nombre(&t, &c, &nombre)?;
        historial::anotar(&t, &c, historial::USUARIOS, &format!("Inició sesión en LabSetup.exe como {nombre}"))?;
        t.commit()
    })
    .await?;
    Ok(([(header::CACHE_CONTROL, "no-store"), (header::REFERRER_POLICY, "no-referrer")], Redirect::to(&destino)).into_response())
}

/// A donde manda el programa al navegador cuando ya recibio la cuenta.
pub async fn listo(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    Ok(Html(PaginaConectar { comun: comun(&st, &id, "conectar"), pedido: Pedido::default(), nombre: String::new(), error: "", listo: true }.render()?))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pedido(puerto: &str, estado: &str) -> Pedido {
        Pedido { puerto: puerto.into(), estado: estado.into() }
    }

    #[test]
    fn solo_pedidos_del_programa() {
        let e = "0123456789abcdef0123456789abcdef";
        assert!(pedido("50123", e).valido());
        for (p, e) in [("80", e), ("70000", e), ("", e), ("50123@ejemplo.local", e), ("50123", "corto"), ("50123", "0123456789abcdef&x=1")] {
            assert!(!pedido(p, e).valido(), "{p} {e}");
        }
    }

    #[test]
    fn vuelve_a_este_pc_con_la_cuenta() {
        let u = pedido("50123", "0123456789abcdef").respuesta("Ana Pérez & Cía", "ana@ejemplo.local").unwrap();
        assert!(u.starts_with("http://127.0.0.1:50123/cuenta?estado=0123456789abcdef&nombre=Ana+P%C3%A9rez+%26+C%C3%ADa&correo=ana%40ejemplo.local"), "{u}");
    }

    #[test]
    fn nombres() {
        assert_eq!(limpiar("  Ana   Pérez ").unwrap(), "Ana Pérez");
        assert!(limpiar("   ").is_err());
        assert!(limpiar(&"a".repeat(61)).is_err());
    }

    #[test]
    fn otra_web_no_puede_confirmar() {
        let c = |v: &[(&'static str, &'static str)]| v.iter().map(|(k, x)| (header::HeaderName::from_static(k), x.parse().unwrap())).collect::<HeaderMap>();
        assert!(misma_pagina(&c(&[("sec-fetch-site", "same-origin")])));
        assert!(!misma_pagina(&c(&[("sec-fetch-site", "cross-site")])));
        assert!(misma_pagina(&c(&[("origin", "http://192.0.2.10:8080"), ("host", "192.0.2.10:8080")])));
        assert!(!misma_pagina(&c(&[("origin", "https://otra.example"), ("host", "192.0.2.10:8080")])));
    }
}
