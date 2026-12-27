// Colores, fuentes y piezas de interfaz reutilizables (la interfaz se arma en codigo, sin disenador).
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public static class Estilo
    {
        public static readonly Color Lateral = Color.FromArgb(17, 24, 39);
        public static readonly Color LateralHover = Color.FromArgb(31, 41, 55);
        public static readonly Color Acento = Color.FromArgb(37, 99, 235);
        public static readonly Color AcentoSuave = Color.FromArgb(219, 234, 254);
        public static readonly Color Fondo = Color.FromArgb(243, 244, 246);
        public static readonly Color Tarjeta = Color.White;
        public static readonly Color Texto = Color.FromArgb(17, 24, 39);
        public static readonly Color TextoSuave = Color.FromArgb(107, 114, 128);
        public static readonly Color Borde = Color.FromArgb(229, 231, 235);
        public static readonly Color Ok = Color.FromArgb(22, 163, 74);
        public static readonly Color Aviso = Color.FromArgb(202, 138, 4);
        public static readonly Color Error = Color.FromArgb(220, 38, 38);

        public static readonly Font Fuente = new Font("Segoe UI", 9.75f);
        public static readonly Font Negrita = new Font("Segoe UI Semibold", 9.75f);
        public static readonly Font Titulo = new Font("Segoe UI Semibold", 17f);
        public static readonly Font Subtitulo = new Font("Segoe UI Semibold", 11.5f);
        public static readonly Font Grande = new Font("Segoe UI Semibold", 22f);
        public static readonly Font Mono = new Font("Consolas", 10.5f);
        public static readonly Font Pequena = new Font("Segoe UI", 8.5f);
        public static readonly Font MonoGrande = new Font("Consolas", 13f, FontStyle.Bold);

        public static Color ColorDe(Nivel n) => n == Nivel.Error ? Error : n == Nivel.Aviso ? Aviso : Ok;

        public static Label Etiqueta(string texto, Font fuente = null, Color? color = null, int ancho = 0)
        {
            var l = new Label { Text = texto, Font = fuente ?? Fuente, ForeColor = color ?? Texto, AutoSize = true, Margin = new Padding(0, 4, 8, 4) };
            if (ancho > 0) { l.MaximumSize = new Size(ancho, 0); }
            return l;
        }

        public static Button Boton(string texto, bool primario = false, EventHandler click = null)
        {
            var b = new Button
            {
                Text = texto, AutoSize = true, FlatStyle = FlatStyle.Flat, Font = primario ? Negrita : Fuente,
                BackColor = primario ? Acento : Color.White, ForeColor = primario ? Color.White : Texto,
                Padding = new Padding(10, 3, 10, 3), Margin = new Padding(0, 4, 8, 4), Cursor = Cursors.Hand, UseVisualStyleBackColor = false,
            };
            b.FlatAppearance.BorderColor = primario ? Acento : Color.FromArgb(209, 213, 219);
            if (click != null) b.Click += click;
            return b;
        }

        public static TextBox Texto_(string valor = "", int ancho = 0)
        {
            var t = new TextBox { Text = valor ?? "", Font = Fuente, Margin = new Padding(0, 3, 8, 3), BorderStyle = BorderStyle.FixedSingle };
            if (ancho > 0) { t.Width = ancho; t.Anchor = AnchorStyles.Left; } else t.Anchor = AnchorStyles.Left | AnchorStyles.Right;
            return t;
        }

        public static ComboBox Combo(bool editable, params string[] items)
        {
            var c = new ComboBox { Font = Fuente, DropDownStyle = editable ? ComboBoxStyle.DropDown : ComboBoxStyle.DropDownList, Margin = new Padding(0, 3, 8, 3), Anchor = AnchorStyles.Left | AnchorStyles.Right, FlatStyle = FlatStyle.Flat };
            c.Items.AddRange(items);
            return c;
        }

        public static NumericUpDown Numero(int min, int max, int valor)
        {
            return new NumericUpDown { Minimum = min, Maximum = max, Value = Math.Max(min, Math.Min(max, valor)), Width = 80, Font = Fuente, Margin = new Padding(0, 3, 8, 3), Anchor = AnchorStyles.Left };
        }

        public static CheckBox Casilla(string texto, bool valor = false) =>
            new CheckBox { Text = texto, Checked = valor, AutoSize = true, Font = Fuente, Margin = new Padding(0, 5, 12, 3) };

        /// <summary>Tarjeta blanca con titulo y una grilla de 2 columnas (etiqueta | campo).</summary>
        public static (Panel Tarjeta, TableLayoutPanel Grilla) Seccion(string titulo, string descripcion = null)
        {
            // El ancho lo pone la columna que la contiene; el alto se calcula aca (AutoSize en paneles anidados
            // achica el ancho a lo minimo). Hijos con Dock=Top: el ultimo agregado queda arriba.
            var tarjeta = new Panel { BackColor = Tarjeta, Padding = new Padding(18, 12, 18, 14), Margin = new Padding(0, 0, 0, 14), Height = 120 };
            var grilla = new TableLayoutPanel { ColumnCount = 2, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top, BackColor = Tarjeta, Padding = new Padding(0, 6, 0, 0) };
            grilla.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 180));
            grilla.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            var tit = new Label { Text = titulo, Font = Subtitulo, ForeColor = Texto, Dock = DockStyle.Top, AutoSize = false, Height = Subtitulo.Height + 6 };
            Label desc = string.IsNullOrEmpty(descripcion) ? null : new Label { Text = descripcion, ForeColor = TextoSuave, Font = Fuente, Dock = DockStyle.Top, AutoSize = false };
            tarjeta.Controls.Add(grilla);
            if (desc != null) tarjeta.Controls.Add(desc);
            tarjeta.Controls.Add(tit);
            void Ajustar()
            {
                int w = desc != null && desc.Width > 50 ? desc.Width : Math.Max(100, tarjeta.ClientSize.Width - tarjeta.Padding.Horizontal);
                if (desc != null) { int hd = TextRenderer.MeasureText(desc.Text, desc.Font, new Size(w, 0), TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl).Height + 4; if (desc.Height != hd) desc.Height = hd; }
                int h = tarjeta.Padding.Vertical + tit.Height + (desc?.Height ?? 0) + grilla.Height;
                if (tarjeta.Height != h) tarjeta.Height = h;
            }
            tarjeta.Resize += (s, e) => { Ajustar(); tarjeta.Invalidate(); };   // si no, queda dibujado el borde anterior
            grilla.SizeChanged += (s, e) => Ajustar();
            if (desc != null) desc.SizeChanged += (s, e) => Ajustar();
            tarjeta.Paint += (s, e) => { using (var p = new Pen(Borde)) e.Graphics.DrawRectangle(p, 0, 0, tarjeta.Width - 1, tarjeta.Height - 1); };
            return (tarjeta, grilla);
        }

        public static void Fila(TableLayoutPanel g, string etiqueta, Control campo, string ayuda = null)
        {
            var l = Etiqueta(etiqueta, null, TextoSuave); l.Anchor = AnchorStyles.Left; l.Margin = new Padding(0, 7, 8, 3);
            g.Controls.Add(l, 0, g.RowCount);
            g.Controls.Add(campo, 1, g.RowCount);
            g.RowCount++;
            if (ayuda != null)
            {
                var a = Etiqueta(ayuda, Pequena, TextoSuave); a.Margin = new Padding(1, 0, 0, 6);
                g.Controls.Add(a, 1, g.RowCount); g.RowCount++;
            }
        }

        public static void FilaCompleta(TableLayoutPanel g, Control c)
        {
            g.Controls.Add(c, 0, g.RowCount); g.SetColumnSpan(c, 2); g.RowCount++;
        }

        public static FlowLayoutPanel Linea(params Control[] cs)
        {
            var f = new FlowLayoutPanel { AutoSize = true, WrapContents = true, Margin = new Padding(0), Anchor = AnchorStyles.Left | AnchorStyles.Right };
            f.Controls.AddRange(cs);
            return f;
        }

        /// <summary>Columna vertical con scroll cuyos hijos ocupan todo el ancho.</summary>
        public static FlowLayoutPanel Columna()
        {
            var f = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoScroll = true, BackColor = Fondo, Padding = new Padding(24, 8, 24, 24) };
            void Ajustar() { int w = f.ClientSize.Width - f.Padding.Horizontal - (f.VerticalScroll.Visible ? 0 : 0); foreach (Control c in f.Controls) c.Width = Math.Max(200, w); }
            f.Resize += (s, e) => Ajustar();
            f.ControlAdded += (s, e) => Ajustar();
            return f;
        }

        public static ListView Lista(params (string Titulo, int Ancho)[] columnas)
        {
            var l = new ListView { View = View.Details, FullRowSelect = true, HideSelection = false, MultiSelect = false, Font = Fuente, BorderStyle = BorderStyle.None, HeaderStyle = ColumnHeaderStyle.Nonclickable };
            foreach (var c in columnas) l.Columns.Add(c.Titulo, c.Ancho);
            return l;
        }

        public static Icon Icono()
        {
            using (var s = typeof(Estilo).Assembly.GetManifestResourceStream("labsetup.ico")) return s != null ? new Icon(s) : SystemIcons.Application;
        }

        public static void Avisar(IWin32Window w, string msg, bool error = false) =>
            MessageBox.Show(w, msg, "LabSetup", MessageBoxButtons.OK, error ? MessageBoxIcon.Warning : MessageBoxIcon.Information);

        public static bool Preguntar(IWin32Window w, string msg) =>
            MessageBox.Show(w, msg, "LabSetup", MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes;
    }

    /// <summary>Lista desplegable de codigos con su significado ("SE - Sede de ejemplo"); tambien acepta escribir un codigo nuevo.</summary>
    public class ComboCodigo : ComboBox
    {
        public ComboCodigo(System.Collections.Generic.IEnumerable<Codigo> codigos, int ancho = 200)
        {
            DropDownStyle = ComboBoxStyle.DropDown; Font = Estilo.Fuente; Width = ancho; Margin = new Padding(0, 3, 8, 3); Anchor = AnchorStyles.Left;
            foreach (var c in codigos) Items.Add(c);
        }
        /// <summary>El codigo elegido o escrito (lo que va antes de " - ").</summary>
        public string Valor
        {
            get { var t = (Text ?? "").Trim(); int i = t.IndexOf(" - ", StringComparison.Ordinal); return (i >= 0 ? t.Substring(0, i) : t).Trim().ToUpperInvariant(); }
            set
            {
                var c = Items.Cast<object>().OfType<Codigo>().FirstOrDefault(x => string.Equals(x.Valor, value, StringComparison.OrdinalIgnoreCase));
                if (c != null) SelectedItem = c; else Text = value ?? "";
            }
        }
    }

    /// <summary>Pastilla de color con texto (estado OK / aviso / error).</summary>
    public class Pastilla : Label
    {
        public Pastilla(string texto, Color color)
        {
            Text = texto; AutoSize = true; ForeColor = color; Font = Estilo.Negrita; Padding = new Padding(8, 2, 8, 2); Margin = new Padding(0, 4, 6, 4);
            BackColor = Color.FromArgb(28, color);
        }
    }
}
