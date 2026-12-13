// Revisa el area de trabajo con las mismas reglas que COMPROBAR.bat del motor, para avisar ANTES de llegar a
// la sala. Los mensajes estan escritos para operadores (que hacer), no para informaticos.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace LabSetup
{
    public enum Nivel { Ok, Aviso, Error }

    public class Hallazgo
    {
        public Nivel Nivel;
        public string Ambito;   // "General", "Sala 101", "Programa 7zip"
        public string Mensaje;
        public override string ToString() => $"[{Nivel}] {Ambito}: {Mensaje}";
    }

    public static class Validador
    {
        public static List<Hallazgo> Revisar(AreaTrabajo at, IEnumerable<SalaEnDisco> salas = null)
        {
            var r = new List<Hallazgo>();
            void H(Nivel n, string a, string m) => r.Add(new Hallazgo { Nivel = n, Ambito = a, Mensaje = m });

            var todas = at.Salas();
            salas = salas?.ToList() ?? todas;
            var sec = at.LeerSecretos();
            var progs = at.Programas().ToDictionary(p => p.Programa.Id, StringComparer.OrdinalIgnoreCase);
            foreach (var p in at.Problemas) H(Nivel.Error, "General", $"No se pudo leer un archivo de datos ({p}).");
            if (!todas.Any()) H(Nivel.Aviso, "General", "Todavía no hay salas. Crea la primera con \"Nueva sala\".");
            var kit = KitBase.Faltantes(at);

            foreach (var a in todas)
                foreach (var b in todas)
                    if (a != b && b.Sala.Nomenclatura.PrefijoEfectivo.StartsWith(a.Sala.Nomenclatura.PrefijoEfectivo, StringComparison.OrdinalIgnoreCase))
                        H(Nivel.Error, $"Sala {a.Sala.Id}", $"Sus equipos se llaman casi igual que los de la sala {b.Sala.Id}: revisa la ubicación de ambas.");

            bool algunAutologon = false;
            foreach (var sd in salas)
            {
                var s = sd.Sala; string amb = $"Sala {s.Id}";
                var n = s.Nomenclatura;
                if (!Sala.IdValido(s.Id)) H(Nivel.Error, amb, "El número de sala solo puede tener letras, números y guiones.");
                if (!Regex.IsMatch(n.PrefijoEfectivo, "^[A-Z0-9-]+$")) H(Nivel.Error, amb, "El nombre de los equipos tiene caracteres no permitidos (solo letras sin tilde, números y guiones).");
                if (n.Largo > 15) H(Nivel.Error, amb, $"El nombre de los equipos ({n.NombreEquipo(1)}) tiene {n.Largo} caracteres y Windows admite 15.");
                if (n.CantidadEquipos < 1 || n.CantidadEquipos > Math.Pow(10, n.DigitosEquipo) - 1) H(Nivel.Error, amb, "La cantidad de equipos no es válida.");

                if (s.Red.EsWifi)
                {
                    if (string.IsNullOrWhiteSpace(s.Red.Ssid)) H(Nivel.Error, amb, "Falta elegir la red Wi-Fi.");
                    else if (!sec.Redes.TryGetValue(s.Red.Ssid, out var k) || string.IsNullOrEmpty(k)) H(Nivel.Error, amb, $"Falta la contraseña del Wi-Fi \"{s.Red.Ssid}\" (pantalla Contraseñas).");
                }
                if (s.Dominio.Unir && (string.IsNullOrWhiteSpace(s.Dominio.Fqdn) || string.IsNullOrWhiteSpace(s.Dominio.Netbios)))
                    H(Nivel.Error, amb, "Falta el nombre del dominio.");

                foreach (var c in new[] { s.Autologon.Alumno, s.Autologon.Profesor }.Where(c => !string.IsNullOrWhiteSpace(c)))
                {
                    algunAutologon = true;
                    if (!sec.Cuentas.TryGetValue(c, out var k) || string.IsNullOrEmpty(k)) H(Nivel.Aviso, amb, $"No está guardada la contraseña de {c}: se pedirá en cada PC.");
                }

                var m = s.Modulos;
                if (m.NetSupport.Activo)
                {
                    if (kit.Contains("instalador de NetSupport") || kit.Contains("licencia de NetSupport") || kit.Contains("CKSINI.exe"))
                        H(Nivel.Error, amb, "Usa NetSupport, pero el kit base no está completo. Pídeselo al técnico a cargo.");
                    else if (!NetSupportIni.EsDeSala(Path.Combine(sd.Dir, "archivos", "netsupport", "client32u.ini"), m.NetSupport.RoomSpec))
                        H(Nivel.Error, amb, "Falta la configuración de NetSupport de esta sala: abre la sala y guárdala de nuevo.");
                }
                if (m.Office.Activo && (string.IsNullOrWhiteSpace(m.Office.Claves) || !sec.Office.TryGetValue(m.Office.Claves, out var lista) || !lista.Any(c => Secretos.ClaveOfficeValida(c.Clave))))
                    H(Nivel.Error, amb, "Activa Office, pero el kit base no tiene claves de Office. Pídeselas al técnico a cargo.");
                if (m.DeepFreeze.Activo && (string.IsNullOrWhiteSpace(m.DeepFreeze.Instalador) || !File.Exists(Path.Combine(sd.Dir, m.DeepFreeze.Instalador.Replace('/', '\\')))))
                    H(Nivel.Error, amb, "Falta el instalador de Deep Freeze de esta sala (se descarga desde la consola de Faronics).");
                foreach (var ps in s.Programas)
                {
                    if (!progs.TryGetValue(ps.Id, out var p)) { H(Nivel.Error, amb, $"Usa el programa \"{ps.Id}\", que ya no está en Programas."); continue; }
                    foreach (var arch in p.Programa.ArchivosPorSala)
                        if (!File.Exists(Path.Combine(sd.Dir, "archivos", p.Programa.Id, arch.Replace('/', '\\'))))
                            H(Nivel.Error, amb, $"{p.Programa.Nombre} necesita el archivo \"{arch}\" de esta sala.");
                }
                if (!r.Any(h => h.Ambito == amb && h.Nivel == Nivel.Error)) H(Nivel.Ok, amb, $"Lista: {n.NombreEquipo(1)} a {n.NombreEquipo(n.CantidadEquipos)}");
            }

            if (algunAutologon && kit.Contains("Autologon64.exe")) H(Nivel.Error, "General", "Falta Autologon en el kit base. Pídeselo al técnico a cargo.");

            foreach (var p in progs.Values)
            {
                string amb = $"Programa {p.Programa.Nombre}";
                if (string.IsNullOrEmpty(p.Programa.Instalador) || !(File.Exists(p.RutaInstalador) || Directory.Exists(p.RutaInstalador)))
                    H(Nivel.Error, amb, "Falta el instalador: vuelve a elegirlo en Programas.");
                foreach (var a in p.Programa.Acciones.Where(a => a.Tipo == "plantilla" || a.Tipo == "copiar"))
                    if (string.IsNullOrEmpty(a.Origen) || !(File.Exists(Path.Combine(p.Dir, a.Origen)) || Directory.Exists(Path.Combine(p.Dir, a.Origen))))
                        H(Nivel.Error, amb, $"Falta el archivo \"{a.Origen}\" de sus opciones avanzadas.");
                if (p.Programa.Verificar.Tipo == "ninguno") H(Nivel.Aviso, amb, "No se puede comprobar solo si quedó instalado: revísalo a mano en el primer PC.");
            }
            return r;
        }
    }
}
