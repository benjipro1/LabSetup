//! "Kit base": lo que se prepara una vez y usan todas las salas (NetSupport, Autologon, licencia, claves de Office y
//! nomenclatura). Lo manejan los administradores.

use crate::almacen::Archivo;
use crate::claves::{Guardada, Tipo};

/// Un archivo del kit, con su lugar en el pendrive.
pub struct Pieza {
    pub ruta: &'static str,
    pub nombre: &'static str,
    /// Para que sirve, en una frase.
    pub detalle: &'static str,
    pub obligatoria: bool,
    /// Tipos de archivo que ofrece el navegador al elegirlo.
    pub acepta: &'static str,
    /// Como puede llamarse al buscarlo en una carpeta (en minusculas, el preferido primero).
    pub nombres: &'static str,
}

pub const PIEZAS: [Pieza; 5] = [
    Pieza {
        ruta: "programas/netsupport/Setup.exe",
        nombre: "Instalador de NetSupport",
        detalle: "El Setup.exe de NetSupport School.",
        obligatoria: true,
        acepta: ".exe",
        nombres: "setup.exe",
    },
    Pieza {
        ruta: "programas/netsupport/CKSINI.exe",
        nombre: "CKSINI.exe",
        detalle: "Prepara la configuración de cada sala. Lo entrega NetSupport.",
        obligatoria: true,
        acepta: ".exe",
        nombres: "cksini.exe",
    },
    Pieza {
        ruta: "programas/netsupport/plantilla-client32u.ini",
        nombre: "Plantilla client32u.ini",
        detalle: "La configuración de un PC de alumno que ya funcione.",
        obligatoria: true,
        acepta: ".ini",
        nombres: "plantilla-client32u.ini,client32u.ini",
    },
    Pieza {
        ruta: "programas/netsupport/plantilla-client32.ini",
        nombre: "Plantilla client32.ini",
        detalle: "Del mismo PC, si también la tiene.",
        obligatoria: false,
        acepta: ".ini",
        nombres: "plantilla-client32.ini,client32.ini",
    },
    Pieza {
        ruta: "programas/autologon/Autologon64.exe",
        nombre: "Autologon64.exe",
        detalle: "Hace que los PCs inicien sesión solos. Es de Microsoft Sysinternals.",
        obligatoria: true,
        acepta: ".exe",
        nombres: "autologon64.exe",
    },
];

pub fn pieza(ruta: &str) -> Option<&'static Pieza> {
    PIEZAS.iter().find(|p| p.ruta == ruta)
}

/// Lo que falta del kit base (vacio = completo).
pub fn faltantes(archivos: &[Archivo], claves: &[Guardada]) -> Vec<&'static str> {
    let mut f: Vec<_> = PIEZAS.iter().filter(|p| p.obligatoria && !archivos.iter().any(|a| a.presente && a.ruta == p.ruta)).map(|p| p.nombre).collect();
    for (tipo, nombre) in [(Tipo::Licencia, "Licencia de NetSupport"), (Tipo::Office, "Claves de Office")] {
        if !claves.iter().any(|c| c.tipo == tipo) {
            f.push(nombre);
        }
    }
    f
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::{self, pruebas::{base, subir}};
    use crate::claves;

    #[test]
    fn dice_que_falta() {
        let (dir, db, c) = base("kit");
        let falta = || faltantes(&almacen::lista(&db, "").unwrap(), &claves::lista(&db).unwrap());
        assert_eq!(falta(), ["Instalador de NetSupport", "CKSINI.exe", "Plantilla client32u.ini", "Autologon64.exe", "Licencia de NetSupport", "Claves de Office"]);
        for p in PIEZAS.iter().filter(|p| p.obligatoria) {
            subir(&db, &c, p.ruta, b"MZ de ejemplo").unwrap();
        }
        claves::guardar(&db, &c, "ana", claves::licencia("EJEMPLO", "NSS0", "100", "X").unwrap()).unwrap();
        assert_eq!(falta(), ["Claves de Office"]);
        claves::guardar(&db, &c, "ana", claves::office("o", "p", "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX").unwrap()).unwrap();
        assert!(falta().is_empty());
        // Un respaldo restaurado sin los instaladores
        let a = almacen::buscar(&db, PIEZAS[0].ruta).unwrap().unwrap();
        std::fs::remove_file(db.ruta_archivo(&a.id)).unwrap();
        assert_eq!(falta(), ["Instalador de NetSupport"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn las_rutas_del_kit_son_validas() {
        for p in &PIEZAS {
            almacen::ruta_valida(p.ruta).unwrap();
        }
    }
}
