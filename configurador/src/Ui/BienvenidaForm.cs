using System;
using System.Drawing;
using System.Linq;
using System.Threading;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    /// <summary>Quien configura. Es para operadores: un solo boton, "Iniciar sesion", con la cuenta del dashboard. La direccion
    /// viene dentro del programa (Sesion.Sugerida) y solo se pide si no se sabe. Sin cuenta basta el nombre. Lo de cada sala
    /// se pregunta al crearla. Deja el perfil guardado y lo devuelve en Resultado.</summary>
    public class BienvenidaForm : Form
    {
        public Tecnico Resultado;
        readonly Contexto ctx;
        readonly TextBox direccion, nombre;
        readonly Button entrar, sinCuenta;
        readonly Label destino = Estilo.Etiqueta("", null, Estilo.TextoSuave, 500), estado = Estilo.Etiqueta("", null, Estilo.TextoSuave, 500);
        readonly LinkLabel otra = Enlace("Usar otra dirección"), verSinCuenta = Enlace("No tengo cuenta o no hay internet");
        readonly Control filaDireccion;
        readonly Panel tarjetaSinCuenta;
        CancellationTokenSource espera;

        static LinkLabel Enlace(string t) => new LinkLabel { Text = t, AutoSize = true, LinkColor = Estilo.Acento, ActiveLinkColor = Estilo.Texto, LinkBehavior = LinkBehavior.HoverUnderline, Margin = new Padding(0, 4, 0, 4) };

        /// <param name="conocida">Direccion del dashboard; null = la que sepa el programa.</param>
        public BienvenidaForm(Contexto ctx, bool primeraVez, string conocida = null)
        {
            this.ctx = ctx;
            conocida ??= Sesion.Sugerida(ctx.At, ctx.Ajustes);
            bool seSabe = Sesion.Direccion(conocida) != null;
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = primeraVez ? "LabSetup - Bienvenido" : "Agregar técnico";
            Icon = Estilo.Icono(); Font = Estilo.Fuente; BackColor = Estilo.Fondo;
            Size = new Size(600, 330); FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false; MinimizeBox = false;
            StartPosition = primeraVez ? FormStartPosition.CenterScreen : FormStartPosition.CenterParent;

            var col = Estilo.Columna(); col.Padding = new Padding(24, 20, 24, 8); col.AutoScroll = false;
            var (t1, g1) = Estilo.Seccion(primeraVez ? "Bienvenido a LabSetup" : "Iniciar sesión",
                seSabe ? "Entra con la misma cuenta que usas en el dashboard." : "Para entrar con tu cuenta, abre el dashboard y descarga LabSetup desde ahí. Si sabes su dirección, también puedes escribirla.");
            var lbl = Estilo.Etiqueta("Dirección del dashboard", null, Estilo.TextoSuave); lbl.Margin = new Padding(0, 7, 8, 3);
            filaDireccion = Estilo.Linea(lbl, direccion = Estilo.Texto_(conocida, 320));
            Estilo.FilaCompleta(g1, filaDireccion);
            entrar = Estilo.Boton("Iniciar sesión", true, (s, e) => Entrar());
            entrar.Font = Estilo.Subtitulo; entrar.Padding = new Padding(22, 6, 22, 6); entrar.Margin = new Padding(0, 8, 0, 6);
            Estilo.FilaCompleta(g1, entrar);
            Estilo.FilaCompleta(g1, destino); Estilo.FilaCompleta(g1, estado); Estilo.FilaCompleta(g1, otra);
            col.Controls.Add(t1);
            col.Controls.Add(verSinCuenta);

            Panel t2; TableLayoutPanel g2;
            (t2, g2) = Estilo.Seccion("Sin cuenta", "Escribe tu nombre: aparece en las salas que configures y en los reportes.");
            tarjetaSinCuenta = t2;
            Estilo.Fila(g2, "Nombre", nombre = Estilo.Texto_());
            sinCuenta = Estilo.Boton("Continuar sin cuenta", false, (s, e) => SinCuenta());
            Estilo.Fila(g2, "", sinCuenta);
            col.Controls.Add(t2);
            Controls.Add(col);

            filaDireccion.Visible = !seSabe; destino.Visible = seSabe; estado.Visible = otra.Visible = false;   // "otra" solo si falla
            if (seSabe) destino.Text = "Se abrirá el navegador en " + Sesion.Direccion(conocida).Authority;
            tarjetaSinCuenta.Visible = !seSabe; verSinCuenta.Visible = seSabe;
            otra.LinkClicked += (s, e) => { filaDireccion.Visible = true; destino.Visible = otra.Visible = false; Ajustar(); direccion.Focus(); direccion.SelectAll(); };
            verSinCuenta.LinkClicked += (s, e) => { tarjetaSinCuenta.Visible = true; verSinCuenta.Visible = false; Ajustar(); nombre.Focus(); };
            // Enter usa el boton del campo donde se esta escribiendo
            direccion.Enter += (s, e) => AcceptButton = entrar; nombre.Enter += (s, e) => AcceptButton = sinCuenta;
            AcceptButton = entrar;
            t1.SizeChanged += (s, e) => Ajustar(); t2.SizeChanged += (s, e) => Ajustar();
            Load += (s, e) => Ajustar();
            Shown += (s, e) => { Ajustar(); if (seSabe) entrar.Focus(); else direccion.Focus(); };
            FormClosing += (s, e) => espera?.Cancel();
        }

        /// <summary>La ventana mide lo que se esta mostrando.</summary>
        void Ajustar()
        {
            var col = Controls[0]; int alto = col.Padding.Vertical;
            foreach (Control c in col.Controls) if (c.Visible) alto += c.Height + c.Margin.Vertical;
            if (alto > col.Padding.Vertical && ClientSize.Height != alto) ClientSize = new Size(ClientSize.Width, alto);
        }

        void Mostrar(string texto, Color color) { estado.Text = texto; estado.ForeColor = color; estado.Visible = texto.Length > 0; Ajustar(); }

        async void Entrar()
        {
            if (espera != null) { espera.Cancel(); return; }
            var u = Sesion.Direccion(direccion.Text);
            if (u == null) { Mostrar("Escribe la dirección del dashboard, por ejemplo https://labsetup.ejemplo.cl", Estilo.Error); direccion.Focus(); return; }
            bool conDestino = destino.Visible;
            Cuenta c = null; string problema = null;
            using (espera = new CancellationTokenSource())
            {
                entrar.Text = "Cancelar"; direccion.Enabled = sinCuenta.Enabled = nombre.Enabled = verSinCuenta.Enabled = false; destino.Visible = otra.Visible = false;
                Mostrar("Sigue en el navegador: entra con tu cuenta y pulsa \"Continuar en LabSetup\".", Estilo.Texto);
                try { c = await Sesion.Iniciar(u, Sesion.AbrirNavegador, espera.Token); }
                catch (OperationCanceledException) { problema = "No se inició sesión. Puedes intentarlo otra vez."; }
                catch (Exception e) { problema = "No se pudo iniciar sesión: " + e.Message; }
            }
            espera = null;
            if (IsDisposed || !Visible) return;
            entrar.Text = "Iniciar sesión"; direccion.Enabled = sinCuenta.Enabled = nombre.Enabled = verSinCuenta.Enabled = true; destino.Visible = conDestino;
            if (c == null) { otra.Visible = !filaDireccion.Visible; Mostrar(problema, Estilo.Error); return; }
            ctx.Ajustes.Dashboard = u.ToString().TrimEnd('/');
            Terminar(() => Sesion.GuardarPerfil(ctx.At, c));
        }

        void SinCuenta()
        {
            string n = nombre.Text.Trim();
            if (n.Length == 0) { Estilo.Avisar(this, "Escribe tu nombre."); nombre.Focus(); return; }
            var igual = ctx.At.Perfiles().FirstOrDefault(p => AreaTrabajo.NombreArchivo(p.Nombre) == AreaTrabajo.NombreArchivo(n));
            if (igual != null) { Terminar(() => igual); return; }
            Terminar(() => { var t = new Tecnico { Nombre = n }; ctx.At.GuardarPerfil(t); return t; });
        }

        void Terminar(Func<Tecnico> guardar)
        {
            try { Resultado = guardar(); }
            catch (Exception e) { Mostrar("No se pudo guardar tu perfil: " + e.Message, Estilo.Error); return; }
            Activate();   // el navegador quedo encima
            DialogResult = DialogResult.OK;
        }
    }
}
