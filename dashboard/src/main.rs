//! Dashboard de LabSetup: recibe los reportes de los PCs de sala (o se suben desde el pendrive) y muestra el
//! avance por sala. Un solo binario: Axum + SQLite + plantillas Askama + htmx, estilos y letra embebidos.
//! Configuracion por variables de entorno: ver docs/dashboard.md.

mod admin;
mod admin_archivos;
mod admin_equipos;
mod admin_salas;
mod api;
mod archivos;
mod auth;
mod ayuda;
mod conectar;
mod config;
mod db;
mod distribucion;
mod equipos;
mod exportar;
mod historial;
mod ingesta;
mod programa;
mod reporte;
mod respaldo;
mod salas;
mod usuarios;
mod vista;
mod web;

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::{middleware, Router};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Estado {
    pub cfg: config::Config,
    pub db: std::sync::Mutex<db::Db>,
    pub claves_access: tokio::sync::Mutex<auth::ClavesAccess>,
    pub programa: programa::Copia,
}

/// Ejecuta `f` con la base de datos fuera del hilo de async (SQLite bloquea).
pub async fn con_db<T: Send + 'static>(st: &Arc<Estado>, f: impl FnOnce(&db::Db) -> T + Send + 'static) -> T {
    let st = st.clone();
    tokio::task::spawn_blocking(move || {
        let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
        f(&db)
    })
    .await
    .expect("tarea de base de datos")
}

/// `labsetup-dashboard --salud`: lo usa el HEALTHCHECK de Docker (sin curl en la imagen).
fn salud() -> i32 {
    let puerto = std::env::var("LABSETUP_PUERTO").ok().and_then(|p| p.parse().ok()).unwrap_or(8080u16);
    let r = (|| -> std::io::Result<String> {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", puerto))?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(b"GET /salud HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
        let mut r = String::new();
        s.read_to_string(&mut r)?;
        Ok(r)
    })();
    match r {
        Ok(r) if r.starts_with("HTTP/1.0 200") || r.starts_with("HTTP/1.1 200") => 0,
        Ok(r) => {
            eprintln!("respuesta inesperada: {}", r.lines().next().unwrap_or(""));
            1
        }
        Err(e) => {
            eprintln!("sin respuesta: {e}");
            1
        }
    }
}

pub fn rutas(st: Arc<Estado>) -> Router {
    let panel = Router::new()
        .route("/admin", get(admin::inicio))
        .route("/admin/usuarios", get(admin::usuarios))
        .route("/admin/usuarios/rol", post(admin::cambiar_rol))
        .route("/admin/usuarios/nombre", post(admin::cambiar_nombre))
        .route("/admin/usuarios/agregar", post(admin::agregar_usuario))
        .route("/admin/usuarios/bloqueo", post(admin::cambiar_bloqueo))
        .route("/admin/equipos", get(admin_equipos::pagina))
        .route("/admin/equipos/ocultar", post(admin_equipos::ocultar))
        .route("/admin/equipos/descartar", post(admin_equipos::descartar))
        .route("/admin/archivos", get(admin_archivos::pagina))
        .route("/admin/archivos/zip", get(admin_archivos::zip))
        .route("/admin/archivos/borrar", post(admin_archivos::borrar))
        .route("/admin/archivos/retencion", post(admin_archivos::retencion))
        .route("/admin/respaldo", get(admin_archivos::respaldo))
        .route("/admin/salas", get(admin_salas::pagina))
        .route("/admin/salas/agregar", post(admin_salas::agregar))
        .route("/admin/salas/quitar", post(admin_salas::quitar))
        .route("/admin/salas/ronda", post(admin_salas::ronda))
        .route("/admin/salas/deshacer", post(admin_salas::deshacer))
        .route("/admin/historial", get(admin::historial))
        .route_layer(middleware::from_fn(admin::solo_admin));
    Router::new()
        .merge(panel)
        .route("/", get(web::avance))
        .route("/fragmento/avance", get(web::avance_fragmento))
        .route("/sala/{id}", get(web::sala))
        .route("/fragmento/sala/{id}", get(web::sala_fragmento))
        .route("/sala/{id}/distribucion", post(web::guardar_distribucion))
        .route("/equipo/{nombre}", get(web::equipo))
        .route("/log/{sha}", get(web::ver_log))
        .route("/log/{sha}/descargar", get(web::descargar_log))
        .route("/subir", get(web::subir_form).post(web::subir).layer(DefaultBodyLimit::max(500 * 1024 * 1024)))
        .route("/exportar", get(web::exportar_pagina))
        .route("/exportar/{archivo}", get(web::exportar))
        .route("/descargar/LabSetup.exe", get(programa::descargar))
        .route("/conectar", get(conectar::pagina).post(conectar::confirmar))
        .route("/conectar/listo", get(conectar::listo))
        .route("/entrar", get(web::entrar_form).post(web::entrar))
        .route("/salir", get(web::salir))
        .route("/api/v1/reportes", post(api::reportes).layer(DefaultBodyLimit::max(reporte::MAX_BYTES * 4 / 3 + 1024 * 1024)))
        .route("/api/v1/ping", get(api::ping))
        .route("/salud", get(|| async { "ok" }))
        .route("/static/{archivo}", get(web::estatico))
        .layer(middleware::from_fn_with_state(st.clone(), auth::proteger))
        .with_state(st)
}

async fn apagado() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminar = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminar = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = terminar => {} }
    println!("Cerrando el dashboard...");
}

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--salud") {
        std::process::exit(salud());
    }
    if std::env::args().any(|a| a == "--version") {
        println!("labsetup-dashboard {VERSION}");
        return;
    }
    let cfg = match config::Config::desde_entorno() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Configuración no válida: {e}");
            std::process::exit(2);
        }
    };
    let db = match db::Db::abrir(&cfg.datos) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(3);
        }
    };
    respaldo::limpiar_copias(&cfg.datos);
    println!("LabSetup dashboard {VERSION}");
    println!("  Datos     : {}", cfg.datos.display());
    println!("  {}", cfg.modo());
    if let config::Acceso::Validar { equipo, .. } = &cfg.acceso {
        println!("  Cloudflare Access: equipo {equipo}");
    }
    if cfg.acceso == config::Acceso::No && cfg.usuario.is_none() {
        println!("  [!] Sin LABSETUP_USUARIO/LABSETUP_CLAVE ni Cloudflare Access: cualquiera en la red puede ver las páginas.");
    }
    match cfg.admins.len() {
        0 => println!("  [!] Sin LABSETUP_ADMINS: nadie puede abrir el panel de administración hasta que lo pongas."),
        n => println!("  Administradores fijos: {n}"),
    }
    match archivos::retencion(&db, cfg.retencion_dias) {
        Ok(0) => println!("  Retención : los logs se guardan para siempre"),
        Ok(d) => println!("  Retención : los logs se borran a los {d} días"),
        Err(e) => eprintln!("  Retención : no se pudo leer ({e})"),
    }
    let puerto = cfg.puerto;
    let retencion = cfg.retencion_dias;
    let st = Arc::new(Estado { cfg, db: std::sync::Mutex::new(db), claves_access: Default::default(), programa: Default::default() });

    // Siempre corre: el plazo se puede cambiar en el panel sin reiniciar
    let st2 = st.clone();
    tokio::spawn(async move {
        loop {
            match con_db(&st2, move |db| archivos::limpiar(db, retencion)).await {
                Ok(0) => {}
                Ok(n) => println!("[retención] {n} log(s) borrados por antigüedad"),
                Err(e) => eprintln!("[retención] error: {e}"),
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });

    let escucha = match tokio::net::TcpListener::bind(("0.0.0.0", puerto)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("No se pudo abrir el puerto {puerto}: {e}");
            std::process::exit(4);
        }
    };
    println!("  Escuchando en http://0.0.0.0:{puerto}");
    if let Err(e) = axum::serve(escucha, rutas(st)).with_graceful_shutdown(apagado()).await {
        eprintln!("Error del servidor: {e}");
        std::process::exit(5);
    }
}
