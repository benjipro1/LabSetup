//! Dashboard de LabSetup: recibe los reportes de los PCs de sala (o se suben desde el pendrive) y muestra el
//! avance por sala. Un solo binario: Axum + SQLite + plantillas Askama + htmx, estilos y letra embebidos.
//! Configuracion por variables de entorno: ver docs/dashboard.md.

mod admin;
mod admin_archivos;
mod admin_equipos;
mod admin_kit;
mod admin_salas;
mod almacen;
mod api;
mod archivos;
mod auth;
mod ayuda;
mod cifrado;
mod claves;
mod config;
mod config_salas;
mod configurar;
mod db;
mod deepfreeze;
mod detector;
mod distribucion;
mod equipos;
mod exportar;
mod historial;
mod importar;
mod ingesta;
mod kit;
mod nomenclatura;
mod pendrive;
mod personas;
mod preparar;
mod programas;
mod reporte;
mod respaldo;
mod salas;
mod subidas;
mod usuarios;
mod vista;
mod web;

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post, put};
use axum::{middleware, Router};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Estado {
    pub cfg: config::Config,
    pub db: std::sync::Mutex<db::Db>,
    pub claves_access: tokio::sync::Mutex<auth::ClavesAccess>,
    /// Con que se cifra lo que va en el pendrive. Cambia solo si se empieza de nuevo con otra llave.
    pub llave: std::sync::RwLock<cifrado::Llave>,
    /// Pendrives preparados que se estan bajando.
    pub pendrives: pendrive::Preparados,
}

impl Estado {
    pub fn llave(&self) -> cifrado::Llave {
        self.llave.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn base(&self) -> std::sync::MutexGuard<'_, db::Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Ejecuta `f` con la base de datos fuera del hilo de async (SQLite bloquea).
pub async fn con_db<T: Send + 'static>(st: &Arc<Estado>, f: impl FnOnce(&db::Db) -> T + Send + 'static) -> T {
    let st = st.clone();
    tokio::task::spawn_blocking(move || f(&st.base()))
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
        .route("/admin/trabajo", get(personas::pagina))
        .route("/admin/equipos", get(admin_equipos::pagina))
        .route("/admin/equipos/ocultar", post(admin_equipos::ocultar))
        .route("/admin/equipos/descartar", post(admin_equipos::descartar))
        .route("/admin/archivos", get(admin_archivos::pagina))
        .route("/admin/archivos/zip", get(admin_archivos::zip))
        .route("/admin/archivos/borrar", post(admin_archivos::borrar))
        .route("/admin/archivos/retencion", post(admin_archivos::retencion))
        .route("/admin/respaldo", get(admin_archivos::respaldo))
        .route("/admin/salas", get(admin_salas::pagina))
        .route("/admin/salas/quitar", post(admin_salas::quitar))
        .route("/admin/salas/ronda", post(admin_salas::ronda))
        .route("/admin/salas/deshacer", post(admin_salas::deshacer))
        .route("/admin/kit", get(admin_kit::pagina))
        .route("/admin/kit/clave", post(admin_kit::guardar_clave))
        .route("/admin/kit/clave/quitar", post(admin_kit::quitar_clave))
        .route("/admin/kit/codigo", post(admin_kit::guardar_codigo))
        .route("/admin/kit/codigo/quitar", post(admin_kit::quitar_codigo))
        .route("/admin/kit/deepfreeze", post(admin_kit::guardar_deepfreeze))
        .route("/admin/kit/archivo", get(admin_kit::descargar))
        .route("/admin/kit/archivo/quitar", post(admin_kit::quitar_archivo))
        .route("/admin/kit/empezar", post(admin_kit::empezar))
        .route("/admin/importar", get(importar::pagina).post(importar::importar).layer(DefaultBodyLimit::max(20 * 1024 * 1024)))
        .route("/admin/importar/que-hay", get(importar::que_hay))
        .route("/admin/historial", get(admin::historial))
        .route_layer(middleware::from_fn(admin::solo_admin));
    // Salas y programas: cualquier persona con cuenta (ver configurar.rs)
    let configurar = Router::new()
        .route("/configurar", get(configurar::inicio))
        .route("/configurar/salas", get(configurar::salas))
        .route("/configurar/salas/nueva", get(configurar::sala_nueva))
        .route("/configurar/salas/revisar", post(configurar::revisar))
        .route("/configurar/salas/guardar", post(configurar::guardar_sala))
        .route("/configurar/salas/eliminar", post(configurar::eliminar_sala))
        .route("/configurar/sala/{id}", get(configurar::sala_editar))
        .route("/configurar/programas", get(configurar::programas))
        .route("/configurar/programas/preparar", post(configurar::preparar))
        .route("/configurar/programas/crear", post(configurar::crear))
        .route("/configurar/programa/{id}", get(configurar::programa).post(configurar::cambiar_programa))
        .route("/configurar/programa/{id}/instalador", post(configurar::cambiar_instalador))
        .route("/configurar/programa/{id}/eliminar", post(configurar::eliminar_programa))
        .route("/configurar/pendrive", get(preparar::pagina))
        .route("/configurar/pendrive/calcular", post(preparar::calcular))
        .route("/configurar/pendrive/preparar", post(preparar::preparar))
        .route("/configurar/pendrive/{id}/zip", get(preparar::zip))
        .route("/configurar/pendrive/{id}/aparte", post(preparar::aparte))
        .route("/configurar/pendrive/{id}/{archivo}", get(preparar::archivo))
        .route_layer(middleware::from_fn(configurar::con_cuenta));
    // Subir archivos del pendrive: el permiso depende de a que carpeta van (ver subidas.rs)
    let subidas = Router::new()
        .route("/subidas", post(subidas::iniciar))
        .route("/subidas/{id}", delete(subidas::descartar))
        .route("/subidas/{id}/terminar", post(subidas::terminar))
        .route("/subidas/{id}/{trozo}", put(subidas::trozo).layer(DefaultBodyLimit::max(almacen::TROZO + 1024)))
        .route_layer(middleware::from_fn(subidas::desde_la_pagina));
    Router::new()
        .merge(panel)
        .merge(subidas)
        .merge(configurar)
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
    let llave = match cifrado::revisar(&db, cfg.llave.as_ref()) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("No se pudo revisar la llave: {e}");
            std::process::exit(3);
        }
    };
    match &llave {
        cifrado::Llave::Falta => println!("  Kit base  : desactivado (falta LABSETUP_LLAVE)"),
        cifrado::Llave::Otra => eprintln!("  [!] LABSETUP_LLAVE no es la que se usó para cifrar las claves guardadas: el kit base queda desactivado."),
        cifrado::Llave::Lista(_) => println!("  Kit base  : cifrado con LABSETUP_LLAVE"),
    }
    if let Err(e) = almacen::ordenar(&db) {
        eprintln!("  [!] No se pudieron revisar los archivos guardados: {e}");
    }
    let puerto = cfg.puerto;
    let retencion = cfg.retencion_dias;
    let st = Arc::new(Estado { cfg, db: std::sync::Mutex::new(db), claves_access: Default::default(), llave: std::sync::RwLock::new(llave), pendrives: Default::default() });

    // Siempre corre: el plazo se puede cambiar en el panel sin reiniciar
    let st2 = st.clone();
    tokio::spawn(async move {
        loop {
            match con_db(&st2, move |db| archivos::limpiar(db, retencion)).await {
                Ok(0) => {}
                Ok(n) => println!("[retención] {n} log(s) borrados por antigüedad"),
                Err(e) => eprintln!("[retención] error: {e}"),
            }
            match con_db(&st2, almacen::limpiar).await {
                Ok(0) => {}
                Ok(n) => println!("[subidas] {n} a medias se descartaron por antigüedad"),
                Err(e) => eprintln!("[subidas] error: {e}"),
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
