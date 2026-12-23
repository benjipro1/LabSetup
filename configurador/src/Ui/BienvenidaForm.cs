using System;
using System.Drawing;
using System.Linq;
using System.Threading;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    /// <summary>Quien configura: iniciar sesion con la cuenta del dashboard, o solo escribir el nombre. Lo de cada sala se
    /// pregunta al crearla. Deja el perfil guardado y lo devuelve en Resultado.</summary>
    public class BienvenidaForm : Form
    {
        public Tecnico Resultado;
        readonly Contexto ctx;
        readonly TextBox direccion, nombre;
        readonly Button entrar, sinCuenta;
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave, 560);
        CancellationTokenSource espera;

        public BienvenidaForm(Contexto ctx, bool primeraVez)
        {
            this.ctx = ctx;
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = primeraVez ? "LabSetup - Bienvenido" : "Agregar técnico";
            Icon = Estilo.Icono(); Font = Estilo.Fuente; BackColor = Estilo.Fondo;
            Size = new Size(660, 500); FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false; MinimizeBox = false;
            StartPosition = primeraVez ? FormStartPosition.CenterScreen : FormStartPosition.CenterParent;

            var col = Estilo.Columna(); col.Padding = new Padding(24, 20, 24, 12);
            var (t1, g1) = Estilo.Seccion(primeraVez ? "Bienvenido a LabSetup" : "Iniciar sesión",
                "Inicia sesión con tu cuenta del dashboard. Se abre el navegador, entras como siempre y vuelves aquí con tu nombre y tu correo listos.");
            Estilo.Fila(g1, "Dirección del dashboard", direccion = Estilo.Texto_(Sesion.Sugerida(ctx.At, ctx.Ajustes)), "la misma que abres en el navegador, ej. https://labsetup.ejemplo.cl");
            entrar = Estilo.Boton("Iniciar sesión", true, (s, e) => Entrar());
            Estilo.Fila(g1, "", entrar);
            Estilo.FilaCompleta(g1, estado); estado.Visible = false;
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Sin cuenta o sin internet", "Escribe tu nombre: aparece en las salas que configures y en los reportes.");
            Estilo.Fila(g2, "Nombre", nombre = Estilo.Texto_());
            sinCuenta = Estilo.Boton("Continuar sin cuenta", false, (s, e) => SinCuenta());
            Estilo.Fila(g2, "", sinCuenta);
            col.Controls.Add(t2);
            Controls.Add(col);

            // Enter usa el boton del campo donde se esta escribiendo
            direccion.Enter += (s, e) => AcceptButton = entrar; nombre.Enter += (s, e) => AcceptButton = sinCuenta;
            AcceptButton = entrar;
            Shown += (s, e) => { if (direccion.TextLength > 0) entrar.Focus(); else direccion.Focus(); };
            FormClosing += (s, e) => espera?.Cancel();
        }

        void Mostrar(string texto, Color color) { estado.Text = texto; estado.ForeColor = color; estado.Visible = texto.Length > 0; }

        async void Entrar()
        {
            if (espera != null) { espera.Cancel(); return; }
            var u = Sesion.Direccion(direccion.Text);
            if (u == null) { Mostrar("Escribe la dirección del dashboard, por ejemplo https://labsetup.ejemplo.cl", Estilo.Error); direccion.Focus(); return; }
            Cuenta c = null; string problema = null;
            using (espera = new CancellationTokenSource())
            {
                entrar.Text = "Cancelar"; direccion.Enabled = sinCuenta.Enabled = nombre.Enabled = false;
                Mostrar("Se abrió el navegador. Entra con tu cuenta y pulsa \"Continuar en LabSetup\".", Estilo.TextoSuave);
                try { c = await Sesion.Iniciar(u, Sesion.AbrirNavegador, espera.Token); }
                catch (OperationCanceledException) { problema = "No se inició sesión. Puedes intentarlo otra vez o continuar sin cuenta."; }
                catch (Exception e) { problema = "No se pudo iniciar sesión: " + e.Message; }
            }
            espera = null;
            if (IsDisposed || !Visible) return;
            entrar.Text = "Iniciar sesión"; direccion.Enabled = sinCuenta.Enabled = nombre.Enabled = true;
            if (c == null) { Mostrar(problema, Estilo.Error); return; }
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
