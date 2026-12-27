// Iniciar sesion con la cuenta del dashboard (docs/formato-datos.md, "Inicio de sesion"). Se abre el navegador en
// <dashboard>/conectar; ahi la persona entra como siempre (Cloudflare Access o usuario y contrasena) y confirma su
// nombre. El navegador vuelve a http://127.0.0.1:<puerto>/cuenta con el nombre y el correo: este programa nunca ve
// contrasenas ni codigos. Es para no escribir el perfil a mano; no protege los datos, que siguen en la carpeta.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;

namespace LabSetup
{
    public class Cuenta { public string Nombre = "", Correo = ""; }

    public static class Sesion
    {
        static readonly TimeSpan Espera = TimeSpan.FromMinutes(10);

        /// <summary>Direccion escrita por la persona -> https://servidor/ (null si no es valida). Sin "http://" se usa https.</summary>
        public static Uri Direccion(string texto)
        {
            texto = (texto ?? "").Trim();
            if (texto.Length == 0) return null;
            if (texto.IndexOf("://", StringComparison.Ordinal) < 0) texto = "https://" + texto;
            if (!Uri.TryCreate(texto, UriKind.Absolute, out var u) || (u.Scheme != "https" && u.Scheme != "http") || u.UserInfo.Length > 0) return null;
            return new Uri(u.GetLeftPart(UriPartial.Authority) + "/");
        }

        /// <summary>La direccion que ya se conoce: la que puso el dashboard al descargar el programa (si cambia, basta bajarlo otra
        /// vez), la ultima usada, la del Kit base o la pagina desde donde se bajo.</summary>
        public static string Sugerida(AreaTrabajo at, Ajustes a)
        {
            string exe = System.Windows.Forms.Application.ExecutablePath, incluida = DireccionIncluida(exe);
            if (incluida.Length > 0) return incluida;
            if (!string.IsNullOrWhiteSpace(a.Dashboard)) return a.Dashboard;
            string kit = at.LeerSecretos().Dashboard.Url;
            if (!string.IsNullOrWhiteSpace(kit)) return kit;
            return PaginaDeDescarga(LeerMarcaDeDescarga(exe));
        }

        /// <summary>El dashboard agrega "\nLABSETUP-DASHBOARD=direccion\n" al final del .exe que entrega (dashboard/src/programa.rs).</summary>
        public static string DireccionIncluida(string exe)
        {
            const string marca = "\nLABSETUP-DASHBOARD=";
            try
            {
                using (var f = new FileStream(exe, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                {
                    var b = new byte[Math.Min(400, f.Length)];
                    f.Seek(-b.Length, SeekOrigin.End);
                    int n = 0, leidos; while (n < b.Length && (leidos = f.Read(b, n, b.Length - n)) > 0) n += leidos;
                    string fin = Encoding.ASCII.GetString(b, 0, n);
                    int i = fin.LastIndexOf(marca, StringComparison.Ordinal);
                    if (i < 0 || !fin.EndsWith("\n", StringComparison.Ordinal)) return "";
                    return Direccion(fin.Substring(i + marca.Length))?.ToString().TrimEnd('/') ?? "";
                }
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { return ""; }
        }

        /// <summary>De la marca que pone Windows a lo descargado (Zone.Identifier) saca la pagina de origen, si no es GitHub.</summary>
        public static string PaginaDeDescarga(string marca)
        {
            var l = (marca ?? "").Split('\n').Select(x => x.Trim()).FirstOrDefault(x => x.StartsWith("ReferrerUrl=", StringComparison.OrdinalIgnoreCase));
            var u = l == null ? null : Direccion(l.Substring("ReferrerUrl=".Length));
            if (u == null || u.Scheme != "https" || u.Host == "github.com" || u.Host.EndsWith(".github.com") || u.Host.EndsWith(".githubusercontent.com")) return "";
            return u.ToString().TrimEnd('/');
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern SafeFileHandle CreateFileW(string nombre, uint acceso, uint compartir, IntPtr seguridad, uint modo, uint opciones, IntPtr plantilla);

        static string LeerMarcaDeDescarga(string exe)
        {
            try
            {
                // File.OpenRead no acepta "archivo:flujo"
                using (var h = CreateFileW(exe + ":Zone.Identifier", 0x80000000, 1, IntPtr.Zero, 3, 0, IntPtr.Zero))
                {
                    if (h.IsInvalid) return "";
                    using (var r = new StreamReader(new FileStream(h, FileAccess.Read))) return r.ReadToEnd();
                }
            }
            catch { return ""; }
        }

        /// <summary>Abre el navegador y espera la cuenta. Lanza OperationCanceledException si se cancela o pasan 10 minutos.</summary>
        public static async Task<Cuenta> Iniciar(Uri dashboard, Action<string> abrir, CancellationToken cancelar)
        {
            var azar = new byte[16];
            using (var g = RandomNumberGenerator.Create()) g.GetBytes(azar);
            string estado = string.Concat(azar.Select(b => b.ToString("x2")));

            var servidor = new TcpListener(IPAddress.Loopback, 0);   // solo este PC: Windows no pide permiso de firewall
            servidor.Start();
            using (var fin = CancellationTokenSource.CreateLinkedTokenSource(cancelar))
            {
                fin.CancelAfter(Espera);
                var cuenta = new TaskCompletionSource<Cuenta>(TaskCreationOptions.RunContinuationsAsynchronously);
                using (fin.Token.Register(() => cuenta.TrySetCanceled()))
                    try
                    {
                        _ = Atender(servidor, estado, dashboard, cuenta);
                        abrir($"{dashboard}conectar?puerto={((IPEndPoint)servidor.LocalEndpoint).Port}&estado={estado}");
                        return await cuenta.Task.ConfigureAwait(false);
                    }
                    finally { servidor.Stop(); }
            }
        }

        static async Task Atender(TcpListener servidor, string estado, Uri dashboard, TaskCompletionSource<Cuenta> cuenta)
        {
            // Cada conexion por separado: el navegador abre algunas de mas y no manda nada por ellas
            try { while (true) _ = Responder(await servidor.AcceptTcpClientAsync().ConfigureAwait(false), estado, dashboard, cuenta); }
            catch (Exception e) when (e is ObjectDisposedException || e is SocketException || e is InvalidOperationException) { }
        }

        static async Task Responder(TcpClient cliente, string estado, Uri dashboard, TaskCompletionSource<Cuenta> cuenta)
        {
            using (cliente)
                try
                {
                    var s = cliente.GetStream();
                    var texto = new StringBuilder();
                    var buf = new byte[4096];
                    while (texto.Length < 16384 && texto.ToString().IndexOf("\r\n\r\n", StringComparison.Ordinal) < 0)
                    {
                        var leer = s.ReadAsync(buf, 0, buf.Length);
                        if (await Task.WhenAny(leer, Task.Delay(5000)).ConfigureAwait(false) != leer) return;
                        int n = leer.Result;
                        if (n == 0) return;
                        texto.Append(Encoding.ASCII.GetString(buf, 0, n));
                    }
                    var c = LeerRespuesta(texto.ToString().Split('\r')[0], estado);
                    string cab = c != null ? $"302 Found\r\nLocation: {dashboard}conectar/listo" : "404 Not Found";
                    var r = Encoding.ASCII.GetBytes($"HTTP/1.1 {cab}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n");
                    await s.WriteAsync(r, 0, r.Length).ConfigureAwait(false);
                    if (c != null) cuenta.TrySetResult(c);
                }
                catch (Exception e) when (e is IOException || e is SocketException || e is ObjectDisposedException || e is AggregateException) { }
        }

        /// <summary>"GET /cuenta?estado=..&amp;nombre=..&amp;correo=.. HTTP/1.1" -> la cuenta; null si no es la respuesta que se pidio.</summary>
        public static Cuenta LeerRespuesta(string linea, string estado)
        {
            var p = (linea ?? "").Split(' ');
            if (p.Length != 3 || p[0] != "GET" || !p[1].StartsWith("/cuenta?", StringComparison.Ordinal)) return null;
            var q = new Dictionary<string, string>();
            foreach (var par in p[1].Substring("/cuenta?".Length).Split('&'))
            {
                int i = par.IndexOf('=');
                if (i > 0) q[par.Substring(0, i)] = Uri.UnescapeDataString(par.Substring(i + 1).Replace('+', ' ')).Trim();
            }
            if (!q.TryGetValue("estado", out var e) || e != estado) return null;
            q.TryGetValue("nombre", out var nombre); q.TryGetValue("correo", out var correo);
            if (string.IsNullOrEmpty(nombre) || nombre.Length > 100 || nombre.Any(char.IsControl) || (correo ?? "").Length > 200) return null;
            return new Cuenta { Nombre = nombre, Correo = correo ?? "" };
        }

        public static void AbrirNavegador(string url)
        {
            // Para las pruebas: en vez de abrir el navegador, deja la direccion en un archivo
            string archivo = Environment.GetEnvironmentVariable("LABSETUP_PRUEBA_NAVEGADOR");
            if (!string.IsNullOrEmpty(archivo)) File.WriteAllText(archivo, url);
            else Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
        }

        /// <summary>Guarda el perfil de la cuenta. Si ya existia (por correo o por nombre) conserva sus valores para salas nuevas.</summary>
        public static Tecnico GuardarPerfil(AreaTrabajo at, Cuenta c)
        {
            bool Igual(string a, string b) => !string.IsNullOrEmpty(a) && string.Equals(a, b, StringComparison.OrdinalIgnoreCase);
            var todos = at.Perfiles();
            var t = todos.FirstOrDefault(p => Igual(p.Cuenta, c.Correo))
                 ?? todos.FirstOrDefault(p => string.IsNullOrEmpty(p.Cuenta) && Igual(p.Contacto, c.Correo))
                 ?? todos.FirstOrDefault(p => string.IsNullOrEmpty(p.Cuenta) && Igual(AreaTrabajo.NombreArchivo(p.Nombre), AreaTrabajo.NombreArchivo(c.Nombre)));
            string anterior = t?.Nombre;
            t ??= new Tecnico();
            t.Normalizar();
            // Otra persona con el mismo nombre: se distinguen por el correo (cada perfil es un archivo con su nombre)
            bool ocupado = todos.Any(p => p != t && Igual(AreaTrabajo.NombreArchivo(p.Nombre), AreaTrabajo.NombreArchivo(c.Nombre)));
            t.Nombre = ocupado && c.Correo.Length > 0 ? $"{c.Nombre} ({c.Correo})" : c.Nombre;
            if (c.Correo.Length > 0) { t.Cuenta = c.Correo; if (string.IsNullOrWhiteSpace(t.Contacto)) t.Contacto = c.Correo; }
            at.GuardarPerfil(t, anterior);
            return t;
        }
    }
}
