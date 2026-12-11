using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public interface IPantalla
    {
        string Titulo { get; }
        string Subtitulo { get; }
        void Refrescar();
    }

    /// <summary>Boton del menu lateral sin el recuadro punteado de foco.</summary>
    public class BotonMenu : Button { protected override bool ShowFocusCues => false; }

    public class VentanaPrincipal : Form
    {
        readonly Contexto ctx;
        readonly string carpetaCaptura;
        readonly Panel host = new Panel { Dock = DockStyle.Fill, BackColor = Estilo.Fondo };
        readonly Label titulo = Estilo.Etiqueta("", Estilo.Titulo);
        readonly Label subtitulo = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        readonly Label lblTecnico = Estilo.Etiqueta("", Estilo.Negrita, Color.White);
        readonly List<(Button Boton, Control Pantalla)> nav = new List<(Button, Control)>();
        public PantallaInicio Inicio; public PantallaSalas Salas; public PantallaProgramas Programas;
        public PantallaClaves Claves; public PantallaPendrive PendriveP; public PantallaAcerca Acerca;

        public VentanaPrincipal(Contexto ctx, string captura)
        {
            this.ctx = ctx; carpetaCaptura = captura;
            SuspendLayout();
            AutoScaleDimensions = new SizeF(96F, 96F);
            AutoScaleMode = AutoScaleMode.Dpi;
            Text = "LabSetup - Configurador de salas";
            Icon = Estilo.Icono();
            Font = Estilo.Fuente;
            Size = new Size(1280, 820);
            MinimumSize = new Size(1000, 640);
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Estilo.Fondo;

            // --- Encabezado de la pantalla actual ---
            var cabecera = new Panel { Dock = DockStyle.Top, Height = 78, BackColor = Estilo.Fondo, Padding = new Padding(24, 16, 24, 0) };
            var tf = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false };
            titulo.Margin = new Padding(0); subtitulo.Margin = new Padding(2, 0, 0, 0);
            tf.Controls.Add(titulo); tf.Controls.Add(subtitulo);
            cabecera.Controls.Add(tf);

            // --- Barra lateral ---
            var lateral = new Panel { Dock = DockStyle.Left, Width = 230, BackColor = Estilo.Lateral };
            var marca = new Panel { Dock = DockStyle.Top, Height = 96, Padding = new Padding(20, 20, 10, 0) };
            var logo = new PictureBox { Image = Estilo.Icono().ToBitmap(), SizeMode = PictureBoxSizeMode.Zoom, Size = new Size(34, 34), Location = new Point(20, 24) };
            var nombre = Estilo.Etiqueta("LabSetup", new Font("Segoe UI Semibold", 15f), Color.White); nombre.Location = new Point(62, 20);
            var lema = Estilo.Etiqueta("Configurador de salas", null, Color.FromArgb(156, 163, 175)); lema.Location = new Point(64, 50);
            marca.Controls.AddRange(new Control[] { logo, nombre, lema });

            var menu = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, Padding = new Padding(12, 8, 12, 0) };
            var pie = new Panel { Dock = DockStyle.Bottom, Height = 104, Padding = new Padding(20, 10, 12, 10) };
            var tecTitulo = Estilo.Etiqueta("TECNICO", new Font("Segoe UI Semibold", 8f), Color.FromArgb(156, 163, 175)); tecTitulo.Location = new Point(20, 8);
            lblTecnico.Location = new Point(20, 28); lblTecnico.MaximumSize = new Size(200, 0);
            var cambiar = new LinkLabel { Text = "Cambiar de tecnico", AutoSize = true, LinkColor = Color.FromArgb(147, 197, 253), ActiveLinkColor = Color.White, Location = new Point(20, 52), Font = Estilo.Fuente };
            cambiar.LinkClicked += (s, e) => CambiarTecnico();
            var ver = Estilo.Etiqueta($"v{Program.Version}  -  {Program.Autor}", new Font("Segoe UI", 8f), Color.FromArgb(107, 114, 128)); ver.Location = new Point(20, 78);
            pie.Controls.AddRange(new Control[] { tecTitulo, lblTecnico, cambiar, ver });

            lateral.Controls.Add(menu); lateral.Controls.Add(pie); lateral.Controls.Add(marca);

            Inicio = new PantallaInicio(ctx, this); Salas = new PantallaSalas(ctx); Programas = new PantallaProgramas(ctx);
            Claves = new PantallaClaves(ctx); PendriveP = new PantallaPendrive(ctx); Acerca = new PantallaAcerca(ctx);
            Agregar(menu, "  Inicio", Inicio);
            Agregar(menu, "  Salas", Salas);
            Agregar(menu, "  Programas", Programas);
            Agregar(menu, "  Claves", Claves);
            Agregar(menu, "  Preparar pendrive", PendriveP);
            Agregar(menu, "  Acerca de", Acerca);

            Controls.Add(host); Controls.Add(cabecera); Controls.Add(lateral);
            ResumeLayout(false);

            ctx.Cambio += () => lblTecnico.Text = ctx.NombreTecnico == "" ? "(sin perfil)" : ctx.NombreTecnico;
            lblTecnico.Text = ctx.NombreTecnico == "" ? "(sin perfil)" : ctx.NombreTecnico;
            Mostrar(Inicio);
            if (carpetaCaptura != null) Shown += (s, e) => Capturar();
        }

        void Agregar(FlowLayoutPanel menu, string texto, Control pantalla)
        {
            var b = new BotonMenu
            {
                Text = texto, TextAlign = ContentAlignment.MiddleLeft, FlatStyle = FlatStyle.Flat, ForeColor = Color.FromArgb(229, 231, 235),
                BackColor = Estilo.Lateral, Font = new Font("Segoe UI", 10.5f), Size = new Size(206, 42), Margin = new Padding(0, 2, 0, 2), Cursor = Cursors.Hand,
            };
            b.FlatAppearance.BorderSize = 0; b.FlatAppearance.MouseOverBackColor = Estilo.LateralHover;
            b.Click += (s, e) => Mostrar(pantalla);
            menu.Controls.Add(b);
            pantalla.Dock = DockStyle.Fill;
            nav.Add((b, pantalla));
        }

        public void Mostrar(Control pantalla)
        {
            host.SuspendLayout();
            host.Controls.Clear();
            host.Controls.Add(pantalla);
            host.ResumeLayout();
            foreach (var (b, p) in nav)
            {
                bool activo = p == pantalla;
                b.BackColor = activo ? Estilo.Acento : Estilo.Lateral;
                b.ForeColor = activo ? Color.White : Color.FromArgb(229, 231, 235);
                b.FlatAppearance.MouseOverBackColor = activo ? Estilo.Acento : Estilo.LateralHover;
            }
            if (pantalla is IPantalla ip) { titulo.Text = ip.Titulo; subtitulo.Text = ip.Subtitulo; ip.Refrescar(); }
        }

        void CambiarTecnico()
        {
            using (var f = new SelectorTecnicoForm(ctx))
                if (f.ShowDialog(this) == DialogResult.OK) { ctx.UsarTecnico(f.Elegido); Mostrar(Inicio); }
        }

        // ------------------------------------------------------------------ capturas (--captura carpeta)
        void Capturar()
        {
            Directory.CreateDirectory(carpetaCaptura);
            int n = 1;
            void Foto(string nombre)
            {
                for (int i = 0; i < 5; i++) { Application.DoEvents(); System.Threading.Thread.Sleep(60); }
                using (var bmp = new Bitmap(Width, Height))
                {
                    DrawToBitmap(bmp, new Rectangle(0, 0, Width, Height));
                    bmp.Save(Path.Combine(carpetaCaptura, $"{n++:00}-{nombre}.png"), System.Drawing.Imaging.ImageFormat.Png);
                }
            }
            foreach (var (b, p) in nav)
            {
                Mostrar(p);
                if (p == Salas) { Salas.SeleccionarPrimera(); Foto("salas"); Salas.DesplazarAbajo(); Foto("salas-modulos"); continue; }
                if (p == Programas) { Programas.SeleccionarPrimero(); Foto("programas"); Programas.SeleccionarModulo(); Foto("programas-modulos"); continue; }
                Foto(b.Text.Trim().ToLowerInvariant().Replace(' ', '-'));
            }
            Close();
        }
    }
}
