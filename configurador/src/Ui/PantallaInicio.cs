using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaInicio : UserControl, IPantalla
    {
        readonly Contexto ctx; readonly VentanaPrincipal ventana;
        readonly FlowLayoutPanel col = Estilo.Columna();
        public string Titulo => string.IsNullOrEmpty(ctx.NombreTecnico) ? "Inicio" : $"Hola, {ctx.NombreTecnico.Split(' ')[0]}";
        public string Subtitulo => "Resumen de tus salas y de lo que falta antes de ir a configurar.";

        public PantallaInicio(Contexto ctx, VentanaPrincipal v) { this.ctx = ctx; ventana = v; BackColor = Estilo.Fondo; Controls.Add(col); }

        public void Refrescar()
        {
            col.SuspendLayout();
            col.Controls.Clear();
            var salas = ctx.At.Salas(); var progs = ctx.At.Programas();
            var hall = Validador.Revisar(ctx.At);
            int err = hall.Count(h => h.Nivel == Nivel.Error), av = hall.Count(h => h.Nivel == Nivel.Aviso);

            // Tarjetas de numeros
            var fila = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Margin = new Padding(0, 0, 0, 14), BackColor = Estilo.Fondo };
            fila.Controls.Add(Numero(salas.Count.ToString(), "salas", Estilo.Acento));
            fila.Controls.Add(Numero(progs.Count.ToString(), "programas extra", Estilo.Acento));
            fila.Controls.Add(Numero(err.ToString(), err == 1 ? "error" : "errores", err > 0 ? Estilo.Error : Estilo.Ok));
            fila.Controls.Add(Numero(av.ToString(), av == 1 ? "aviso" : "avisos", av > 0 ? Estilo.Aviso : Estilo.Ok));
            col.Controls.Add(fila);

            var (ta, ga) = Estilo.Seccion("Acciones rapidas");
            Estilo.FilaCompleta(ga, Estilo.Linea(
                Estilo.Boton("+ Nueva sala", true, (s, e) => { ventana.Mostrar(ventana.Salas); ventana.Salas.NuevaSala(); }),
                Estilo.Boton("Preparar pendrive", false, (s, e) => ventana.Mostrar(ventana.PendriveP)),
                Estilo.Boton("Importar configuracion anterior...", false, (s, e) => Importar()),
                Estilo.Boton("Abrir carpeta de datos", false, (s, e) => Process.Start("explorer.exe", ctx.At.Raiz))));
            col.Controls.Add(ta);

            if (!salas.Any())
            {
                var (tp, gp) = Estilo.Seccion("Primeros pasos",
                    "1) Si ya usabas la version anterior (carpeta con Configurar-Equipo.ps1), usa 'Importar configuracion anterior'. " +
                    "2) Si no, crea una sala: nomenclatura, red, dominio, cuentas, modulos y programas. " +
                    "3) Completa las claves (Wi-Fi, cuentas, Office, NetSupport). " +
                    "4) Prepara el pendrive y, en cada PC de la sala, abre INICIAR.bat.");
                col.Controls.Add(tp);
            }

            var (te, ge) = Estilo.Seccion("Estado", err + av == 0 ? "Todo listo para preparar pendrives." : "Corrige los errores antes de ir a la sala; los avisos no impiden configurar.");
            var lista = Estilo.Lista(("", 24), ("Donde", 150), ("Detalle", 700));
            lista.HeaderStyle = ColumnHeaderStyle.None; lista.Height = 260; lista.Anchor = AnchorStyles.Left | AnchorStyles.Right;
            foreach (var h in hall.OrderBy(h => h.Nivel == Nivel.Error ? 0 : h.Nivel == Nivel.Aviso ? 1 : 2))
            {
                var it = new ListViewItem(new[] { h.Nivel == Nivel.Ok ? "✓" : h.Nivel == Nivel.Aviso ? "!" : "✕", h.Ambito, h.Mensaje }) { ForeColor = Estilo.ColorDe(h.Nivel) };
                it.UseItemStyleForSubItems = false; it.SubItems[1].ForeColor = Estilo.Texto; it.SubItems[2].ForeColor = Estilo.Texto;
                lista.Items.Add(it);
            }
            lista.Resize += (s, e) => lista.Columns[2].Width = Math.Max(200, lista.ClientSize.Width - 180);
            Estilo.FilaCompleta(ge, lista);
            col.Controls.Add(te);
            col.ResumeLayout();
        }

        static Control Numero(string valor, string texto, Color color)
        {
            var p = new Panel { BackColor = Color.White, Size = new Size(190, 92), Margin = new Padding(0, 0, 14, 0), Padding = new Padding(16, 10, 10, 10) };
            var v = Estilo.Etiqueta(valor, Estilo.Grande, color); v.Location = new Point(14, 8);
            var t = Estilo.Etiqueta(texto, null, Estilo.TextoSuave); t.Location = new Point(17, 58);
            p.Controls.Add(v); p.Controls.Add(t);
            p.Paint += (s, e) => { using (var pen = new Pen(Estilo.Borde)) e.Graphics.DrawRectangle(pen, 0, 0, p.Width - 1, p.Height - 1); };
            return p;
        }

        void Importar()
        {
            using (var d = new FolderBrowserDialog { Description = "Elige la carpeta de la version anterior (la que tiene Configurar-Equipo.ps1, DeepFreeze\\ y NetSupport\\)" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                if (!Importador.PareceFormatoAnterior(d.SelectedPath)) { Estilo.Avisar(this, "Esa carpeta no tiene Configurar-Equipo.ps1 y DeepFreeze\\.", true); return; }
                using (var f = new ProgresoForm("Importando configuracion anterior"))
                {
                    var prog = new Progress<string>(f.Agregar);
                    f.Shown += async (s, e) =>
                    {
                        try { await Task.Run(() => Importador.Importar(d.SelectedPath, ctx.At, ctx.Tecnico, prog)); f.Terminar(true); }
                        catch (Exception ex) { f.Agregar("ERROR: " + ex.Message); f.Terminar(false); }
                    };
                    f.ShowDialog(this);
                }
                ctx.Notificar(); Refrescar();
            }
        }
    }

    /// <summary>Ventana con un registro de texto para tareas largas (importar, preparar pendrive).</summary>
    public class ProgresoForm : Form
    {
        readonly TextBox log = new TextBox { Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill, Font = Estilo.Mono, BackColor = Color.White, BorderStyle = BorderStyle.None };
        readonly Button cerrar;
        public ProgresoForm(string titulo)
        {
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = titulo; Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(760, 460); StartPosition = FormStartPosition.CenterParent;
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 52, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(12, 10, 12, 0) };
            cerrar = Estilo.Boton("Cerrar", true, (s, e) => Close()); cerrar.Enabled = false;
            barra.Controls.Add(cerrar);
            var marco = new Panel { Dock = DockStyle.Fill, Padding = new Padding(12), BackColor = Color.White }; marco.Controls.Add(log);
            Controls.Add(marco); Controls.Add(barra);
            FormClosing += (s, e) => { if (!cerrar.Enabled) e.Cancel = true; };
        }
        public void Agregar(string m) { if (m != null) log.AppendText(m + Environment.NewLine); }
        public void Terminar(bool ok) { Agregar(ok ? "--- Terminado ---" : "--- Termino con errores ---"); cerrar.Enabled = true; }
    }

    public class PantallaAcerca : UserControl, IPantalla
    {
        readonly Contexto ctx; readonly FlowLayoutPanel col = Estilo.Columna();
        public string Titulo => "Acerca de LabSetup";
        public string Subtitulo => $"Version {Program.Version}";
        public PantallaAcerca(Contexto ctx) { this.ctx = ctx; BackColor = Estilo.Fondo; Controls.Add(col); }

        public void Refrescar()
        {
            col.Controls.Clear();
            var (t, g) = Estilo.Seccion("LabSetup",
                "Configura los PCs de las salas de computacion despues de clonarlos: nombre, red, dominio, inicio automatico, NetSupport, " +
                "Office, programas de la sala y Deep Freeze. Este configurador prepara los pendrives; en cada PC se usa INICIAR.bat.");
            Estilo.Fila(g, "Autor", Estilo.Etiqueta(Program.Autor, Estilo.Negrita));
            var link = new LinkLabel { Text = Program.GitHub.Replace("https://", ""), AutoSize = true, Font = Estilo.Fuente, Margin = new Padding(0, 7, 0, 3), LinkColor = Estilo.Acento };
            link.LinkClicked += (s, e) => Process.Start(Program.GitHub);
            Estilo.Fila(g, "GitHub", link);
            Estilo.Fila(g, "Ayuda", Estilo.Etiqueta("Si algo falla o necesitas un cambio, escribeme por GitHub. Adjunta la carpeta logs del pendrive.", null, Estilo.TextoSuave, 700));
            Estilo.Fila(g, "Licencia", Estilo.Etiqueta("MIT (libre para usar y modificar)"));
            Estilo.Fila(g, "Version", Estilo.Etiqueta($"{Program.Version} (configurador y motor)"));
            col.Controls.Add(t);

            var (t2, g2) = Estilo.Seccion("Tus datos", "Todo lo que configuras se guarda junto al programa, en esta carpeta. Para llevarte LabSetup a otro PC copia el .exe y esa carpeta.");
            Estilo.Fila(g2, "Carpeta de datos", Estilo.Linea(Estilo.Etiqueta(ctx.At.Raiz, Estilo.Mono), Estilo.Boton("Abrir", false, (s, e) => Process.Start("explorer.exe", ctx.At.Raiz))));
            Estilo.Fila(g2, "Claves", Estilo.Etiqueta("config\\secretos.json guarda las claves en texto plano: trata esa carpeta y los pendrives como una llave.", null, Estilo.Aviso, 700));
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("Como se usa en la sala");
            Estilo.FilaCompleta(g3, Estilo.Etiqueta(
                "1. En el PC recien clonado, abre INICIAR.bat desde el pendrive y elige [1]: sala y numero de equipo. Conecta la red, cambia el nombre, une al dominio y reinicia.\n" +
                "2. Inicia sesion con la cuenta indicada, abre INICIAR.bat y elige [2]: Autologon, NetSupport, Office, programas y Deep Freeze.\n" +
                "3. Despues del reinicio, [3] Verificar.\n" +
                "COMPROBAR.bat revisa el pendrive en cualquier PC. Los registros quedan en logs\\ del pendrive y, si hay dashboard, se envian solos.", null, null, 900));
            col.Controls.Add(t3);
        }
    }
}
