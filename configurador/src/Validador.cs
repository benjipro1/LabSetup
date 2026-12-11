// Revisa el area de trabajo (o un pendrive ya preparado: misma estructura) con las mismas reglas que
// COMPROBAR.bat del motor, para avisar ANTES de llegar a la sala.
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
            foreach (var p in at.Problemas) H(Nivel.Error, "General", p);
            if (!todas.Any()) H(Nivel.Aviso, "General", "Todavia no hay salas.");

            // Prefijos: uno no puede ser el comienzo de otro (el motor no sabria de que sala es un equipo)
            foreach (var a in todas)
                foreach (var b in todas)
                    if (a != b && b.Sala.Nomenclatura.PrefijoEfectivo.StartsWith(a.Sala.Nomenclatura.PrefijoEfectivo, StringComparison.OrdinalIgnoreCase))
                        H(Nivel.Error, $"Sala {a.Sala.Id}", $"Su prefijo {a.Sala.Nomenclatura.PrefijoEfectivo} es el comienzo del de la sala {b.Sala.Id} ({b.Sala.Nomenclatura.PrefijoEfectivo}).");

            bool algunAutologon = false;
            foreach (var sd in salas)
            {
                var s = sd.Sala; string amb = $"Sala {s.Id}";
                var n = s.Nomenclatura;
                if (!Sala.IdValido(s.Id)) H(Nivel.Error, amb, "El id solo admite letras, numeros y '-'.");
                if (!Regex.IsMatch(n.PrefijoEfectivo, "^[A-Z0-9-]+$")) H(Nivel.Error, amb, $"Prefijo '{n.PrefijoEfectivo}' invalido (solo A-Z, 0-9 y -).");
                if (n.Largo > 15) H(Nivel.Error, amb, $"{n.NombreEquipo(1)} tiene {n.Largo} caracteres: Windows admite 15.");
                if (n.DigitosEquipo < 1 || n.DigitosEquipo > 4) H(Nivel.Error, amb, "Digitos del numero de equipo: entre 1 y 4.");
                if (n.CantidadEquipos < 1 || n.CantidadEquipos > Math.Pow(10, n.DigitosEquipo) - 1) H(Nivel.Error, amb, $"Cantidad de equipos fuera de rango para {n.DigitosEquipo} digito(s).");
                if (!string.IsNullOrWhiteSpace(n.NumeroProfesor) && !Regex.IsMatch(n.NumeroProfesor.Trim(), @"^\d+$")) H(Nivel.Error, amb, "El numero del profesor debe ser un numero.");

                if (s.Red.EsWifi)
                {
                    if (string.IsNullOrWhiteSpace(s.Red.Ssid)) H(Nivel.Error, amb, "Red Wi-Fi sin nombre (SSID).");
                    else if (!sec.Redes.TryGetValue(s.Red.Ssid, out var k) || string.IsNullOrEmpty(k)) H(Nivel.Error, amb, $"Falta la clave del Wi-Fi '{s.Red.Ssid}' (Claves > Redes).");
                }
                if (s.Dominio.Unir && (string.IsNullOrWhiteSpace(s.Dominio.Fqdn) || string.IsNullOrWhiteSpace(s.Dominio.Netbios)))
                    H(Nivel.Error, amb, "Para unir al dominio faltan el nombre completo (FQDN) o el NetBIOS.");

                foreach (var c in new[] { s.Autologon.Alumno, s.Autologon.Profesor }.Where(c => !string.IsNullOrWhiteSpace(c)))
                {
                    algunAutologon = true;
                    if (!sec.Cuentas.TryGetValue(c, out var k) || string.IsNullOrEmpty(k)) H(Nivel.Aviso, amb, $"Sin clave para {c}: se pedira en cada PC.");
                }

                var m = s.Modulos;
                if (m.NetSupport.Activo)
                {
                    if (string.IsNullOrWhiteSpace(m.NetSupport.RoomSpec)) H(Nivel.Error, amb, "NetSupport activo sin nombre de sala (RoomSpec).");
                    if (!File.Exists(Path.Combine(at.DirNetSupport, "Setup.exe"))) H(Nivel.Error, amb, "NetSupport: falta Setup.exe (Programas > Modulos integrados).");
                    if (!sec.LicenciaCompleta) H(Nivel.Error, amb, "NetSupport: falta la licencia (Claves > NetSupport).");
                    var ini = Path.Combine(sd.Dir, "archivos", "netsupport", "client32u.ini");
                    if (!NetSupportIni.EsDeSala(ini, m.NetSupport.RoomSpec))
                        H(Nivel.Error, amb, $"NetSupport: falta client32u.ini de {m.NetSupport.RoomSpec} (boton 'Generar .ini').");
                }
                if (m.Office.Activo)
                {
                    if (string.IsNullOrWhiteSpace(m.Office.Claves) || !sec.Office.TryGetValue(m.Office.Claves, out var lista) || !lista.Any(c => Secretos.ClaveOfficeValida(c.Clave)))
                        H(Nivel.Error, amb, $"Office: no hay claves validas en el conjunto '{m.Office.Claves}' (Claves > Office).");
                }
                if (m.DeepFreeze.Activo)
                {
                    if (string.IsNullOrWhiteSpace(m.DeepFreeze.Instalador) || !File.Exists(Path.Combine(sd.Dir, m.DeepFreeze.Instalador.Replace('/', '\\'))))
                        H(Nivel.Error, amb, "Deep Freeze: falta el instalador de la sala.");
                }
                foreach (var ps in s.Programas)
                {
                    if (!progs.TryGetValue(ps.Id, out var p)) { H(Nivel.Error, amb, $"Usa el programa '{ps.Id}', que no esta en el catalogo."); continue; }
                    foreach (var arch in p.Programa.ArchivosPorSala)
                        if (!File.Exists(Path.Combine(sd.Dir, "archivos", p.Programa.Id, arch.Replace('/', '\\'))))
                            H(Nivel.Error, amb, $"{p.Programa.Nombre}: falta el archivo propio de la sala '{arch}'.");
                }
                if (!r.Any(h => h.Ambito == amb && h.Nivel == Nivel.Error)) H(Nivel.Ok, amb, $"Lista ({n.NombreEquipo(1)} ... {n.NombreEquipo(n.CantidadEquipos)})");
            }

            if (algunAutologon && !File.Exists(at.RutaAutologon)) H(Nivel.Error, "General", "Falta Autologon64.exe (Programas > Modulos integrados).");

            foreach (var p in progs.Values)
            {
                string amb = $"Programa {p.Programa.Id}";
                if (string.IsNullOrEmpty(p.Programa.Instalador) || !(File.Exists(p.RutaInstalador) || Directory.Exists(p.RutaInstalador)))
                    H(Nivel.Error, amb, "Falta el instalador.");
                foreach (var a in p.Programa.Acciones.Where(a => a.Tipo == "plantilla" || a.Tipo == "copiar"))
                    if (string.IsNullOrEmpty(a.Origen) || !(File.Exists(Path.Combine(p.Dir, a.Origen)) || Directory.Exists(Path.Combine(p.Dir, a.Origen))))
                        H(Nivel.Error, amb, $"Falta '{a.Origen}' (accion {a.Tipo}).");
                if (p.Programa.Verificar.Tipo == "ninguno") H(Nivel.Aviso, amb, "Sin regla de verificacion: la fase 3 no podra comprobarlo.");
            }
            return r;
        }
    }
}
