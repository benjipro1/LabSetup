//! Preparar un pendrive: que archivos lleva (el motor, las salas elegidas, solo sus programas y solo sus claves) y el
//! .zip, que se arma mientras se descarga. El formato es el de docs/formato-datos.md.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use include_dir::{include_dir, Dir};
use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;

use crate::almacen;
use crate::cifrado::Cifrador;
use crate::claves::{self, Tipo};
use crate::config_salas::{self, Sala, Todo};
use crate::db::Db;
use crate::kit;
use crate::reporte::sha256_hex;

/// El motor que se escribe en los pendrives: el de esta misma version.
static MOTOR: Dir = include_dir!("$CARGO_MANIFEST_DIR/../motor");
/// Carpeta del pendrive donde va todo.
pub const CARPETA: &str = "LabSetup/";
/// Un pendrive en FAT32 no admite archivos mas grandes.
pub const MAX_FAT32: i64 = 4 * 1024 * 1024 * 1024 - 1;
/// Lo preparado se puede bajar durante este tiempo.
const VIGENCIA: Duration = Duration::from_secs(12 * 3600);
const MAX_PREPARADOS: usize = 30;

pub enum Fuente {
    /// Del motor, o escrito por el dashboard.
    Aqui(Vec<u8>),
    Guardado { donde: PathBuf, id: String, ruta: String },
}

pub struct Pieza {
    /// Dentro de `LabSetup/`, con `/`.
    pub ruta: String,
    pub bytes: i64,
    pub sha256: String,
    pub fuente: Fuente,
}

impl Pieza {
    fn aqui(ruta: impl Into<String>, datos: Vec<u8>) -> Pieza {
        Pieza { ruta: ruta.into(), bytes: datos.len() as i64, sha256: sha256_hex(&datos), fuente: Fuente::Aqui(datos) }
    }

    /// Escribe su contenido, descifrado.
    pub fn escribir(&self, c: &Cifrador, salida: &mut impl Write) -> io::Result<()> {
        match &self.fuente {
            Fuente::Aqui(d) => salida.write_all(d),
            Fuente::Guardado { donde, id, ruta } => almacen::leer(donde, c, id, ruta, self.bytes, |b| salida.write_all(b)),
        }
    }
}

/// Quien prepara el pendrive y donde reportan los PCs.
pub struct Para<'a> {
    pub nombre: &'a str,
    pub correo: &'a str,
    pub url: &'a str,
    pub token: &'a str,
    /// A quienes se ofrece en el PC al preguntar quien lo configura.
    pub operadores: &'a [String],
}

fn del_motor(d: &Dir, v: &mut Vec<Pieza>) {
    for f in d.files() {
        let r = f.path().to_string_lossy().replace('\\', "/");
        let ruta = r.strip_prefix("raiz/").map(str::to_string).unwrap_or_else(|| format!("motor/{r}"));
        v.push(Pieza::aqui(ruta, f.contents().to_vec()));
    }
    d.dirs().for_each(|x| del_motor(x, v));
}

fn bonito(v: &impl serde::Serialize) -> Vec<u8> {
    serde_json::to_vec_pretty(v).unwrap_or_default()
}

/// Los archivos guardados que llevan estas salas.
fn guardados<'a>(t: &'a Todo, salas: &[&Sala]) -> Vec<&'a almacen::Archivo> {
    let autologon = salas.iter().any(|s| !s.autologon.alumno.is_empty() || !s.autologon.profesor.is_empty());
    let netsupport = salas.iter().any(|s| s.modulos.netsupport.activo);
    t.archivos
        .iter()
        .filter(|a| a.presente)
        .filter(|a| match kit::pieza(&a.ruta) {
            Some(p) if p.ruta.starts_with("programas/autologon/") => autologon,
            Some(_) => netsupport,
            None => {
                t.programas.iter().any(|p| a.ruta.starts_with(&p.carpeta()) && salas.iter().any(|s| s.programas.iter().any(|x| x.id == p.id)))
                    || salas.iter().any(|s| a.ruta.starts_with(&s.carpeta()) && lo_usa(s, &a.ruta))
            }
        })
        .collect()
}

/// Un archivo propio de la sala, de algo que todavia instala.
fn lo_usa(s: &Sala, ruta: &str) -> bool {
    match ruta.split('/').nth(3).unwrap_or("") {
        "deepfreeze" => s.modulos.deepfreeze.activo && ruta == format!("{}{}", s.carpeta(), s.modulos.deepfreeze.instalador),
        "netsupport" => s.modulos.netsupport.activo,
        programa => s.programas.iter().any(|p| p.id == programa),
    }
}

/// `secretos.json` solo con las claves que usan estas salas.
fn secretos(db: &Db, c: &Cifrador, salas: &[&Sala], para: &Para) -> Result<Value, String> {
    let (mut redes, mut cuentas, mut office) = (Map::new(), Map::new(), Map::new());
    let (mut netsupport, mut acceso) = (json!({}), json!({}));
    for (g, valor) in claves::leer_todas(db, c)? {
        let poner = |m: &mut Map<String, Value>, k: &str| drop(m.insert(k.to_string(), valor.clone().into()));
        match g.tipo {
            Tipo::Red if salas.iter().any(|s| s.red.tipo != "cable" && s.red.ssid == g.nombre) => poner(&mut redes, &g.nombre),
            Tipo::Cuenta if salas.iter().any(|s| [&s.autologon.alumno, &s.autologon.profesor].iter().any(|x| x.eq_ignore_ascii_case(&g.nombre))) => poner(&mut cuentas, &g.nombre),
            Tipo::Office if salas.iter().any(|s| s.modulos.office.activo && s.modulos.office.claves.eq_ignore_ascii_case(&g.grupo)) => {
                if let Some(l) = office.entry(g.grupo.clone()).or_insert_with(|| json!([])).as_array_mut() {
                    l.push(json!({ "nombre": g.nombre, "clave": valor }));
                }
            }
            Tipo::Licencia if salas.iter().any(|s| s.modulos.netsupport.activo) => netsupport = serde_json::from_str(&valor).map_err(|e| e.to_string())?,
            Tipo::Acceso => acceso = serde_json::from_str(&valor).map_err(|e| e.to_string())?,
            _ => {}
        }
    }
    let texto = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    // Sin token la API esta desactivada: sin direccion, los reportes quedan en el pendrive para subirlos despues
    let url = if para.token.is_empty() { "" } else { para.url };
    let dashboard = json!({ "url": url, "token": para.token, "cfAccessClientId": texto(&acceso, "cfAccessClientId"), "cfAccessClientSecret": texto(&acceso, "cfAccessClientSecret") });
    Ok(json!({ "version": 1, "redes": redes, "cuentas": cuentas, "office": office, "netsupport": netsupport, "dashboard": dashboard }))
}

/// Salas elegidas, listas para ir en un pendrive. Err = por que no.
fn elegir<'a>(t: &'a Todo, ids: &[String]) -> Result<Vec<&'a Sala>, String> {
    let mut salas = Vec::new();
    for id in ids {
        let s = t.salas.iter().find(|s| s.id == *id).ok_or_else(|| format!("La sala {id} ya no existe. Recarga la página."))?;
        if let Some(f) = config_salas::faltas(t, s).iter().find(|f| f.grave) {
            return Err(format!("{} no está lista: {}", s.nombre, f.texto));
        }
        salas.push(s);
    }
    if salas.is_empty() { Err("Elige al menos una sala.".into()) } else { Ok(salas) }
}

/// Cuanto pesa y cuantos archivos lleva, y si alguno no cabe en FAT32.
pub fn peso(t: &Todo, ids: &[String]) -> Result<(i64, bool), String> {
    let g = guardados(t, &elegir(t, ids)?);
    Ok((g.iter().map(|a| a.bytes).sum(), g.iter().any(|a| a.bytes > MAX_FAT32)))
}

/// Como se llama el .zip: para que salas es y de que dia. Con una sola va tambien el comienzo del nombre de sus equipos,
/// que dice la sede. Ej.: LabSetup_Sala-101_SEDWSA01LC01_27-12-2026.zip
pub fn nombre_zip(t: &Todo, ids: &[String], dia: &str) -> String {
    let limpio = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    let mut v: Vec<&Sala> = t.salas.iter().filter(|s| ids.contains(&s.id)).collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    let cuales = match v[..] {
        [s] => format!("Sala-{}_{}", limpio(&s.id), limpio(&s.nomenclatura.prefijo_efectivo())),
        _ => {
            let mut c = format!("Salas-{}", v.iter().take(6).map(|s| limpio(&s.id)).collect::<Vec<_>>().join("-"));
            if v.len() > 6 {
                c += &format!("-y-{}-mas", v.len() - 6);
            }
            c
        }
    };
    format!("LabSetup_{cuales}_{dia}.zip")
}

/// Todo lo que lleva el pendrive, por ruta. Devuelve tambien los nombres de las salas.
pub fn armar(db: &Db, c: &Cifrador, ids: &[String], para: &Para) -> Result<(Vec<Pieza>, Vec<String>), String> {
    let t = Todo::leer(db).map_err(|e| e.to_string())?;
    let salas = elegir(&t, ids)?;
    let mut v = Vec::new();
    del_motor(&MOTOR, &mut v);
    let mut tecnico = json!({ "version": 1, "nombre": para.nombre, "operadores": para.operadores });
    if !para.correo.is_empty() {
        tecnico["cuenta"] = para.correo.into();
    }
    v.push(Pieza::aqui("config/tecnico.json", bonito(&tecnico)));
    v.push(Pieza::aqui("config/secretos.json", bonito(&secretos(db, c, &salas, para)?)));
    for s in &salas {
        v.push(Pieza::aqui(format!("{}sala.json", s.carpeta()), bonito(s)));
    }
    for p in t.programas.iter().filter(|p| salas.iter().any(|s| s.programas.iter().any(|x| x.id == p.id))) {
        v.push(Pieza::aqui(format!("{}programa.json", p.carpeta()), bonito(p)));
    }
    for a in guardados(&t, &salas) {
        v.push(Pieza { ruta: a.ruta.clone(), bytes: a.bytes, sha256: a.sha256.clone(), fuente: Fuente::Guardado { donde: db.ruta_archivo(&a.id), id: a.id.clone(), ruta: a.ruta.clone() } });
    }
    v.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    Ok((v, salas.iter().map(|s| s.nombre.clone()).collect()))
}

/// Escribe un .zip con esas piezas dentro de `carpeta` ("" = en la raiz). Va comprimido (poco): asi lo entiende
/// cualquier programa aunque se arme sobre la marcha.
pub fn comprimir<'a>(piezas: impl IntoIterator<Item = &'a Pieza>, carpeta: &str, c: &Cifrador, salida: impl Write) -> io::Result<()> {
    let mut z = zip::ZipWriter::new_stream(salida);
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
    for p in piezas {
        z.start_file(format!("{carpeta}{}", p.ruta), op.large_file(p.bytes > MAX_FAT32 / 2))?;
        p.escribir(c, &mut z)?;
    }
    z.finish()?.into_inner().flush()
}

/// Un pendrive preparado, mientras se baja. Tiene claves descifradas: solo vive en memoria y solo lo ve quien lo pidio.
pub struct Preparado {
    pub quien: String,
    /// Como se llama su .zip.
    pub zip: String,
    pub piezas: Vec<Pieza>,
    cuando: Instant,
}

#[derive(Default)]
pub struct Preparados(std::sync::Mutex<BTreeMap<String, Arc<Preparado>>>);

impl Preparados {
    pub fn guardar(&self, quien: &str, zip: String, piezas: Vec<Pieza>) -> (String, Arc<Preparado>) {
        let p = Arc::new(Preparado { quien: quien.into(), zip, piezas, cuando: Instant::now() });
        let id = hex::encode(rand::random::<[u8; 16]>());
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, x| x.cuando.elapsed() < VIGENCIA);
        while m.len() >= MAX_PREPARADOS {
            let Some(viejo) = m.iter().min_by_key(|x| x.1.cuando).map(|x| x.0.clone()) else { break };
            m.remove(&viejo);
        }
        m.insert(id.clone(), p.clone());
        (id, p)
    }
    pub fn buscar(&self, id: &str, quien: &str) -> Option<Arc<Preparado>> {
        let m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.get(id).filter(|p| p.quien == quien && p.cuando.elapsed() < VIGENCIA).cloned()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::pruebas::{base, subir};
    use crate::config_salas::{pruebas::escrito, Escrito, ProgramaSala};
    use crate::programas::{self, Programa};
    use std::io::Read;

    const PARA: Para = Para { nombre: "Ana Pérez", correo: "ana@ejemplo.local", url: "https://labsetup.ejemplo.cl", token: "token-de-prueba", operadores: &[] };

    fn cargar(db: &Db, c: &Cifrador) {
        for p in &kit::PIEZAS {
            subir(db, c, p.ruta, b"MZ del kit").unwrap();
        }
        for n in [
            claves::red("LAB_WIFI", "clave-uno"), claves::red("OTRA_RED", "clave-dos"),
            claves::cuenta(r"EJEMPLO\lab-alumno", "clave-tres"), claves::cuenta(r"EJEMPLO\otra", "clave-cuatro"),
            claves::office("office-2024", "ProPlus", "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"), claves::office("office-viejo", "ProPlus", "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"),
            claves::licencia("EJEMPLO", "NSS0", "10", "COD"), claves::acceso("abc.access", "0123456789012345678901"),
        ] {
            claves::guardar(db, c, "ana", n.unwrap()).unwrap();
        }
        for id in ["visor", "editor"] {
            let p = Programa { id: id.into(), nombre: id.into(), tipo: "msi".into(), instalador: "x.msi".into(), ..Default::default() };
            programas::guardar(db, "ana", &p, "x").unwrap();
            subir(db, c, &format!("programas/{id}/x.msi"), b"msi").unwrap();
        }
        for (codigo, e) in [
            ("01", Escrito { netsupport: true, office: true, conjunto: "office-2024".into(), deepfreeze: true, instalador: "DF.exe".into(), programas: vec![ProgramaSala { id: "visor".into(), aplica_a: "todos".into() }], ..escrito("01") }),
            ("02", Escrito { red: "cable".into(), alumno: String::new(), ..escrito("02") }),
            ("03", Escrito { deepfreeze: true, ..escrito("03") }),
        ] {
            config_salas::guardar(db, "ana", "Ana", &e).unwrap().unwrap();
            if codigo == "01" {
                subir(db, c, "salas/Sala101/archivos/deepfreeze/DF.exe", b"MZ df").unwrap();
                subir(db, c, "salas/Sala101/archivos/netsupport/client32u.ini", b"0x0").unwrap();
                subir(db, c, "salas/Sala101/archivos/editor/viejo.ini", b"ya no lo usa").unwrap();
            }
        }
    }

    fn texto(v: &[Pieza], ruta: &str) -> String {
        match &v.iter().find(|p| p.ruta == ruta).unwrap().fuente {
            Fuente::Aqui(d) => String::from_utf8(d.clone()).unwrap(),
            _ => panic!(),
        }
    }

    #[test]
    fn solo_lo_que_usan_las_salas() {
        let (dir, db, c) = base("pendrive");
        cargar(&db, &c);
        let (v, nombres) = armar(&db, &c, &["101".into()], &PARA).unwrap();
        assert_eq!(nombres, ["Sala 101"]);
        let hay = |r: &str| v.iter().any(|p| p.ruta == r);
        for r in ["INICIAR.bat", "LEEME.txt", "motor/LabSetup.ps1", "motor/modulos/Red.ps1", "config/tecnico.json", "programas/netsupport/Setup.exe", "programas/autologon/Autologon64.exe",
            "programas/visor/programa.json", "programas/visor/x.msi", "salas/Sala101/sala.json", "salas/Sala101/archivos/deepfreeze/DF.exe", "salas/Sala101/archivos/netsupport/client32u.ini"] {
            assert!(hay(r), "{r}");
        }
        for r in ["programas/editor/x.msi", "programas/editor/programa.json", "salas/Sala102/sala.json", "salas/Sala101/archivos/editor/viejo.ini", "motor/raiz/INICIAR.bat"] {
            assert!(!hay(r), "{r}");
        }
        let s: Value = serde_json::from_str(&texto(&v, "config/secretos.json")).unwrap();
        assert_eq!(s["redes"], json!({ "LAB_WIFI": "clave-uno" }));
        assert_eq!(s["cuentas"], json!({ r"EJEMPLO\lab-alumno": "clave-tres" }));
        assert_eq!(s["office"].as_object().unwrap().keys().collect::<Vec<_>>(), ["office-2024"]);
        assert_eq!((s["netsupport"]["serie"].as_str(), s["dashboard"]["cfAccessClientId"].as_str()), (Some("NSS0"), Some("abc.access")));
        assert_eq!(s["dashboard"]["url"], PARA.url);
        // Una sala por cable, sin nada: ninguna clave de las otras
        let (v, _) = armar(&db, &c, &["102".into()], &Para { token: "", ..PARA }).unwrap();
        let t = texto(&v, "config/secretos.json");
        assert!(!t.contains("clave-") && !t.contains("NSS0") && !t.contains("XXXXX") && !t.contains("ejemplo.cl"), "{t}");
        assert!(!v.iter().any(|p| p.ruta.starts_with("programas/")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn el_zip_dice_para_que_salas_es() {
        let (dir, db, c) = base("pendrive-nombre");
        cargar(&db, &c);
        let t = Todo::leer(&db).unwrap();
        let n = |ids: &[&str]| nombre_zip(&t, &ids.iter().map(|i| i.to_string()).collect::<Vec<_>>(), "27-12-2026");
        assert_eq!(n(&["101"]), "LabSetup_Sala-101_SEDWSA01LC01_27-12-2026.zip");
        assert_eq!(n(&["102", "101"]), "LabSetup_Salas-101-102_27-12-2026.zip");
        let mut muchas = Todo::leer(&db).unwrap();
        let ids: Vec<String> = (1..=8).map(|i| format!("30{i}")).collect();
        muchas.salas = ids.iter().map(|i| Sala { id: i.clone(), ..Default::default() }).collect();
        assert_eq!(nombre_zip(&muchas, &ids, "x"), "LabSetup_Salas-301-302-303-304-305-306-y-2-mas_x.zip");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn una_sala_incompleta_no_va() {
        let (dir, db, c) = base("pendrive-falta");
        cargar(&db, &c);
        let falla = |ids: &[&str]| armar(&db, &c, &ids.iter().map(|i| i.to_string()).collect::<Vec<_>>(), &PARA).err().unwrap();
        assert!(falla(&["101", "103"]).contains("Sala 103 no está lista"));
        assert!(falla(&["999"]).contains("ya no existe"));
        assert!(falla(&[]).contains("Elige"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn el_zip_trae_todo_igual() {
        let (dir, db, c) = base("pendrive-zip");
        cargar(&db, &c);
        let (v, _) = armar(&db, &c, &["101".into(), "102".into()], &PARA).unwrap();
        let mut datos = Vec::new();
        comprimir(&v, CARPETA, &c, &mut datos).unwrap();
        let mut z = zip::ZipArchive::new(io::Cursor::new(datos)).unwrap();
        assert_eq!(z.len(), v.len());
        for p in &v {
            let mut b = Vec::new();
            z.by_name(&format!("LabSetup/{}", p.ruta)).unwrap().read_to_end(&mut b).unwrap();
            assert_eq!((sha256_hex(&b), b.len() as i64), (p.sha256.clone(), p.bytes), "{}", p.ruta);
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn lo_preparado_es_de_quien_lo_pidio() {
        let p = Preparados::default();
        let (id, _) = p.guardar("ana", String::new(), vec![]);
        assert!(p.buscar(&id, "ana").is_some());
        assert!(p.buscar(&id, "beto").is_none() && p.buscar("x", "ana").is_none());
        for _ in 0..MAX_PREPARADOS {
            p.guardar("beto", String::new(), vec![]);
        }
        assert!(p.buscar(&id, "ana").is_none(), "se van los mas antiguos");
    }
}
