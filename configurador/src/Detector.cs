// Detecta como instalar un programa sin ventanas a partir del archivo: MSI, Inno Setup, NSIS, InstallShield o
// WiX Burn. Lee el nombre del producto del propio instalador para poder comprobar despues que quedo instalado.
// Si no lo reconoce, propone "con asistente" (siempre funciona, pero hay que completarlo en pantalla).
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;

namespace LabSetup
{
    public class InstaladorDetectado
    {
        public string Tipo = "asistente";      // tipo de programa.json
        public string Argumentos = "";
        public string Formato = "desconocido";  // texto para la persona
        public string Nombre = "";
        public string Version = "";
        public string VerTipo = "ninguno", VerValor = "";
        public bool Reconocido => Tipo != "asistente";
        public string Id => AreaTrabajo.NombreArchivo(string.IsNullOrWhiteSpace(Nombre) ? "programa" : Nombre);
    }

    public static class Detector
    {
        public static InstaladorDetectado Analizar(string ruta)
        {
            var d = new InstaladorDetectado();
            string ext = Path.GetExtension(ruta).ToLowerInvariant();
            if (ext == ".msi")
            {
                d.Tipo = "msi"; d.Formato = "Windows Installer (MSI)";
                d.Nombre = PropiedadMsi(ruta, "ProductName"); d.Version = PropiedadMsi(ruta, "ProductVersion");
            }
            else if (ext == ".exe")
            {
                var info = FileVersionInfo.GetVersionInfo(ruta);
                d.Nombre = Limpiar(FirstNotEmpty(info.ProductName, info.FileDescription));
                d.Version = FirstNotEmpty(info.ProductVersion, info.FileVersion)?.Trim() ?? "";
                string firma = Firma(ruta);
                if (firma.Contains("Inno Setup")) { d.Tipo = "exe-silencioso"; d.Formato = "Inno Setup"; d.Argumentos = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-"; }
                else if (firma.Contains("Nullsoft") || firma.Contains("NSIS")) { d.Tipo = "exe-silencioso"; d.Formato = "NSIS"; d.Argumentos = "/S"; }
                else if (firma.Contains(".wixburn") || firma.Contains("WixBundle")) { d.Tipo = "exe-silencioso"; d.Formato = "WiX (Burn)"; d.Argumentos = "/quiet /norestart"; }
                else if (firma.Contains("InstallShield")) { d.Tipo = "exe-silencioso"; d.Formato = "InstallShield"; d.Argumentos = "/s /v\"/qn /norestart\""; }
                else if (firma.Contains("WinRAR SFX") || firma.Contains("RarSFX")) { d.Tipo = "exe-silencioso"; d.Formato = "WinRAR (autoextraíble)"; d.Argumentos = "/S"; }
            }
            if (string.IsNullOrWhiteSpace(d.Nombre)) d.Nombre = NombreDesdeArchivo(ruta);
            // Comprobar por el nombre del producto en "Programas instalados" (sin version ni "(x64)": cambian entre equipos)
            string sinParentesis = System.Text.RegularExpressions.Regex.Replace(d.Nombre, @"\([^)]*\)", " ");
            string baseNombre = string.Join(" ", sinParentesis.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries).Where(p => !p.Any(char.IsDigit)).Take(3)).Trim();
            if (baseNombre.Length >= 3) { d.VerTipo = "desinstalar"; d.VerValor = baseNombre; }
            return d;
        }

        static readonly string[] Ruido = { "setup", "installer", "install", "instalador", "win64", "win32", "x64", "x86", "amd64", "arm64", "es", "en", "full", "offline" };

        /// <summary>"vlc-3.0.24-win64.exe" -> "Vlc"</summary>
        static string NombreDesdeArchivo(string ruta)
        {
            var partes = Path.GetFileNameWithoutExtension(ruta).Split(new[] { '-', '_', ' ', '.' }, StringSplitOptions.RemoveEmptyEntries)
                .Where(p => !p.Any(char.IsDigit) && !Ruido.Contains(p.ToLowerInvariant())).ToList();
            if (!partes.Any()) return Path.GetFileNameWithoutExtension(ruta);
            return string.Join(" ", partes.Select(p => char.ToUpperInvariant(p[0]) + p.Substring(1)));
        }

        static string FirstNotEmpty(params string[] v) => v.FirstOrDefault(x => !string.IsNullOrWhiteSpace(x));
        static string Limpiar(string s) => (s ?? "").Replace("Setup", "").Replace("Installer", "").Replace("Instalador", "").Trim(' ', '-', '_');

        /// <summary>Busca textos que delatan el empaquetador en los primeros y ultimos MB del exe.</summary>
        static string Firma(string ruta)
        {
            var sb = new StringBuilder();
            using (var fs = File.OpenRead(ruta))
            {
                int n = (int)Math.Min(fs.Length, 4 * 1024 * 1024);
                var buf = new byte[n]; fs.Read(buf, 0, n); sb.Append(Encoding.ASCII.GetString(buf)).Append(Encoding.Unicode.GetString(buf));
                if (fs.Length > n)
                {
                    int m = (int)Math.Min(fs.Length - n, 1024 * 1024);
                    fs.Seek(-m, SeekOrigin.End); buf = new byte[m]; fs.Read(buf, 0, m);
                    sb.Append(Encoding.ASCII.GetString(buf)).Append(Encoding.Unicode.GetString(buf));
                }
            }
            return sb.ToString();
        }

        static string PropiedadMsi(string msi, string propiedad)
        {
            try
            {
                var tipo = Type.GetTypeFromProgID("WindowsInstaller.Installer");
                dynamic inst = Activator.CreateInstance(tipo);
                dynamic db = inst.OpenDatabase(msi, 0);
                dynamic vista = db.OpenView($"SELECT `Value` FROM `Property` WHERE `Property`='{propiedad}'");
                vista.Execute();
                dynamic reg = vista.Fetch();
                string v = reg?.StringData[1] ?? "";
                vista.Close();
                return v;
            }
            catch { return ""; }
        }
    }
}
