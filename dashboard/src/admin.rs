//! Panel de administracion (/admin): usuarios e historial de cambios (equipos y archivos, en admin_*.rs). Solo entran administradores: lo exige
//! `solo_admin`, que envuelve todas las rutas de este panel (ver `rutas` en main.rs).

use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form};
use serde::Deserialize;

use crate::auth::Identidad;
use crate::historial::{self, Anotacion};
use crate::usuarios::{self, Cambio, Usuario};
use crate::vista;
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, Estado};

/// Guardia de todo el panel. Los cambios exigen ademas la cabecera de htmx: otra pagina web no puede ponerla,
/// asi que no puede hacer que el navegador de un administrador cambie algo sin querer.
pub async fn solo_admin(id: Option<Extension<Identidad>>, req: Request, next: Next) -> Response {
    if !id.is_some_and(|i| i.0.admin) {
        // HX-Refresh: si le quitaron el rol con el panel abierto, la pagina se recarga y muestra este aviso
        return ([("HX-Refresh", "true")], Falla(StatusCode::FORBIDDEN, "Esta página es solo para administradores.".into())).into_response();
    }
    if req.method() != Method::GET && !req.headers().contains_key("hx-request") {
        return Falla(StatusCode::FORBIDDEN, "Este cambio solo se puede hacer desde el panel de administración.".into()).into_response();
    }
    next.run(req).await
}

pub async fn inicio() -> Redirect {
    Redirect::to("/admin/usuarios")
}

// ------------------------------------------------------------------ usuarios

struct UsuarioVista {
    u: Usuario,
    tu: bool,
    /// No se le puede cambiar el rol: es fijo, esta bloqueado o es el unico administrador.
    rol_fijo: bool,
    ultimo: String,
    ultimo_fecha: String,
}

struct DatosUsuarios {
    usuarios: Vec<UsuarioVista>,
    mensaje: String,
    mal: bool,
    /// Correo y rol anterior, para deshacer un cambio de rol.
    deshacer: Option<(String, &'static str)>,
    /// Lo escrito en "Agregar persona", para no perderlo si hay un error.
    nueva: Option<CambioNombre>,
    /// Correo y nombre propios si acaba de cambiarlos: actualiza tambien el de arriba a la derecha.
    yo: Option<(String, String)>,
}

#[derive(Template)]
#[template(path = "admin_usuarios.html")]
struct PaginaUsuarios {
    comun: Comun,
    d: DatosUsuarios,
}

#[derive(Template)]
#[template(path = "admin_usuarios_datos.html")]
struct UsuariosDatos {
    d: DatosUsuarios,
}

async fn datos_usuarios(st: &Arc<Estado>, quien: &str) -> Result<DatosUsuarios, Falla> {
    let st2 = st.clone();
    let lista = con_db(st, move |db| usuarios::lista(db, &st2.cfg.admins)).await?;
    let yo = usuarios::normalizar(quien);
    let vistas = lista
        .iter()
        .map(|u| UsuarioVista {
            tu: u.correo == yo,
            rol_fijo: u.fijo || u.bloqueado || (u.admin && usuarios::otros_admins(&lista, &u.correo) == 0),
            ultimo: if u.ultimo.is_empty() { "Todavía no entra".into() } else { vista::hace(&u.ultimo) },
            ultimo_fecha: vista::fecha(&u.ultimo),
            u: u.clone(),
        })
        .collect();
    Ok(DatosUsuarios { usuarios: vistas, mensaje: String::new(), mal: false, deshacer: None, nueva: None, yo: None })
}

pub async fn usuarios(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let quien = id.as_ref().map(|i| i.0.quien.clone()).unwrap_or_default();
    let d = datos_usuarios(&st, &quien).await?;
    Ok(Html(PaginaUsuarios { comun: comun(&st, &id, "admin"), d }.render()?))
}

#[derive(Deserialize)]
pub struct CambioRol {
    correo: String,
    /// "admin" u "operador".
    rol: String,
}

#[derive(Deserialize)]
pub struct CambioNombre {
    correo: String,
    nombre: String,
}

pub async fn cambiar_nombre(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<CambioNombre>) -> Pagina {
    let quien = id.quien.clone();
    let mio = usuarios::normalizar(&f.correo) == usuarios::normalizar(&quien);
    let r = con_db(&st, move |db| usuarios::nombrar(db, &quien, &f.correo, &f.nombre)).await?;
    let mut d = datos_usuarios(&st, &id.quien).await?;
    if r.is_ok() && mio {
        d.yo = d.usuarios.iter().find(|u| u.tu).map(|u| (u.u.correo.clone(), u.u.nombre.clone()));
    }
    (d.mal, d.mensaje) = (r.is_err(), r.unwrap_or_else(|e| e));
    Ok(Html(UsuariosDatos { d }.render()?))
}

pub async fn agregar_usuario(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<CambioNombre>) -> Pagina {
    let (quien, correo, nombre) = (id.quien.clone(), f.correo.clone(), f.nombre.clone());
    let r = con_db(&st, move |db| usuarios::agregar(db, &quien, &correo, &nombre)).await?;
    let mut d = datos_usuarios(&st, &id.quien).await?;
    if r.is_err() {
        d.nueva = Some(f);
    }
    (d.mal, d.mensaje) = (r.is_err(), r.unwrap_or_else(|e| e));
    Ok(Html(UsuariosDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct CambioBloqueo {
    correo: String,
    bloquear: bool,
}

async fn aplicar(st: &Arc<Estado>, quien: String, correo: String, cambio: Cambio) -> Result<Response, Falla> {
    let (st2, q, c) = (st.clone(), quien.clone(), correo.clone());
    let r = con_db(st, move |db| usuarios::cambiar(db, &st2.cfg.admins, &q, &c, cambio)).await?;
    let mio = usuarios::normalizar(&correo) == usuarios::normalizar(&quien);
    if r.is_ok() && mio && cambio == (Cambio::Rol { admin: false }) {
        // Dejo de ser administrador: ya no puede ver el panel
        return Ok(([("HX-Redirect", "/")], "").into_response());
    }
    let mut d = datos_usuarios(st, &quien).await?;
    match r {
        Ok(m) => {
            println!("[admin] {quien}: {m}");
            d.mensaje = m;
            if let Cambio::Rol { admin } = cambio {
                d.deshacer = Some((usuarios::normalizar(&correo), if admin { "operador" } else { "admin" }));
            }
        }
        Err(m) => (d.mensaje, d.mal) = (m, true),
    }
    Ok(Html(UsuariosDatos { d }.render()?).into_response())
}

pub async fn cambiar_rol(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<CambioRol>) -> Result<Response, Falla> {
    let admin = match f.rol.as_str() {
        "admin" => true,
        "operador" => false,
        _ => return Err(Falla(StatusCode::UNPROCESSABLE_ENTITY, "Ese rol no existe.".into())),
    };
    aplicar(&st, id.quien, f.correo, Cambio::Rol { admin }).await
}

pub async fn cambiar_bloqueo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<CambioBloqueo>) -> Result<Response, Falla> {
    aplicar(&st, id.quien, f.correo, Cambio::Bloqueo { bloquear: f.bloquear }).await
}

// ------------------------------------------------------------------ historial

#[derive(Deserialize, Default)]
pub struct FiltroHistorial {
    #[serde(default)]
    quien: String,
    #[serde(default)]
    seccion: String,
    #[serde(default)]
    ver: Option<i64>,
}

#[derive(Template)]
#[template(path = "admin_historial.html")]
struct PaginaHistorial {
    comun: Comun,
    anotaciones: Vec<Anotacion>,
    personas: Vec<(String, String)>,
    secciones: [&'static str; 6],
    quien: String,
    seccion: String,
    /// Cuantas mostrar con "Mostrar más"; None = ya estan todas.
    mas: Option<i64>,
}

const PAGINA_HISTORIAL: i64 = 50;

pub async fn historial(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(f): Query<FiltroHistorial>) -> Pagina {
    let ver = f.ver.unwrap_or(PAGINA_HISTORIAL).clamp(PAGINA_HISTORIAL, 5000);
    let (q, s) = (f.quien.clone(), f.seccion.clone());
    let (mut anotaciones, personas) =
        con_db(&st, move |db| -> rusqlite::Result<_> { Ok((historial::lista(db, &q, &s, ver + 1)?, historial::personas(db)?)) }).await?;
    let mas = (anotaciones.len() as i64 > ver).then_some(ver + PAGINA_HISTORIAL);
    anotaciones.truncate(ver as usize);
    for a in &mut anotaciones {
        a.cuando = vista::fecha(&a.cuando);
    }
    Ok(Html(PaginaHistorial { comun: comun(&st, &id, "admin"), anotaciones, personas, secciones: historial::SECCIONES, quien: f.quien, seccion: f.seccion, mas }.render()?))
}
