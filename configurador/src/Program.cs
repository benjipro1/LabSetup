using System;
using System.IO;
using System.Linq;
using System.Windows.Forms;
using LabSetup.Ui;

namespace LabSetup
{
    /// <summary>Estado compartido de la aplicacion.</summary>
    public class Contexto
    {
        public AreaTrabajo At;
        public Tecnico Tecnico;
        public Ajustes Ajustes;
        public event Action Cambio;
        public void Notificar() => Cambio?.Invoke();
        public string NombreTecnico => Tecnico?.Nombre ?? "";

        public void UsarTecnico(Tecnico t)
        {
            Tecnico = t; Ajustes.Perfil = t?.Nombre ?? "";
            At.GuardarAjustes(Ajustes);
            Notificar();
        }
    }

    static class Program
    {
        public static readonly string Version = typeof(Program).Assembly.GetName().Version.ToString(3);
        public const string Autor = "Benjamin Hidalgo";
        public const string GitHub = "https://github.com/benjipro1";

        /// <summary>
        /// LabSetup.exe [--datos carpeta] [--captura carpeta]
        ///   --datos    usar otra area de trabajo (por defecto LabSetup-datos\ junto al exe)
        ///   --iniciar-sesion direccion  inicia sesion con la cuenta del dashboard (sin ventana; sesion.log).
        ///              Con "auto" usa la direccion que ya sabe el programa
        ///   --captura  abre cada pantalla, guarda una imagen PNG por pantalla en la carpeta y se cierra
        ///   --importar carpeta  importa una carpeta del formato anterior (sin ventana; resultado en importar.log)
        ///   --detectar "a.exe|b.msi"  muestra como se instalaria cada archivo (sin ventana; detectar.log)
        ///   --generar-ini       genera los .ini de NetSupport de todas las salas que lo usan (sin ventana; generar-ini.log)
        ///   --preparar destino  prepara un pendrive/carpeta con todas las salas (sin ventana; preparar.log)
        /// </summary>
        [STAThread]
        static void Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            string Arg(string n) { int i = Array.IndexOf(args, n); return i >= 0 && i + 1 < args.Length ? args[i + 1] : null; }
            string datos = Arg("--datos"), captura = Arg("--captura"), importar = Arg("--importar"), preparar = Arg("--preparar");

            AreaTrabajo at;
            try { at = new AreaTrabajo(datos ?? AreaTrabajo.RaizPorDefecto()); }
            catch (Exception e)
            {
                MessageBox.Show("No se pudo crear la carpeta de datos junto al programa (" + e.Message + ").\n\n" +
                    "Copia LabSetup.exe a una carpeta donde puedas escribir (por ejemplo Documentos o un pendrive).", "LabSetup", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }
            var ctx = new Contexto { At = at, Ajustes = at.LeerAjustes() };
            if (Arg("--iniciar-sesion") is string dir)
            {
                try
                {
                    var u = Sesion.Direccion(dir == "auto" ? Sesion.Sugerida(at, ctx.Ajustes) : dir) ?? throw new ArgumentException("Direccion no valida: " + dir);
                    var c = System.Threading.Tasks.Task.Run(() => Sesion.Iniciar(u, Sesion.AbrirNavegador, System.Threading.CancellationToken.None)).GetAwaiter().GetResult();
                    var t = Sesion.GuardarPerfil(at, c);
                    ctx.Ajustes.Perfil = t.Nombre; ctx.Ajustes.Dashboard = u.ToString().TrimEnd('/'); at.GuardarAjustes(ctx.Ajustes);
                    File.WriteAllText(Path.Combine(at.Raiz, "sesion.log"), $"OK: {t.Nombre} <{t.Cuenta}>");
                }
                catch (Exception e) { File.WriteAllText(Path.Combine(at.Raiz, "sesion.log"), "ERROR: " + e); }
                return;
            }
            var perfiles = at.Perfiles();
            ctx.Tecnico = perfiles.FirstOrDefault(p => p.Nombre == ctx.Ajustes.Perfil) ?? perfiles.FirstOrDefault();
            if (ctx.Tecnico == null && captura == null)
            {
                // Primera vez: solo quien configura. Lo de cada sala se pregunta al crearla.
                using (var f = new BienvenidaForm(ctx, true))
                {
                    if (f.ShowDialog() != DialogResult.OK) return;
                    ctx.Tecnico = f.Resultado;
                }
            }
            if (ctx.Tecnico != null) { ctx.Ajustes.Perfil = ctx.Tecnico.Nombre; at.GuardarAjustes(ctx.Ajustes); }
            if (importar != null)
            {
                try { File.WriteAllLines(Path.Combine(at.Raiz, "importar.log"), Importador.Importar(importar, at, ctx.Tecnico, null)); }
                catch (Exception e) { File.WriteAllText(Path.Combine(at.Raiz, "importar.log"), "ERROR: " + e); }
                return;
            }
            if (Arg("--detectar") is string archivos)
            {
                File.WriteAllLines(Path.Combine(at.Raiz, "detectar.log"), archivos.Split('|').Select(a =>
                {
                    try { var d = Detector.Analizar(a); return $"{Path.GetFileName(a)}: {d.Formato} | tipo={d.Tipo} | args={d.Argumentos} | nombre={d.Nombre} {d.Version} | verificar={d.VerTipo}:{d.VerValor}"; }
                    catch (Exception e) { return $"{Path.GetFileName(a)}: ERROR {e.Message}"; }
                }));
                return;
            }
            if (args.Contains("--generar-ini"))
            {
                var r = at.Salas().Where(s => s.Sala.Modulos.NetSupport.Activo).Select(s =>
                {
                    try { return $"{s.Sala.Id}: " + NetSupportIni.Generar(at.DirNetSupport, s.Dir, s.Sala.Modulos.NetSupport.RoomSpec); }
                    catch (Exception e) { return $"{s.Sala.Id}: ERROR {e.Message}"; }
                });
                File.WriteAllLines(Path.Combine(at.Raiz, "generar-ini.log"), r);
                return;
            }
            if (preparar != null)
            {
                try { File.WriteAllLines(Path.Combine(at.Raiz, "preparar.log"), Pendrive.Preparar(at, new OpcionesPendrive { Destino = preparar, Salas = at.Salas(), Tecnico = ctx.Tecnico }, null)); }
                catch (Exception e) { File.WriteAllText(Path.Combine(at.Raiz, "preparar.log"), "ERROR: " + e); }
                return;
            }
            Application.Run(new VentanaPrincipal(ctx, captura));
        }
    }
}
