//! Averigua como instalar un programa sin ventanas a partir de su archivo: MSI, Inno Setup, NSIS, InstallShield, WiX o
//! WinRAR. Lee el nombre del producto del propio instalador, para comprobar despues que quedo instalado. Si no lo
//! reconoce, propone "con asistente": siempre funciona, pero hay que completarlo en cada PC.

use std::io::{Read, Seek, SeekFrom};

use crate::programas::Verificar;

#[derive(Debug, PartialEq, Eq)]
pub struct Detectado {
    /// Tipo de programa.json.
    pub tipo: &'static str,
    pub argumentos: &'static str,
    pub nombre: String,
    pub version: String,
    pub verificar: Verificar,
}

const COMIENZO: u64 = 4 * 1024 * 1024;
const FINAL: u64 = 1024 * 1024;
/// Textos que delatan a cada empaquetador y con que argumentos se instala solo.
const FIRMAS: [(&[&str], &str); 5] = [
    (&["Inno Setup"], "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-"),
    (&["Nullsoft", "NSIS"], "/S"),
    (&[".wixburn", "WixBundle"], "/quiet /norestart"),
    (&["InstallShield"], "/s /v\"/qn /norestart\""),
    (&["WinRAR SFX", "RarSFX"], "/S"),
];
const RUIDO: [&str; 14] = ["setup", "installer", "install", "instalador", "win64", "win32", "x64", "x86", "amd64", "arm64", "es", "en", "full", "offline"];

fn utf16(t: &str) -> Vec<u8> {
    t.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn buscar(b: &[u8], que: &[u8]) -> Option<usize> {
    b.windows(que.len()).position(|w| w == que)
}

fn leer_parte(r: &mut (impl Read + Seek), desde: u64, largo: u64) -> Vec<u8> {
    let mut v = Vec::new();
    if r.seek(SeekFrom::Start(desde)).is_ok() {
        let _ = r.take(largo).read_to_end(&mut v);
    }
    v
}

/// Un dato de la ficha de version del .exe (el que muestra Windows en Propiedades > Detalles).
fn ficha(b: &[u8], clave: &str) -> Option<String> {
    let mut llave = utf16(clave);
    llave.extend([0, 0]);
    let i = buscar(b, &llave)?;
    // El valor parte en el siguiente multiplo de 4, contando desde el inicio de la ficha (6 bytes antes de la clave)
    let largo = 6 + llave.len();
    let desde = i + llave.len() + (4 - largo % 4) % 4;
    let v: Vec<u16> = b.get(desde..)?.chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).take(200).take_while(|x| *x != 0).collect();
    let t = String::from_utf16(&v).ok()?.trim().to_string();
    (!t.is_empty() && !t.chars().any(char::is_control)).then_some(t)
}

/// Donde esta la seccion de recursos (.rsrc) de un .exe: posicion y largo.
fn recursos(b: &[u8]) -> Option<(u64, u64)> {
    let u32_en = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let u16_en = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let pe = u32_en(0x3c)?;
    if b.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let (cuantas, opcional) = (u16_en(pe + 6)?, u16_en(pe + 20)?);
    (0..cuantas).map(|n| pe + 24 + opcional + n * 40).find(|s| b.get(*s..*s + 8) == Some(b".rsrc\0\0\0")).and_then(|s| Some((u32_en(s + 20)? as u64, u32_en(s + 16)? as u64)))
}

fn propiedades_msi(r: impl Read + Seek) -> Option<(String, String)> {
    let mut p = msi::Package::open(r).ok()?;
    let mut valor = |cual: &str| {
        let q = msi::Select::table("Property").with(msi::Expr::col("Property").eq(msi::Expr::string(cual)));
        p.select_rows(q).ok().and_then(|mut f| f.next()).and_then(|f| f[1].as_str().map(str::to_string)).unwrap_or_default()
    };
    Some((valor("ProductName"), valor("ProductVersion")))
}

fn juntar<'a>(p: impl Iterator<Item = &'a str>) -> String {
    p.collect::<Vec<_>>().join(" ")
}

/// "VLC media player Setup" -> "VLC media player".
fn limpiar(t: &str) -> String {
    let t = ["Setup", "Installer", "Instalador"].iter().fold(t.to_string(), |t, r| t.replace(r, ""));
    juntar(t.split_whitespace()).trim_matches([' ', '-', '_']).to_string()
}

/// "vlc-3.0.24-win64.exe" -> "Vlc".
pub fn nombre_desde_archivo(archivo: &str) -> String {
    let archivo = archivo.rsplit(['/', '\\']).next().unwrap_or(archivo);
    let base = match archivo.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() && e.len() <= 4 => b,
        _ => archivo,
    };
    let v: Vec<String> = base
        .split(['-', '_', ' ', '.'])
        .filter(|p| !p.is_empty() && !p.chars().any(|c| c.is_ascii_digit()) && !RUIDO.contains(&p.to_lowercase().as_str()))
        .map(|p| p.chars().take(1).flat_map(char::to_uppercase).chain(p.chars().skip(1)).collect())
        .collect();
    if v.is_empty() { base.to_string() } else { v.join(" ") }
}

/// Que buscar en "Programas instalados": el nombre sin la version ni "(x64)", que cambian entre equipos.
pub fn como_comprobar(nombre: &str) -> Verificar {
    let mut dentro = 0;
    let sin: String = nombre
        .chars()
        .map(|c| match c {
            '(' => { dentro += 1; ' ' }
            ')' => { dentro = (dentro - 1).max(0); ' ' }
            _ if dentro > 0 => ' ',
            _ => c,
        })
        .collect();
    let es_version = |p: &str| {
        let p = p.trim_start_matches(['v', 'V']);
        !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    let base = juntar(sin.split_whitespace().filter(|p| !es_version(p) && *p != "-").take(3));
    if base.chars().count() >= 3 { Verificar { tipo: "desinstalar".into(), valor: base } } else { Verificar::default() }
}

/// `archivo`: su nombre, por si adentro no dice como se llama.
pub fn analizar(archivo: &str, mut r: impl Read + Seek) -> Detectado {
    let (mut tipo, mut argumentos) = ("asistente", "");
    let (mut nombre, version): (String, String);
    if archivo.to_lowercase().ends_with(".msi") {
        tipo = "msi";
        (nombre, version) = propiedades_msi(r).unwrap_or_default();
    } else {
        let total = r.seek(SeekFrom::End(0)).unwrap_or(0);
        let comienzo = leer_parte(&mut r, 0, COMIENZO);
        let desde = COMIENZO.max(total.saturating_sub(FINAL));
        let fin = if desde < total { leer_parte(&mut r, desde, FINAL) } else { vec![] };
        let tiene = |t: &str| [&comienzo, &fin].iter().any(|b| buscar(b, t.as_bytes()).is_some() || buscar(b, &utf16(t)).is_some());
        if let Some(f) = FIRMAS.iter().find(|f| f.0.iter().any(|t| tiene(t))) {
            (tipo, argumentos) = ("exe-silencioso", f.1);
        }
        let rsrc = recursos(&comienzo).map(|(d, l)| leer_parte(&mut r, d, l.min(2 * COMIENZO))).unwrap_or_default();
        let dato = |claves: [&str; 2]| claves.iter().find_map(|c| ficha(&rsrc, c).or_else(|| ficha(&comienzo, c))).unwrap_or_default();
        nombre = limpiar(&dato(["ProductName", "FileDescription"]));
        version = dato(["ProductVersion", "FileVersion"]);
    }
    nombre = juntar(nombre.split_whitespace()).chars().take(80).collect();
    if nombre.is_empty() {
        nombre = nombre_desde_archivo(archivo);
    }
    let version = version.split_whitespace().next().unwrap_or("").chars().take(30).collect();
    Detectado { tipo, argumentos, verificar: como_comprobar(&nombre), nombre, version }
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use std::io::Cursor;

    /// Un .exe ficticio con su ficha de version y, si se pide, el texto del empaquetador.
    pub fn exe(producto: &str, version: &str, firma: &str) -> Vec<u8> {
        let mut b = b"MZ".to_vec();
        b.resize(1000, 0);
        for (k, v) in [("ProductName", producto), ("ProductVersion", version)] {
            if v.is_empty() {
                continue;
            }
            b.resize(b.len().next_multiple_of(4) + 6, 1);
            let inicio = b.len() - 6;
            b.extend(utf16(k));
            b.extend([0, 0]);
            while (b.len() - inicio) % 4 != 0 {
                b.push(0);
            }
            b.extend(utf16(v));
            b.extend([0, 0]);
        }
        b.extend(firma.as_bytes());
        b
    }

    fn ver(archivo: &str, b: Vec<u8>) -> Detectado {
        analizar(archivo, Cursor::new(b))
    }

    #[test]
    fn reconoce_los_empaquetadores() {
        let d = ver("x.exe", exe("Visor de ejemplo Setup", "3.1.0 ", "Inno Setup Setup Data (6.2.0)"));
        assert_eq!((d.tipo, d.nombre.as_str(), d.version.as_str()), ("exe-silencioso", "Visor de ejemplo", "3.1.0"));
        assert!(d.argumentos.starts_with("/VERYSILENT"));
        assert_eq!(d.verificar.valor, "Visor de ejemplo");
        for (firma, args) in [("NullsoftInst", "/S"), (".wixburn8", "/quiet /norestart"), ("InstallShield", "/s /v\"/qn /norestart\"")] {
            assert_eq!(ver("x.exe", exe("X", "", firma)).argumentos, args);
        }
        // Tambien en UTF-16 y al final de un archivo grande
        let mut b = exe("Grande", "1", "");
        b.resize(6 * 1024 * 1024 + 1, 0);
        b.extend(utf16("Inno Setup"));
        assert_eq!(ver("x.exe", b).tipo, "exe-silencioso");
        let d = ver("algo.exe", exe("", "", ""));
        assert_eq!((d.tipo, d.argumentos), ("asistente", ""));
    }

    #[test]
    fn nombre_si_no_dice_cual_es() {
        assert_eq!(ver("vlc-3.0.24-win64.exe", b"MZ".to_vec()).nombre, "Vlc");
        assert_eq!(nombre_desde_archivo("7z2408-x64.exe"), "7z2408-x64");
        assert_eq!(nombre_desde_archivo("editor_de_mapas Setup.msi"), "Editor De Mapas");
        assert_eq!(ver("roto.msi", b"no es msi".to_vec()).tipo, "msi");
    }

    #[test]
    fn que_buscar_para_comprobar() {
        for (n, v) in [("7-Zip 24.08 (x64)", "7-Zip"), ("Visor de ejemplo Pro 2024", "Visor de ejemplo"), ("Mozilla Firefox (x64 es-ES)", "Mozilla Firefox"), ("Editor v3.2", "Editor")] {
            assert_eq!(como_comprobar(n).valor, v, "{n}");
        }
        assert_eq!(como_comprobar("R 4.4").tipo, "ninguno");
    }

    #[test]
    fn lee_un_msi() {
        let mut p = msi::Package::create(msi::PackageType::Installer, Cursor::new(Vec::new())).unwrap();
        p.create_table("Property", vec![msi::Column::build("Property").primary_key().id_string(72), msi::Column::build("Value").text_string(0)]).unwrap();
        let fila = |a: &str, b: &str| vec![msi::Value::from(a), msi::Value::from(b)];
        p.insert_rows(msi::Insert::into("Property").row(fila("ProductName", "Visor de ejemplo")).row(fila("ProductVersion", "2.5.0"))).unwrap();
        let b = p.into_inner().unwrap().into_inner();
        let d = ver("v.msi", b);
        assert_eq!((d.tipo, d.nombre.as_str(), d.version.as_str()), ("msi", "Visor de ejemplo", "2.5.0"));
    }
}
