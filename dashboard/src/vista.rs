//! Arma lo que muestran las pantallas a partir de las ejecuciones: estado de cada PC y avance de cada sala.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Local, Utc};
use serde_json::Value;

use crate::ayuda;
use crate::db::Fila;
use crate::personas;
use crate::salas::Conocida;

// ------------------------------------------------------------------ fechas

fn parse(t: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(t).ok().map(|d| d.with_timezone(&Utc))
}

/// "13-12-2026 11:58" en la zona del servidor (variable TZ).
pub fn fecha(t: &str) -> String {
    parse(t).map(|d| d.with_timezone(&Local).format("%d-%m-%Y %H:%M").to_string()).unwrap_or_else(|| t.to_string())
}

pub fn hace(t: &str) -> String {
    let Some(d) = parse(t) else { return String::new() };
    let s = (Utc::now() - d).num_seconds();
    match s {
        i64::MIN..=59 => "recién".into(),
        60..=3599 => format!("hace {} min", s / 60),
        3600..=86399 => format!("hace {} h", s / 3600),
        _ => match s / 86400 {
            1 => "hace 1 día".into(),
            n => format!("hace {n} días"),
        },
    }
}

pub fn duracion(inicio: &str, fin: &str) -> String {
    match (parse(inicio), parse(fin)) {
        (Some(a), Some(b)) if b >= a => {
            let s = (b - a).num_seconds();
            if s >= 3600 { format!("{} h {} min", s / 3600, (s % 3600) / 60) } else { format!("{} min {} s", s / 60, s % 60) }
        }
        _ => String::new(),
    }
}

pub fn tamano(b: i64) -> String {
    const MB: f64 = 1048576.0;
    match b as f64 {
        x if x >= 1024.0 * MB => format!("{:.1} GB", x / 1024.0 / MB).replace('.', ","),
        x if x >= MB => format!("{:.1} MB", x / MB).replace('.', ","),
        _ => format!("{} KB", (b + 1023) / 1024),
    }
}

// ------------------------------------------------------------------ estados

/// Clase CSS de un estado (ok, aviso, error, omitido, lanzado).
pub fn clase(estado: &str) -> &'static str {
    match estado {
        "ok" => "ok",
        "aviso" => "aviso",
        "error" | "errores" | "cortado" => "error",
        "lanzado" => "lanzado",
        _ => "omitido",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoPc {
    F1,
    F2,
    Verificado,
    Error,
}

impl EstadoPc {
    pub fn de(f: &Fila) -> EstadoPc {
        if f.resultado != "ok" {
            return EstadoPc::Error;
        }
        match f.fase.as_str() {
            "F1" => EstadoPc::F1,
            "F2" => EstadoPc::F2,
            _ => EstadoPc::Verificado,
        }
    }
    pub fn etiqueta(self) -> &'static str {
        match self {
            EstadoPc::F1 => "Fase 1 lista",
            EstadoPc::F2 => "Fase 2 lista",
            EstadoPc::Verificado => "Verificado",
            EstadoPc::Error => "Con error",
        }
    }
    pub fn clase(self) -> &'static str {
        match self {
            EstadoPc::F1 => "f1",
            EstadoPc::F2 => "f2",
            EstadoPc::Verificado => "ok",
            EstadoPc::Error => "error",
        }
    }
}

// ------------------------------------------------------------------ PCs y salas

#[derive(Clone)]
pub struct PcVista {
    /// Su ejecucion mas reciente.
    pub run_id: String,
    pub equipo: String,
    pub numero: String,
    pub tipo: String,
    pub estado: EstadoPc,
    pub etiqueta: &'static str,
    pub clase: &'static str,
    pub fase: String,
    pub resultado: String,
    pub errores: i64,
    pub avisos: i64,
    pub tecnico: String,
    /// Quien preparo el pendrive con que se hizo.
    pub pendrive_de: String,
    pub cuando: String,
    pub hace: String,
    /// Para ordenar del mas reciente al mas antiguo.
    pub momento: String,
    /// En una linea: que fallo o que fase termino.
    pub detalle: String,
    /// Con error: causa probable y pasos. Si no: vacios.
    pub causa: &'static str,
    pub que_hacer: Vec<String>,
    /// Mensajes del paso que fallo, tal como los informo el PC.
    pub mensajes: Vec<String>,
    /// Si todavia le falta algo: que sigue.
    pub sigue: &'static str,
    pub fases: [FaseVista; 3],
    pub serie: String,
    pub version: String,
    pub equipo_anterior: String,
    pub sala_id: String,
    /// Ultima ejecucion que trae modulos (normalmente la F2), para exportar.
    pub contenido_modulos: String,
}

pub struct Barra {
    pub clase: &'static str,
    /// Ancho en % con punto decimal (para el estilo en linea).
    pub pct: String,
    pub titulo: String,
}

pub struct SalaVista {
    pub id: String,
    /// Para la URL: `_` es "sin sala".
    pub url_id: String,
    pub nombre: String,
    pub prefijo: String,
    pub tecnicos: String,
    /// Quienes la configuraron y en cuantos equipos.
    pub personas: Vec<(String, usize)>,
    pub ultima: String,
    pub hace: String,
    pub activa: bool,
    pub n_f1: usize,
    pub n_f2: usize,
    pub n_verif: usize,
    pub n_error: usize,
    pub n_sin_datos: usize,
    pub total: usize,
    /// Verificados, en %. Hacia abajo: 100% solo si estan todos.
    pub pct: usize,
    /// "Sin empezar", "En configuración", "Completa" o "Detenida", con su clase.
    pub situacion: &'static str,
    pub situacion_clase: &'static str,
    pub barras: Vec<Barra>,
    pub pcs: Vec<PcVista>,
    pub faltan: Vec<String>,
    /// Numeros que debe tener el mapa: 1..=mapa. 0 = sin mapa (no se conocen los numeros).
    pub mapa: i64,
}

fn numero(equipo: &str, prefijo: &str) -> String {
    match equipo.strip_prefix(prefijo) {
        Some(n) if !prefijo.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => n.to_string(),
        _ => String::new(),
    }
}

/// Estado actual de cada PC (su ejecucion mas reciente). `filas` viene ordenado del mas reciente al mas viejo.
pub fn pcs(filas: &[Fila]) -> Vec<PcVista> {
    let mut vistos: HashMap<&str, usize> = HashMap::new();
    let mut v: Vec<PcVista> = Vec::new();
    for f in filas {
        if let Some(&i) = vistos.get(f.equipo.as_str()) {
            // Completa con datos de ejecuciones anteriores del mismo PC
            let pc = &mut v[i];
            if pc.sala_id.is_empty() && !f.sala_id.is_empty() {
                pc.sala_id = f.sala_id.clone();
            }
            if pc.tipo.is_empty() {
                pc.tipo = f.tipo_equipo.clone();
            }
            if pc.contenido_modulos.is_empty() && tiene_modulos(&f.contenido) {
                pc.contenido_modulos = f.contenido.clone();
            }
            anotar_quien(&mut pc.fases, f);
            continue;
        }
        vistos.insert(&f.equipo, v.len());
        let e = EstadoPc::de(f);
        let falla = if e == EstadoPc::Error { Some(ayuda::de(f)) } else { None };
        v.push(PcVista {
            run_id: f.run_id.clone(),
            equipo: f.equipo.clone(),
            numero: String::new(),
            tipo: f.tipo_equipo.clone(),
            estado: e,
            etiqueta: if f.resultado == "cortado" { "Cortado" } else { e.etiqueta() },
            clase: e.clase(),
            fase: f.fase.clone(),
            resultado: f.resultado.clone(),
            errores: f.errores,
            avisos: f.avisos,
            tecnico: f.tecnico.clone(),
            pendrive_de: personas::pendrive_de(&f.contenido),
            cuando: fecha(&f.momento),
            hace: hace(&f.momento),
            momento: f.momento.clone(),
            detalle: detalle(f),
            causa: falla.as_ref().map(|x| x.causa).unwrap_or_default(),
            mensajes: falla.as_ref().map(|x| x.mensajes.clone()).unwrap_or_default(),
            que_hacer: falla.map(|x| x.pasos).unwrap_or_default(),
            sigue: match e {
                EstadoPc::F1 => "Falta la fase 2: abre INICIAR.bat y elige la opción 2.",
                EstadoPc::F2 => "Falta verificarlo: abre INICIAR.bat y elige la opción 3.",
                _ => "",
            },
            fases: fases(f),
            serie: f.serie.clone(),
            version: f.version.clone(),
            equipo_anterior: f.equipo_anterior.clone(),
            sala_id: f.sala_id.clone(),
            contenido_modulos: if tiene_modulos(&f.contenido) { f.contenido.clone() } else { String::new() },
        });
    }
    v
}

/// Fase 1, 2 y 3 segun la ultima ejecucion: las anteriores ya pasaron y las siguientes faltan.
#[derive(Clone)]
pub struct FaseVista {
    pub nombre: &'static str,
    pub clase: &'static str,
    pub texto: &'static str,
    /// Quien la hizo por ultima vez y cuando. Vacio si falta o si no llego su reporte.
    pub quien: String,
}

/// Deja quien hizo la fase de `f`, si es una que ya paso y no se sabe todavia (las filas vienen de la mas reciente).
fn anotar_quien(fases: &mut [FaseVista; 3], f: &Fila) {
    let i = match f.fase.as_str() {
        "F1" => 0,
        "F2" => 1,
        "F3" => 2,
        _ => return,
    };
    if fases[i].clase != "sin" && fases[i].quien.is_empty() && !f.tecnico.is_empty() {
        fases[i].quien = format!("{}, {}", f.tecnico, fecha(&f.momento));
    }
}

fn fases(f: &Fila) -> [FaseVista; 3] {
    let actual = match f.fase.as_str() {
        "F1" => 1,
        "F2" => 2,
        "F3" => 3,
        _ => 0,
    };
    let bien = f.resultado == "ok";
    let una = |n: usize, nombre| {
        let (clase, texto) = match n.cmp(&actual) {
            std::cmp::Ordering::Less => ("ok", "Lista"),
            std::cmp::Ordering::Equal if bien => ("ok", "Lista"),
            std::cmp::Ordering::Equal => ("error", "Error"),
            std::cmp::Ordering::Greater => ("sin", "Falta"),
        };
        FaseVista { nombre, clase, texto, quien: String::new() }
    };
    let mut v = [una(1, "Fase 1, red y dominio"), una(2, "Fase 2, programas"), una(3, "Fase 3, verificación")];
    anotar_quien(&mut v, f);
    v
}

/// Que paso en una ejecucion, en una linea.
pub fn detalle(f: &Fila) -> String {
    if f.resultado != "ok" {
        return ayuda::de(f).resumen;
    }
    match f.fase.as_str() {
        "F1" => "Terminó la fase 1".into(),
        "F2" => "Terminó la fase 2".into(),
        _ => "Verificado".into(),
    }
}

fn tiene_modulos(contenido: &str) -> bool {
    serde_json::from_str::<Value>(contenido)
        .ok()
        .and_then(|v| v.get("modulos").and_then(|m| m.as_object().map(|o| !o.is_empty())))
        .unwrap_or(false)
}

/// Avance de todas las salas a partir de las ejecuciones. `conocidas`: las que se muestran aunque no tengan
/// reportes vigentes (agregadas a mano o recien empezando otra ronda).
pub fn salas(filas: &[Fila], conocidas: &[Conocida], activa_min: i64) -> Vec<SalaVista> {
    // Datos de cada sala desde su reporte mas reciente
    let mut info: BTreeMap<String, (String, String, i64)> = BTreeMap::new();
    let mut tecnicos: HashMap<String, Vec<String>> = HashMap::new();
    let mut ultima: HashMap<String, String> = HashMap::new();
    let mut de_sala: HashMap<&str, Vec<&Fila>> = HashMap::new();
    for f in filas {
        info.entry(f.sala_id.clone()).or_insert_with(|| (f.sala_nombre.clone(), f.sala_prefijo.clone(), f.sala_cantidad));
        ultima.entry(f.sala_id.clone()).or_insert_with(|| f.momento.clone());
        de_sala.entry(&f.sala_id).or_default().push(f);
        let t = tecnicos.entry(f.sala_id.clone()).or_default();
        if !f.tecnico.is_empty() && !t.contains(&f.tecnico) && t.len() < 3 {
            t.push(f.tecnico.clone());
        }
    }
    let vacias: HashSet<String> = conocidas.iter().filter(|c| !info.contains_key(&c.id)).map(|c| c.id.clone()).collect();
    for c in conocidas.iter().filter(|c| vacias.contains(&c.id)) {
        info.insert(c.id.clone(), (c.nombre.clone(), c.prefijo.clone(), c.cantidad));
    }
    let mut por_sala: BTreeMap<String, Vec<PcVista>> = BTreeMap::new();
    for pc in pcs(filas) {
        por_sala.entry(pc.sala_id.clone()).or_default().push(pc);
    }
    let ahora = Utc::now();
    let mut v = Vec::new();
    for (id, (nombre, prefijo, cantidad)) in info {
        let mut lista = por_sala.remove(&id).unwrap_or_default();
        if lista.is_empty() && !vacias.contains(&id) {
            continue;
        }
        for pc in lista.iter_mut() {
            pc.numero = numero(&pc.equipo, &prefijo);
        }
        lista.sort_by(|a, b| (a.numero.is_empty(), a.numero.parse::<i64>().unwrap_or(0), &a.equipo).cmp(&(
            b.numero.is_empty(),
            b.numero.parse::<i64>().unwrap_or(0),
            &b.equipo,
        )));
        let contar = |e: EstadoPc| lista.iter().filter(|p| p.estado == e).count();
        let (n_f1, n_f2, n_verif, n_error) = (contar(EstadoPc::F1), contar(EstadoPc::F2), contar(EstadoPc::Verificado), contar(EstadoPc::Error));
        // Alumnos esperados (1..cantidad) que todavia no reportan
        let digitos = lista.iter().filter(|p| !p.numero.is_empty() && p.tipo != "profesor").map(|p| p.numero.len()).max().unwrap_or(2);
        let con_datos: HashSet<i64> = lista.iter().filter(|p| p.tipo != "profesor").filter_map(|p| p.numero.parse().ok()).collect();
        let faltan: Vec<String> = (1..=cantidad).filter(|n| !con_datos.contains(n)).map(|n| format!("{n:0digitos$}")).collect();
        let total = lista.len() + faltan.len();
        let pct = |n: usize| if total == 0 { 0.0 } else { n as f64 * 100.0 / total as f64 };
        let barras = [
            ("ok", n_verif, "verificados"),
            ("f2", n_f2, "con la fase 2 lista"),
            ("f1", n_f1, "con la fase 1 lista"),
            ("error", n_error, "con error"),
            ("sin", faltan.len(), "sin datos"),
        ]
        .into_iter()
        .filter(|b| b.1 > 0)
        .map(|(c, n, t)| Barra { clase: c, pct: format!("{:.2}", pct(n)), titulo: format!("{n} {t}") })
        .collect();
        let mapa = con_datos.iter().copied().max().unwrap_or(0).max(cantidad);
        let u = ultima.get(&id).cloned().unwrap_or_default();
        let activa = parse(&u).map(|d| (ahora - d).num_minutes() < activa_min).unwrap_or(false);
        let (situacion, situacion_clase) = if lista.is_empty() {
            ("Sin empezar", "sin")
        } else if n_verif == total {
            ("Completa", "ok")
        } else if activa {
            ("En configuración", "f2")
        } else {
            ("Detenida", "sin")
        };
        v.push(SalaVista {
            url_id: if id.is_empty() { "_".into() } else { id.clone() },
            nombre: if id.is_empty() { "Sin sala".into() } else if nombre.is_empty() { format!("Sala {id}") } else { nombre },
            prefijo,
            tecnicos: tecnicos.remove(&id).unwrap_or_default().join(", "),
            personas: personas::personas(de_sala.remove(id.as_str()).unwrap_or_default()).into_iter().filter(|p| p.nombre != personas::SIN_NOMBRE).map(|p| (p.nombre, p.equipos)).collect(),
            ultima: fecha(&u),
            hace: hace(&u),
            activa,
            n_f1,
            n_f2,
            n_verif,
            n_error,
            n_sin_datos: faltan.len(),
            total,
            pct: if total == 0 { 0 } else { n_verif * 100 / total },
            situacion,
            situacion_clase,
            barras,
            pcs: lista,
            faltan,
            mapa,
            id,
        });
    }
    // Salas con actividad reciente primero; despues por id
    v.sort_by(|a, b| (!a.activa, a.id.is_empty(), &a.id).cmp(&(!b.activa, b.id.is_empty(), &b.id)));
    v
}

// ------------------------------------------------------------------ inicio: resumen, listas y actividad

/// Cifras de arriba.
pub struct Resumen {
    pub salas: usize,
    pub activas: usize,
    pub ventana: String,
    pub total: usize,
    pub verificados: usize,
    pub pct: usize,
    pub errores: usize,
    pub salas_error: usize,
    pub sin_datos: usize,
    pub ultimo: String,
    pub ultimo_valor: String,
    pub ultimo_detalle: String,
}

pub fn resumen(salas: &[SalaVista], filas: &[Fila], activa_min: i64) -> Resumen {
    let suma = |f: fn(&SalaVista) -> usize| salas.iter().map(f).sum::<usize>();
    let (total, verificados) = (suma(|s| s.total), suma(|s| s.n_verif));
    let ultimo = filas.first().map(|f| hace(&f.momento)).unwrap_or_default();
    Resumen {
        salas: salas.len(),
        activas: salas.iter().filter(|s| s.activa).count(),
        ventana: match activa_min {
            60 => "en la última hora".into(),
            m if m > 0 && m % 60 == 0 => format!("en las últimas {} h", m / 60),
            m => format!("en los últimos {m} min"),
        },
        total,
        verificados,
        pct: if total == 0 { 0 } else { verificados * 100 / total },
        errores: suma(|s| s.n_error),
        salas_error: salas.iter().filter(|s| s.n_error > 0).count(),
        sin_datos: suma(|s| s.n_sin_datos),
        ultimo_valor: ultimo.strip_prefix("hace ").unwrap_or(&ultimo).to_string(),
        ultimo,
        ultimo_detalle: filas.first().map(|f| format!("{}{}", f.equipo, numero_fase(&f.fase).map(|n| format!(", fase {n}")).unwrap_or_default())).unwrap_or_default(),
    }
}

pub fn numero_fase(fase: &str) -> Option<u8> {
    match fase {
        "F1" => Some(1),
        "F2" => Some(2),
        "F3" => Some(3),
        _ => None,
    }
}

/// Un PC en una lista del inicio (con error o encontrado en la busqueda).
pub struct EnLista {
    pub pc: PcVista,
    pub sala: String,
    pub sala_url: String,
}

fn en_lista<'a>(salas: &'a [SalaVista], sirve: impl Fn(&PcVista) -> bool + 'a) -> Vec<EnLista> {
    let mut v: Vec<EnLista> = salas
        .iter()
        .flat_map(|s| s.pcs.iter().map(move |p| (s, p)))
        .filter(|(_, p)| sirve(p))
        .map(|(s, p)| EnLista { pc: p.clone(), sala: s.nombre.clone(), sala_url: s.url_id.clone() })
        .collect();
    v.sort_by(|a, b| b.pc.momento.cmp(&a.pc.momento));
    v
}

pub fn con_error(salas: &[SalaVista]) -> Vec<EnLista> {
    en_lista(salas, |p| p.estado == EstadoPc::Error)
}

/// Busca por nombre de equipo (solo si lo escrito trae algun numero: si no, calzarian todos).
pub fn buscar_equipos(salas: &[SalaVista], q: &str) -> Vec<EnLista> {
    let q = q.trim().to_uppercase();
    if !q.chars().any(|c| c.is_ascii_digit()) {
        return vec![];
    }
    en_lista(salas, move |p| p.equipo.contains(&q))
}

pub fn sala_calza(s: &SalaVista, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    s.nombre.to_lowercase().contains(&q) || s.id.to_lowercase() == q
}

pub struct Evento {
    pub icono: &'static str,
    pub clase: &'static str,
    pub equipo: String,
    pub texto: String,
    pub sala: String,
    pub hace: String,
}

/// Las `n` ejecuciones mas recientes.
pub fn actividad(filas: &[Fila], n: usize) -> Vec<Evento> {
    filas
        .iter()
        .take(n)
        .map(|f| {
            let e = EstadoPc::de(f);
            let fase = numero_fase(&f.fase).map(|n| format!("en la fase {n}")).unwrap_or_default();
            Evento {
                icono: match e {
                    EstadoPc::F1 => "1",
                    EstadoPc::F2 => "2",
                    EstadoPc::Verificado => "✓",
                    EstadoPc::Error => "!",
                },
                clase: e.clase(),
                equipo: f.equipo.clone(),
                texto: match e {
                    EstadoPc::F1 => "terminó la fase 1".into(),
                    EstadoPc::F2 => "terminó la fase 2".into(),
                    EstadoPc::Verificado => "quedó verificado".into(),
                    EstadoPc::Error if f.resultado == "cortado" => format!("se cortó {fase}").trim_end().to_string(),
                    EstadoPc::Error => format!("falló {fase}").trim_end().to_string(),
                },
                sala: if f.sala_id.is_empty() { "Sin sala".into() } else if f.sala_nombre.is_empty() { format!("Sala {}", f.sala_id) } else { f.sala_nombre.clone() },
                hace: hace(&f.momento),
            }
        })
        .collect()
}

// ------------------------------------------------------------------ mapa de la sala

/// Un numero de la sala en el mapa: con su PC o sin datos.
pub struct Puesto {
    pub num: String,
    pub n: i64,
    pub clase: &'static str,
    pub corto: &'static str,
    pub pc: Option<PcVista>,
}

/// Puestos 1..=mapa, el PC del profesor y los equipos sin numero (nombre que no calza con la sala).
pub fn puestos(s: &SalaVista) -> (Vec<Puesto>, Vec<Puesto>) {
    let corto = |e: EstadoPc| match e {
        EstadoPc::F1 => "Fase 1",
        EstadoPc::F2 => "Fase 2",
        EstadoPc::Verificado => "Verif.",
        EstadoPc::Error => "Error",
    };
    let con = |p: &PcVista, n: i64, num: String| Puesto { num, n, clase: p.clase, corto: corto(p.estado), pc: Some(p.clone()) };
    let digitos = s.faltan.first().map(|f| f.len()).or_else(|| s.pcs.iter().filter(|p| !p.numero.is_empty()).map(|p| p.numero.len()).max()).unwrap_or(2);
    let mut por_numero: HashMap<i64, &PcVista> = HashMap::new();
    let mut otros = Vec::new();
    for p in &s.pcs {
        match p.numero.parse::<i64>() {
            Ok(n) if p.tipo != "profesor" && (1..=s.mapa).contains(&n) && !por_numero.contains_key(&n) => {
                por_numero.insert(n, p);
            }
            _ => otros.push(con(p, 0, if p.tipo == "profesor" { "Profesor".into() } else { p.equipo.clone() })),
        }
    }
    let sala = (1..=s.mapa)
        .map(|n| {
            let num = format!("{n:0digitos$}");
            match por_numero.get(&n) {
                Some(p) => con(p, n, num),
                None => Puesto { num, n, clase: "sin", corto: "Falta", pc: None },
            }
        })
        .collect();
    (sala, otros)
}

// ------------------------------------------------------------------ detalle de una ejecucion

pub struct Item {
    pub nombre: String,
    pub estado: String,
    pub clase: &'static str,
}

pub struct PasoVista {
    pub paso: String,
    pub estado: String,
    pub clase: &'static str,
    pub mensajes: Vec<String>,
}

fn items(v: &Value, campo: &str) -> Vec<Item> {
    v.get(campo)
        .and_then(|m| m.as_object())
        .map(|o| {
            o.iter()
                .map(|(k, e)| {
                    let e = e.as_str().unwrap_or("").to_string();
                    Item { nombre: k.clone(), clase: clase(&e), estado: e }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn textos(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

pub fn modulos(contenido: &str) -> Vec<Item> {
    serde_json::from_str::<Value>(contenido).map(|v| items(&v, "modulos")).unwrap_or_default()
}

pub fn programas(contenido: &str) -> Vec<Item> {
    serde_json::from_str::<Value>(contenido).map(|v| items(&v, "programas")).unwrap_or_default()
}

pub fn pasos(contenido: &str) -> Vec<PasoVista> {
    serde_json::from_str::<Value>(contenido).map(|v| pasos_de(&v)).unwrap_or_default()
}

pub fn pasos_de(v: &Value) -> Vec<PasoVista> {
    let lista = match v.get("pasos") {
        Some(Value::Array(a)) => a.clone(),
        Some(o @ Value::Object(_)) => vec![o.clone()],
        _ => vec![],
    };
    lista
        .iter()
        .map(|p| {
            let estado = p.get("estado").and_then(|e| e.as_str()).unwrap_or("").to_string();
            PasoVista {
                paso: p.get("paso").and_then(|e| e.as_str()).unwrap_or("").to_string(),
                clase: clase(&estado),
                estado,
                mensajes: textos(p.get("mensajes")),
            }
        })
        .collect()
}

#[cfg(test)]
pub mod pruebas {
    use super::*;

    pub fn fila(equipo: &str, tipo: &str, fase: &str, resultado: &str, minutos: i64) -> Fila {
        let momento = (Utc::now() - chrono::Duration::minutes(minutos)).to_rfc3339();
        let pasos = if resultado == "ok" { "[]" } else { r#"[{"paso":"Office","estado":"error","mensajes":["Copiado","No se encuentra el instalador"]}]"# };
        Fila {
            run_id: equipo.into(),
            revision: 1,
            contenido: format!(r#"{{"pasos":{pasos}}}"#),
            recibido: momento.clone(),
            origen: "api".into(),
            equipo: equipo.into(),
            equipo_anterior: String::new(),
            serie: String::new(),
            sala_id: "101".into(),
            sala_nombre: "Laboratorio 101".into(),
            sala_prefijo: "SEDWSA01LC01".into(),
            sala_cantidad: 6,
            tecnico: "Ana".into(),
            fase: fase.into(),
            tipo_equipo: tipo.into(),
            resultado: resultado.into(),
            errores: (resultado != "ok") as i64,
            avisos: 0,
            inicio: momento.clone(),
            fin: momento.clone(),
            momento,
            version: "1.0.0".into(),
            log_archivo: String::new(),
            log_bytes: 0,
            log_sha256: String::new(),
            log_estado: None,
            revisiones: 1,
        }
    }

    fn filas() -> Vec<Fila> {
        vec![
            fila("SEDWSA01LC0103", "alumno", "F2", "errores", 1),
            fila("SEDWSA01LC0101", "alumno", "F3", "ok", 2),
            fila("SEDWSA01LC0108", "alumno", "F1", "ok", 3),
            fila("SEDWSA01LC0100", "profesor", "F3", "ok", 4),
            fila("OTRO-PC", "alumno", "F2", "ok", 5),
        ]
    }

    #[test]
    fn sala_y_mapa() {
        let s = salas(&filas(), &[], 120).remove(0);
        // 6 esperados + el 08 (fuera de la cantidad) + profesor + uno con otro nombre; faltan 02, 04, 05 y 06
        assert_eq!((s.total, s.n_verif, s.n_error, s.n_sin_datos, s.mapa), (9, 2, 1, 4, 8));
        assert_eq!((s.pct, s.situacion), (22, "En configuración"));
        assert_eq!(s.faltan, vec!["02", "04", "05", "06"]);
        let (p, otros) = puestos(&s);
        assert_eq!(p.iter().map(|x| x.clase).collect::<Vec<_>>(), vec!["ok", "sin", "error", "sin", "sin", "sin", "sin", "f1"]);
        assert_eq!(p[2].num, "03");
        assert_eq!(otros.len(), 2);
        assert!(otros.iter().any(|x| x.num == "Profesor"));
    }

    #[test]
    fn errores_y_fases() {
        let s = salas(&filas(), &[], 120);
        let e = con_error(&s);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].pc.detalle, "Office: No se encuentra el instalador");
        assert_eq!(e[0].pc.fases.clone().map(|f| f.texto), ["Lista", "Error", "Falta"]);
        // Quien hizo cada fase sale de la ejecucion de esa fase
        let mut antes = fila("SEDWSA01LC0103", "alumno", "F1", "ok", 9);
        antes.tecnico = "Beto".into();
        let mut f = filas();
        f.push(antes);
        let s2 = salas(&f, &[], 120).remove(0);
        let q = s2.pcs.iter().find(|p| p.equipo == "SEDWSA01LC0103").unwrap().fases.clone().map(|f| f.quien.split(',').next().unwrap().to_string());
        assert_eq!(q, ["Beto", "Ana", ""]);
        assert_eq!(s2.personas, [("Ana".to_string(), 5), ("Beto".to_string(), 1)]);
        assert!(e[0].pc.que_hacer.iter().any(|x| x.contains("opción 2")));
        assert_eq!(buscar_equipos(&s, "lc0101").len(), 1);
        assert!(buscar_equipos(&s, "sed").is_empty());
        assert!(sala_calza(&s[0], "laborat") && sala_calza(&s[0], "101") && !sala_calza(&s[0], "sedwsa"));
    }

    #[test]
    fn resumen_del_inicio() {
        let f = filas();
        let r = resumen(&salas(&f, &[], 120), &f, 120);
        assert_eq!((r.salas, r.activas, r.total, r.verificados, r.errores, r.salas_error, r.sin_datos), (1, 1, 9, 2, 1, 1, 4));
        assert_eq!((r.ventana.as_str(), r.ultimo_valor.as_str()), ("en las últimas 2 h", "1 min"));
        assert_eq!(actividad(&f, 2).iter().map(|e| e.texto.clone()).collect::<Vec<_>>(), vec!["falló en la fase 2", "quedó verificado"]);
        let vacio = resumen(&[], &[], 120);
        assert_eq!((vacio.pct, vacio.total), (0, 0));
    }
}
