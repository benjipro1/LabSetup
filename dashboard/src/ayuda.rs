//! Que fallo en una ejecucion y que hacer. Las causas son las mismas de `Explicar-Error` (motor/LabSetup.ps1):
//! si se cambia una, cambiar la otra. Se deducen del mensaje del PC, asi que son "probables".

use serde_json::Value;

use crate::db::Fila;
use crate::vista;

pub struct Falla {
    /// Una linea: "Office: No se encuentra el instalador".
    pub resumen: String,
    pub causa: &'static str,
    pub pasos: Vec<String>,
    /// Todos los mensajes del paso que fallo.
    pub mensajes: Vec<String>,
}

/// Mensaje que mejor explica el error de un paso: el ultimo que suena a falla (un paso junta avisos y OK).
fn principal(mensajes: &[String]) -> Option<&String> {
    let malo = |m: &&String| {
        let m = m.to_lowercase();
        ["error", "fall", "no se ", "no qued", "no existe", "denegad", "incorrect", "cort", "sin "].iter().any(|p| m.contains(p))
    };
    mensajes.iter().rev().find(malo).or_else(|| mensajes.last())
}

/// Causa probable y si conviene algo antes de repetir la fase.
fn causa(mensaje: &str) -> (&'static str, &'static [&'static str]) {
    let m = mensaje.to_lowercase();
    let hay = |l: &[&str]| l.iter().any(|p| m.contains(p));
    let palabra = |l: &[&str]| m.split(|c: char| !c.is_alphanumeric()).any(|p| l.contains(&p));
    if hay(&["denegado", "denied", "no autorizado", "unauthorized"]) {
        ("Faltan permisos o el antivirus bloqueó la acción.", &["Abre INICIAR.bat como administrador."])
    } else if hay(&["no se encuentra", "cannot find", "could not find", "no existe", "does not exist"]) {
        ("Falta un archivo o se retiró el pendrive.", &["Vuelve a conectar el pendrive y revísalo con COMPROBAR.bat."])
    } else if hay(&["invitado", "guest"]) {
        ("El equipo habló con un servidor que no es el controlador de dominio. No es la clave.", &["Reinicia el equipo."])
    } else if palabra(&["red", "network", "rpc", "servidor", "server", "dominio", "domain", "timeout"]) || hay(&["tiempo de espera", "timed out", "time out"]) {
        ("Hay un problema de red o de dominio.", &["Revisa que el equipo esté en la red de la sala."])
    } else if hay(&["contrase", "password", "credencial", "credential", "logon", "inicio de sesi"]) {
        ("Usuario o contraseña incorrectos. Si la clave es la de siempre, puede ser la red.", &["Reinicia el equipo."])
    } else if hay(&["en uso", "being used", "in use"]) {
        ("Otro programa tiene abierto un archivo.", &["Reinicia el equipo."])
    } else {
        ("Es un error no previsto.", &[])
    }
}

fn repetir(fase: &str) -> String {
    match vista::numero_fase(fase) {
        Some(n @ 1..=2) => format!("En INICIAR.bat, elige la opción {n} para repetir la fase {n}."),
        Some(n) => format!("En INICIAR.bat, elige la opción {n} para verificar otra vez."),
        None => "Abre INICIAR.bat y repite la fase.".into(),
    }
}

pub fn de(f: &Fila) -> Falla {
    let v: Value = serde_json::from_str(&f.contenido).unwrap_or(Value::Null);
    let pasos = vista::pasos_de(&v);
    let malo = pasos.iter().rev().find(|p| p.estado == "error");
    let mensajes = malo.map(|p| p.mensajes.clone()).unwrap_or_default();
    let ultimo = "Si vuelve a fallar, ejecuta DIAGNOSTICO.bat y guarda el registro.".to_string();
    if f.resultado == "cortado" {
        return Falla {
            resumen: match malo {
                Some(p) if !p.paso.is_empty() => format!("Se cortó en «{}»", p.paso),
                _ => "Se cortó antes de terminar".into(),
            },
            causa: "Algo cerró el programa desde afuera: el antivirus, un reinicio o un corte de luz.",
            pasos: vec![repetir(&f.fase), ultimo],
            mensajes,
        };
    }
    let mensaje = principal(&mensajes).cloned().unwrap_or_default();
    let (causa, antes) = causa(&mensaje);
    let mut que: Vec<String> = antes.iter().map(|s| s.to_string()).collect();
    que.push(repetir(&f.fase));
    que.push(ultimo);
    let resumen = match (malo, mensaje.is_empty()) {
        (Some(p), false) => format!("{}: {mensaje}", p.paso),
        (Some(p), true) => format!("Falló «{}»", p.paso),
        (None, _) => format!("Terminó con {} error(es)", f.errores.max(1)),
    };
    Falla { resumen, causa, pasos: que, mensajes }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn causas_del_motor() {
        assert!(causa("Acceso denegado al instalar").0.contains("permisos"));
        assert!(causa("No se encuentra el instalador").0.contains("pendrive"));
        assert!(causa("Sin respuesta del servidor 192.0.2.10").0.contains("red"));
        assert!(causa("La contraseña no es correcta").0.contains("contraseña"));
        assert!(causa("El archivo está en uso").0.contains("Otro programa"));
        // El mensaje de Windows sobre invitados tambien menciona la red
        assert!(causa("Se bloquea el acceso de invitados no autenticado en la red").0.contains("No es la clave"));
        assert!(causa("Credenciales no validas").0.contains("contraseña"));
        // "red" es una palabra, no un pedazo de otra
        assert!(causa("No se pudo reducir el volumen").0.contains("no previsto"));
    }

    #[test]
    fn mensaje_principal() {
        let m = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(principal(&m(&["Copiado", "Office NO quedo instalado", "Limpieza lista"])).unwrap(), "Office NO quedo instalado");
        assert_eq!(principal(&m(&["a", "b"])).unwrap(), "b");
        assert!(principal(&[]).is_none());
    }
}
