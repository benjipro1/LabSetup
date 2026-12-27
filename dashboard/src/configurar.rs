//! Configurar (/configurar): las salas, con su asistente de 5 pasos, y los programas extra. Lo usan los operadores.

use std::sync::Arc;

use askama::Template;
use axum::extract::{Path, Query, Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form, Json};
use serde::Deserialize;
use serde_json::json;

use crate::almacen::{self, Lector, Rechazo};
use crate::auth::Identidad;
use crate::cifrado::Llave;
use crate::claves::Tipo;
use crate::config_salas::{self, Corregir, Escrito, Falta, Sala, Todo};
use crate::deepfreeze::{self, Consola};
use crate::detector;
use crate::nomenclatura::{self, Codigo};
use crate::programas::{self, Cambios, Programa};
use crate::vista::{self, tamano};
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, Estado};

/// Solo personas con cuenta. Los cambios exigen la cabecera de htmx, como en el panel.
pub async fn con_cuenta(id: Option<Extension<Identidad>>, req: Request, next: Next) -> Response {
    if !id.is_some_and(|i| i.0.es_persona()) {
        return Falla(StatusCode::FORBIDDEN, "Para configurar salas y programas hay que entrar con una cuenta.".into()).into_response();
    }
    if req.method() != Method::GET && !req.headers().contains_key("hx-request") {
        return Falla(StatusCode::FORBIDDEN, "Este cambio solo se puede hacer desde el dashboard.".into()).into_response();
    }
    next.run(req).await
}

pub async fn inicio() -> Redirect {
    Redirect::to("/configurar/salas")
}

fn puede_guardar(st: &Estado) -> bool {
    matches!(st.llave(), Llave::Lista(_))
}

// ------------------------------------------------------------------ lista de salas

struct SalaFila {
    s: Sala,
    equipos: String,
    instala: Vec<String>,
    faltas: Vec<Falta>,
    graves: usize,
    cuando: String,
}

fn que_instala(s: &Sala, programas: &[Programa]) -> Vec<String> {
    let m = &s.modulos;
    let mut v: Vec<String> = [(m.netsupport.activo, "NetSupport"), (m.office.activo, "Office"), (m.deepfreeze.activo, "Deep Freeze")].iter().filter(|x| x.0).map(|x| x.1.to_string()).collect();
    v.extend(s.programas.iter().map(|p| programas.iter().find(|x| x.id == p.id).map(|x| x.nombre.clone()).unwrap_or_else(|| p.id.clone())));
    v
}

fn rango(s: &Sala) -> String {
    let n = &s.nomenclatura;
    if n.cantidad_equipos == 1 { n.equipo(1) } else { format!("{} a {}", n.equipo(1), n.equipo(n.cantidad_equipos)) }
}

struct DatosSalas {
    salas: Vec<SalaFila>,
    mensaje: String,
}

#[derive(Template)]
#[template(path = "config_salas.html")]
struct PaginaSalas {
    comun: Comun,
    d: DatosSalas,
}

#[derive(Template)]
#[template(path = "config_salas_datos.html")]
struct SalasDatos {
    d: DatosSalas,
}

async fn datos_salas(st: &Arc<Estado>, mensaje: String) -> Result<DatosSalas, Falla> {
    let t = con_db(st, Todo::leer).await?;
    let salas = t
        .salas
        .iter()
        .map(|s| {
            let faltas = config_salas::faltas(&t, s);
            SalaFila { equipos: rango(s), instala: que_instala(s, &t.programas), graves: faltas.iter().filter(|f| f.grave).count(), faltas, cuando: vista::hace(&s.actualizada), s: s.clone() }
        })
        .collect();
    Ok(DatosSalas { salas, mensaje })
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Aviso {
    lista: String,
}

pub async fn salas(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(q): Query<Aviso>) -> Pagina {
    let mut d = datos_salas(&st, String::new()).await?;
    if let Some(f) = d.salas.iter().find(|f| f.s.id == q.lista) {
        d.mensaje = format!("{} guardada.{}", f.s.nombre, if f.graves > 0 { " Todavía le falta algo: revísalo abajo." } else { "" });
    }
    Ok(Html(PaginaSalas { comun: comun(&st, &id, "configurar"), d }.render()?))
}

#[derive(Deserialize)]
pub struct Cual {
    id: String,
}

pub async fn eliminar_sala(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<Cual>) -> Pagina {
    let r = con_db(&st, move |db| config_salas::eliminar(db, &id.quien, &c.id)).await?;
    let d = datos_salas(&st, r.map(|n| format!("{n} eliminada.")).unwrap_or_default()).await?;
    Ok(Html(SalasDatos { d }.render()?))
}

// ------------------------------------------------------------------ asistente de sala

/// Una lista de opciones que permite escribir otra.
struct Opciones {
    nombre: &'static str,
    titulo: &'static str,
    /// Que dice la opcion para escribir otra, y el ejemplo.
    otro: &'static str,
    ejemplo: &'static str,
    /// Opcion para no elegir nada (vacio = hay que elegir).
    ninguna: &'static str,
    lista: Vec<Codigo>,
    valor: String,
    max: usize,
    /// Todavia no se ha elegido nada: parte en "Elige…".
    por_elegir: bool,
}

impl Opciones {
    fn nueva(nombre: &'static str, titulo: &'static str, otro: &'static str, ejemplo: &'static str, mut lista: Vec<Codigo>, valor: &str) -> Opciones {
        if !valor.is_empty() && !lista.iter().any(|c| c.codigo == valor) {
            lista.push(Codigo { codigo: valor.into(), nombre: String::new() });
        }
        Opciones { nombre, titulo, otro, ejemplo, ninguna: "", lista, por_elegir: valor.is_empty(), valor: valor.into(), max: 6 }
    }
    fn ninguna(self, t: &'static str) -> Opciones {
        Opciones { ninguna: t, ..self }
    }
    /// Una sala que ya se respondio: vacio es que no se usa.
    fn respondida(self, si: bool) -> Opciones {
        Opciones { por_elegir: self.por_elegir && (!si || self.ninguna.is_empty()), ..self }
    }
    fn max(self, max: usize) -> Opciones {
        Opciones { max, ..self }
    }
}

struct ProgramaVista {
    p: Programa,
    elegido: bool,
    aplica: String,
    /// (archivo que pide, el mismo si ya esta guardado)
    archivos: Vec<(String, String)>,
}

#[derive(Template)]
#[template(path = "config_sala.html")]
struct PaginaSala {
    comun: Comun,
    e: Escrito,
    titulo: String,
    ubicacion: Vec<Opciones>,
    pisos: Vec<String>,
    red: Opciones,
    alumno: Opciones,
    profesor: Opciones,
    dominios: Vec<(String, String, String)>,
    conjuntos: Vec<String>,
    programas: Vec<ProgramaVista>,
    con_llave: bool,
    consola: Consola,
}

async fn asistente(st: &Arc<Estado>, id: &Option<Extension<Identidad>>, titulo: String, mut e: Escrito) -> Pagina {
    let (t, nom, mut consola) = con_db(st, |db| -> rusqlite::Result<_> { Ok((Todo::leer(db)?, nomenclatura::leer(db)?, deepfreeze::leer(db)?)) }).await?;
    if !e.grupo_padre.is_empty() && !consola.grupos.contains(&e.grupo_padre) {
        consola.grupos.push(e.grupo_padre.clone());
    }
    let nombres = |tipo: Tipo| -> Vec<Codigo> { t.claves.iter().filter(|c| c.tipo == tipo).map(|c| Codigo { codigo: c.nombre.clone(), nombre: String::new() }).collect() };
    // Si solo hay una opcion, ya viene elegida (en una sala nueva)
    let unica = |v: &mut String, l: &[Codigo]| {
        if v.is_empty() && l.len() == 1 && e.original.is_empty() {
            *v = l[0].codigo.clone();
        }
    };
    let (mut sede, mut tipo, mut ssid) = (e.sede.clone(), e.tipo.clone(), e.ssid.clone());
    unica(&mut sede, nom.lista("sedes"));
    unica(&mut tipo, nom.lista("tipos"));
    unica(&mut ssid, &nombres(Tipo::Red));
    let lista = |l: &str| nom.lista(l).to_vec();
    let respondida = !e.uso.is_empty() || !e.sede.is_empty();
    let ubicacion = vec![
        Opciones::nueva("sede", "Sede", "Otra sede…", "SE", lista("sedes"), &sede),
        Opciones::nueva("ambito", "Ámbito", "Otro ámbito…", "A", lista("ambitos"), &e.ambito).ninguna("No se usa").respondida(respondida),
        Opciones::nueva("tipo", "Tipo de equipo", "Otro tipo…", "WS", lista("tipos"), &tipo),
        Opciones::nueva("torre", "Torre", "Otra torre…", "A", lista("torres"), &e.torre).ninguna("No se usa").respondida(respondida),
        Opciones::nueva("uso", "Uso de la sala", "Otro uso…", "LC", lista("usos"), &e.uso),
    ];
    let cuenta = |nombre, titulo, valor: &str| Opciones::nueva(nombre, titulo, "Otro usuario…", r"EJEMPLO\lab-alumno", nombres(Tipo::Cuenta), valor).ninguna("No inician sesión solos").respondida(respondida).max(100);
    let mut dominios: Vec<(String, String, String)> = Vec::new();
    for s in t.salas.iter().filter(|s| s.dominio.unir) {
        let d = (s.dominio.fqdn.clone(), s.dominio.netbios.clone(), s.dominio.ou.clone());
        if !dominios.contains(&d) {
            dominios.push(d);
        }
    }
    let mut conjuntos: Vec<String> = Vec::new();
    for c in t.claves.iter().filter(|c| c.tipo == Tipo::Office).map(|c| &c.grupo).chain(Some(&e.conjunto).filter(|c| !c.is_empty())) {
        if !conjuntos.contains(c) {
            conjuntos.push(c.clone());
        }
    }
    if e.conjunto.is_empty() {
        e.conjunto = conjuntos.first().cloned().unwrap_or_default();
    }
    let carpeta = config_salas::carpeta(&e.original);
    let vista_de = |p: &Programa, de: Option<&config_salas::ProgramaSala>| ProgramaVista {
        elegido: de.is_some(),
        aplica: de.map(|d| d.aplica_a.clone()).unwrap_or_else(|| "todos".into()),
        archivos: p.archivos_por_sala().into_iter().map(|a| { let ruta = format!("{carpeta}archivos/{}/{a}", p.id); let ya = t.archivos.iter().any(|x| x.presente && x.ruta == ruta); (a.clone(), if ya { a } else { String::new() }) }).collect(),
        p: p.clone(),
    };
    // Primero los elegidos, en su orden: asi se instalan
    let mut programas: Vec<ProgramaVista> = e.programas.iter().filter_map(|d| t.programas.iter().find(|p| p.id == d.id).map(|p| vista_de(p, Some(d)))).collect();
    programas.extend(t.programas.iter().filter(|p| !e.programas.iter().any(|d| d.id == p.id)).map(|p| vista_de(p, None)));
    let pagina = PaginaSala {
        comun: comun(st, id, "configurar"),
        titulo,
        ubicacion,
        pisos: (0..=10).map(|p| format!("{p:02}")).chain(Some(e.piso.clone()).filter(|p| !p.is_empty() && !(p.len() == 2 && p.parse::<u8>().is_ok_and(|p| p <= 10)))).collect(),
        red: Opciones::nueva("ssid", "Red Wi-Fi", "Otra red…", "LAB_WIFI", nombres(Tipo::Red), &ssid).max(32),
        alumno: cuenta("alumno", "PCs de alumnos", &e.alumno),
        profesor: cuenta("cuenta_profesor", "PC del profesor", &e.cuenta_profesor).ninguna("No inicia sesión solo"),
        dominios,
        conjuntos,
        programas,
        con_llave: puede_guardar(st),
        consola,
        e,
    };
    Ok(Html(pagina.render()?))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ParecidaA {
    de: String,
}

pub async fn sala_nueva(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Query(q): Query<ParecidaA>) -> Pagina {
    let quien = id.as_ref().map(|i| i.0.quien.clone()).unwrap_or_default();
    let copiar = !q.de.is_empty();
    let base = con_db(&st, move |db| if q.de.is_empty() { config_salas::ultima_de(db, &quien) } else { config_salas::una(db, &q.de) }).await?;
    let (titulo, e) = match base {
        Some(s) if copiar => (format!("Sala parecida a {}", s.nombre), Escrito::parecida(&s)),
        // De la ultima propia solo se traen los datos que suelen repetirse, no lo que se instala
        Some(s) => {
            let p = Escrito::parecida(&s);
            let blanco = Escrito::en_blanco();
            ("Nueva sala".to_string(), Escrito { cantidad: blanco.cantidad, netsupport: false, office: false, deepfreeze: false, programas: vec![], sin_clave: p.sin_clave.clone(), ..p })
        }
        None => ("Nueva sala".to_string(), Escrito::en_blanco()),
    };
    asistente(&st, &id, titulo, e).await
}

pub async fn sala_editar(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(sala): Path<String>) -> Pagina {
    let s = con_db(&st, move |db| config_salas::una(db, &sala)).await?.ok_or_else(|| Falla(StatusCode::NOT_FOUND, "Esa sala no está configurada.".into()))?;
    asistente(&st, &id, s.nombre.clone(), Escrito::de(&s)).await
}

#[derive(Deserialize)]
pub struct Revision {
    /// Hasta que paso revisar (desde 0). -1 = solo la vista previa.
    paso: i64,
    #[serde(flatten)]
    e: Escrito,
}

#[derive(Template)]
#[template(path = "config_sala_resumen.html")]
struct Resumen {
    s: Sala,
    equipos: String,
    profesor: String,
    instala: Vec<String>,
    faltas: Vec<Falta>,
}

/// Vista previa de los nombres, que corregir y, en el ultimo paso, el resumen.
pub async fn revisar(State(st): State<Arc<Estado>>, Json(r): Json<Revision>) -> Result<Json<serde_json::Value>, Rechazo> {
    let (t, consola) = con_db(&st, |db| -> rusqlite::Result<_> { Ok((Todo::leer(db)?, deepfreeze::leer(db)?)) }).await?;
    let s = r.e.sala();
    let n = &s.nomenclatura;
    let (vista_previa, largo) = if n.prefijo.is_empty() || !(1..=4).contains(&n.digitos_equipo) || n.codigo_sala.is_empty() && r.e.prefijo.trim().is_empty() {
        (vec![], 0)
    } else {
        let mut v: Vec<(String, &str)> = vec![(n.equipo(1), "")];
        if n.cantidad_equipos > 2 {
            v.push((n.equipo(2), ""));
        }
        if n.cantidad_equipos > 1 {
            v.push((n.equipo(n.cantidad_equipos), "el último"));
        }
        v.extend(n.profesor().map(|p| (p, "profesor")));
        (v, n.largo())
    };
    let problema = usize::try_from(r.paso).ok().and_then(|paso| config_salas::validar(&s, &r.e.original, &t.salas, paso).err());
    let resumen = if r.paso >= 4 {
        let html = Resumen { equipos: rango(&s), profesor: n.profesor().unwrap_or_default(), instala: que_instala(&s, &t.programas), faltas: config_salas::faltas(&t, &s), s: s.clone() };
        html.render().map_err(|e| Rechazo(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    } else {
        String::new()
    };
    Ok(Json(json!({
        "id": s.id, "nombres": vista_previa, "largo": largo, "max": config_salas::MAX_NOMBRE, "room": s.modulos.netsupport.room_spec,
        "grupo": consola.grupo(&s), "solicitud": consola.solicitud(&s),
        "error": problema.as_ref().map(|c| &c.1), "paso": problema.as_ref().map(|c| c.0), "resumen": resumen,
    })))
}

pub async fn guardar_sala(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Json(e): Json<Escrito>) -> Result<Json<serde_json::Value>, Rechazo> {
    let r = con_db(&st, move |db| config_salas::guardar(db, &id.quien, id.como(), &e)).await?;
    Ok(Json(match r {
        Ok(s) => json!({ "id": s.id }),
        Err(Corregir(paso, m)) => json!({ "error": m, "paso": paso }),
    }))
}

// ------------------------------------------------------------------ programas

struct ProgramaFila {
    p: Programa,
    tamano: String,
    completo: bool,
    usan: Vec<String>,
}

fn fila_programa(t: &Todo, p: &Programa) -> ProgramaFila {
    ProgramaFila {
        tamano: tamano(t.archivos.iter().filter(|a| a.ruta.starts_with(&p.carpeta())).map(|a| a.bytes).sum()),
        completo: p.completo(&t.archivos),
        usan: t.salas.iter().filter(|s| s.programas.iter().any(|x| x.id == p.id)).map(|s| s.nombre.clone()).collect(),
        p: p.clone(),
    }
}

#[derive(Template)]
#[template(path = "config_programas.html")]
struct PaginaProgramas {
    comun: Comun,
    programas: Vec<ProgramaFila>,
    con_llave: bool,
    libre: String,
}

pub async fn programas(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let t = con_db(&st, Todo::leer).await?;
    let libre = almacen::espacio(&st.cfg.datos).map(|e| tamano((e.0 - almacen::RESERVA).max(0))).unwrap_or_default();
    Ok(Html(PaginaProgramas { comun: comun(&st, &id, "configurar"), programas: t.programas.iter().map(|p| fila_programa(&t, p)).collect(), con_llave: puede_guardar(&st), libre }.render()?))
}

#[derive(Deserialize)]
pub struct Elegido {
    nombre: String,
}

/// Que id tendra un programa nuevo: hace falta antes de subir sus archivos.
pub async fn preparar(State(st): State<Arc<Estado>>, Json(e): Json<Elegido>) -> Result<Json<serde_json::Value>, Rechazo> {
    let id = con_db(&st, move |db| programas::id_nuevo(db, &e.nombre)).await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct Nuevo {
    id: String,
    /// Ruta dentro de la carpeta del programa. Vacio = se copia tal cual a los PCs.
    #[serde(default)]
    instalador: String,
    /// Nombre del archivo o carpeta que se eligio.
    nombre: String,
    /// Todo lo que se subio, para botar lo que haya quedado de un intento anterior.
    archivos: Vec<String>,
}

fn rechazo(m: &str) -> Rechazo {
    Rechazo(StatusCode::UNPROCESSABLE_ENTITY, m.into())
}

/// Lee un instalador guardado para saber como se instala.
fn detectar(st: &Estado, p: &str) -> Result<detector::Detectado, Rechazo> {
    let Llave::Lista(c) = st.llave() else { return Err(rechazo("El dashboard no puede leer archivos: revisa la llave en Administración, Kit base.")) };
    let (a, donde) = {
        let db = st.base();
        let a = almacen::buscar(&db, p)?.filter(|a| a.presente).ok_or_else(|| rechazo("El instalador no terminó de subir. Elígelo de nuevo."))?;
        let d = db.ruta_archivo(&a.id);
        (a, d)
    };
    let l = Lector::abrir(&donde, &c, &a.id, &a.ruta, a.bytes).map_err(|e| Rechazo(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let nombre = a.ruta.rsplit('/').next().unwrap_or("").to_string();
    // Un .msi malformado no debe botar el pedido
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| detector::analizar(&nombre, std::io::BufReader::new(l))));
    Ok(r.unwrap_or_else(|_| detector::analizar(&nombre, std::io::Cursor::new(vec![]))))
}

fn es_instalador(ruta: &str) -> bool {
    let r = ruta.to_lowercase();
    r.ends_with(".exe") || r.ends_with(".msi")
}

/// Crea el programa cuando sus archivos ya llegaron.
pub async fn crear(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Json(n): Json<Nuevo>) -> Result<Json<serde_json::Value>, Rechazo> {
    let st2 = st.clone();
    tokio::task::spawn_blocking(move || {
        if !programas::id_valido(&n.id) || n.archivos.is_empty() {
            return Err(rechazo("Elige el programa de nuevo."));
        }
        let p = if n.instalador.is_empty() {
            programas::para_copiar(&n.id, &detector::nombre_desde_archivo(&n.nombre))
        } else {
            if !es_instalador(&n.instalador) {
                return Err(rechazo("El instalador tiene que ser un archivo .exe o .msi."));
            }
            programas::desde_instalador(&n.id, &n.instalador, detectar(&st2, &format!("programas/{}/{}", n.id, n.instalador))?)
        };
        let db = st2.base();
        if programas::uno(&db, &n.id)?.is_some() {
            return Err(rechazo("Ese programa ya se agregó."));
        }
        let suyos: Vec<String> = n.archivos.iter().map(|a| p.carpeta() + a).collect();
        let hay = almacen::lista(&db, &p.carpeta())?;
        if let Some(f) = suyos.iter().find(|r| !hay.iter().any(|a| a.presente && a.ruta == **r)) {
            return Err(rechazo(&format!("No terminó de subir {}. Elige el programa de nuevo.", f.rsplit('/').next().unwrap_or(f))));
        }
        almacen::quitar_carpeta(&db, &p.carpeta(), &suyos)?;
        let bytes: i64 = hay.iter().filter(|a| suyos.contains(&a.ruta)).map(|a| a.bytes).sum();
        programas::guardar(&db, &id.quien, &p, &format!("Agregó el programa {} ({})", p.nombre, tamano(bytes)))?;
        Ok(Json(json!({ "id": p.id })))
    })
    .await
    .map_err(|e| Rechazo(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

struct DatosPrograma {
    f: ProgramaFila,
    c: Cambios,
    /// Recien agregado: se muestra lo que se detecto.
    nuevo: bool,
    /// Tiene un solo archivo: se puede reemplazar.
    un_archivo: bool,
    /// Archivos .exe de adentro, para elegir el del acceso directo.
    ejecutables: Vec<String>,
    /// Pasos despues de instalar, dichos en una linea.
    acciones: Vec<String>,
    mensaje: String,
    mal: bool,
}

#[derive(Template)]
#[template(path = "config_programa.html")]
struct PaginaPrograma {
    comun: Comun,
    d: DatosPrograma,
}

#[derive(Template)]
#[template(path = "config_programa_datos.html")]
struct ProgramaDatos {
    d: DatosPrograma,
}

fn describir_accion(a: &serde_json::Value) -> String {
    let t = |k: &str| a[k].as_str().unwrap_or("");
    let solo = match t("aplicaA") {
        "alumnos" => ", solo en los PCs de alumnos",
        "profesor" => ", solo en el PC del profesor",
        _ => "",
    };
    let que = match t("tipo") {
        "copiar-por-sala" => format!("Copiar {} de cada sala a {}", t("archivo"), t("destino")),
        "plantilla" => format!("Escribir {} con los datos del PC en {}", t("origen"), t("destino")),
        "copiar" => format!("Copiar {} a {}", t("origen"), t("destino")),
        "registro" => format!("Poner {} en el registro de Windows", t("nombre")),
        "comando" => format!("Ejecutar {}", t("ejecutable")),
        "servicio" => format!("Servicio {}: {}", t("nombre"), t("accion")),
        otro => otro.to_string(),
    };
    que + solo
}

async fn datos_programa(st: &Arc<Estado>, id: &str) -> Result<DatosPrograma, Falla> {
    let t = con_db(st, Todo::leer).await?;
    let p = t.programas.iter().find(|p| p.id == id).ok_or_else(|| Falla(StatusCode::NOT_FOUND, "Ese programa ya no existe.".into()))?;
    let adentro = format!("{}/", p.ruta_instalador());
    let suyos: Vec<&almacen::Archivo> = t.archivos.iter().filter(|a| a.ruta.starts_with(&p.carpeta())).collect();
    Ok(DatosPrograma {
        c: Cambios {
            nombre: p.nombre.clone(),
            tipo: p.tipo.clone(),
            argumentos: p.argumentos.clone(),
            codigos: p.codigos_ok.iter().map(i64::to_string).collect::<Vec<_>>().join(", "),
            minutos: p.tiempo_maximo_min.max(1).to_string(),
            destino: p.destino.clone(),
            acceso: p.acceso_directo.as_ref().map(|a| a.ejecutable.clone()).unwrap_or_default(),
            ver_tipo: p.verificar.tipo.clone(),
            ver_valor: p.verificar.valor.clone(),
        },
        nuevo: false,
        un_archivo: p.tipo != "copiar" && suyos.len() <= 1,
        ejecutables: suyos.iter().filter_map(|a| a.ruta.strip_prefix(&adentro)).filter(|a| a.to_lowercase().ends_with(".exe")).map(|a| a.replace('/', "\\")).collect(),
        acciones: p.acciones.iter().map(describir_accion).collect(),
        mensaje: String::new(),
        mal: false,
        f: fila_programa(&t, p),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct EsNuevo {
    nuevo: String,
}

pub async fn programa(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>, Path(cual): Path<String>, Query(q): Query<EsNuevo>) -> Pagina {
    let mut d = datos_programa(&st, &cual).await?;
    d.nuevo = q.nuevo == "1";
    Ok(Html(PaginaPrograma { comun: comun(&st, &id, "configurar"), d }.render()?))
}

pub async fn cambiar_programa(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(cual): Path<String>, Form(c): Form<Cambios>) -> Pagina {
    let mut d = datos_programa(&st, &cual).await?;
    match d.f.p.cambiar(&c) {
        Err(m) => (d.mensaje, d.mal, d.c) = (m, true, c),
        Ok(p) => {
            if p != d.f.p {
                con_db(&st, move |db| programas::guardar(db, &id.quien, &p, &format!("Editó el programa {}", p.nombre))).await?;
            }
            d = datos_programa(&st, &cual).await?;
            d.mensaje = "Guardado.".into();
        }
    }
    Ok(Html(ProgramaDatos { d }.render()?))
}

#[derive(Deserialize)]
pub struct OtroInstalador {
    instalador: String,
}

/// Cambia el instalador por otro que ya se subio a su carpeta. Lo demas se mantiene, salvo como se instala.
pub async fn cambiar_instalador(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(cual): Path<String>, Json(o): Json<OtroInstalador>) -> Result<Json<serde_json::Value>, Rechazo> {
    let st2 = st.clone();
    tokio::task::spawn_blocking(move || {
        let mut p = programas::uno(&st2.base(), &cual)?.ok_or_else(|| Rechazo(StatusCode::NOT_FOUND, "Ese programa ya no existe.".into()))?;
        if !es_instalador(&o.instalador) || p.tipo == "copiar" {
            return Err(rechazo("El instalador tiene que ser un archivo .exe o .msi."));
        }
        let d = detectar(&st2, &(p.carpeta() + &o.instalador))?;
        let mismo_formato = p.instalador.to_lowercase().ends_with(".msi") == (d.tipo == "msi");
        if d.tipo != "asistente" || !mismo_formato {
            (p.tipo, p.argumentos) = (d.tipo.into(), d.argumentos.into());
        }
        p.instalador = o.instalador;
        let db = st2.base();
        almacen::quitar_carpeta(&db, &p.carpeta(), &[p.ruta_instalador()])?;
        programas::guardar(&db, &id.quien, &p, &format!("Cambió el instalador de {}", p.nombre))?;
        Ok(Json(json!({ "id": p.id })))
    })
    .await
    .map_err(|e| Rechazo(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

pub async fn eliminar_programa(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Path(cual): Path<String>) -> Result<Response, Falla> {
    let mut d = datos_programa(&st, &cual).await?;
    let (p, usan) = (d.f.p.clone(), d.f.usan.clone());
    match con_db(&st, move |db| programas::eliminar(db, &id.quien, &p, &usan)).await? {
        Ok(()) => Ok(([("HX-Redirect", "/configurar/programas")], "").into_response()),
        Err(m) => {
            (d.mensaje, d.mal) = (m, true);
            Ok(Html(ProgramaDatos { d }.render()?).into_response())
        }
    }
}
