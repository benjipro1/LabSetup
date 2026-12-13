using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaProgramas : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly ListView lista = Estilo.Lista(("Programa", 200), ("Salas", 100));
        readonly FlowLayoutPanel col = Estilo.Columna();
        ProgramaEnDisco elegido;
        public string Titulo => "Programas";
        public string Subtitulo => "Programas extra que las salas pueden instalar. Eliges el instalador y LabSetup averigua cómo instalarlo solo.";

        public PantallaProgramas(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            var izq = new Panel { Dock = DockStyle.Left, Width = 360, Padding = new Padding(24, 0, 0, 24) };
            var marco = new Panel { Dock = DockStyle.Fill, BackColor = Color.White, Padding = new Padding(1) };
            lista.Dock = DockStyle.Fill; marco.Controls.Add(lista);
            var botones = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 44 };
            botones.Controls.Add(Estilo.Boton("+ Agregar programa", true, (s, e) => Agregar()));
            izq.Controls.Add(marco); izq.Controls.Add(botones);
            Controls.Add(col); Controls.Add(izq);
            lista.SelectedIndexChanged += (s, e) => { if (lista.SelectedItems.Count == 1) Mostrar((ProgramaEnDisco)lista.SelectedItems[0].Tag); };
        }

        public void Refrescar() => Cargar(elegido?.Programa.Id);

        void Cargar(string seleccionar)
        {
            var salas = ctx.At.Salas();
            lista.BeginUpdate(); lista.Items.Clear();
            foreach (var p in ctx.At.Programas())
            {
                var usan = salas.Where(s => s.Sala.Programas.Any(x => x.Id == p.Programa.Id)).Select(s => s.Sala.Id).ToList();
                var it = new ListViewItem(new[] { p.Programa.Nombre, usan.Any() ? string.Join(", ", usan) : "-" }) { Tag = p };
                lista.Items.Add(it);
                if (p.Programa.Id == seleccionar) it.Selected = true;
            }
            lista.EndUpdate();
            if (lista.SelectedItems.Count == 0) { if (lista.Items.Count > 0) lista.Items[0].Selected = true; else Vacio(); }
        }

        void Vacio()
        {
            elegido = null; col.Controls.Clear();
            var (t, g) = Estilo.Seccion("Todavía no hay programas extra",
                "NetSupport, Office y Deep Freeze ya vienen incluidos. Aquí se agregan otros programas que necesite alguna sala (por ejemplo 7-Zip o un programa de una asignatura).");
            Estilo.FilaCompleta(g, Estilo.Boton("+ Agregar programa", true, (s, e) => Agregar()));
            col.Controls.Add(t);
        }

        static string ComoSeInstala(Programa p) => p.Tipo switch
        {
            "msi" => "Solo, sin ventanas (instalador MSI)",
            "exe-silencioso" => $"Solo, sin ventanas ({p.Argumentos})",
            "asistente" => "Con su asistente: hay que completarlo en cada PC",
            "copiar" => $"Se copia la carpeta a {p.Destino}",
            "comando" => "Se ejecuta un comando",
            _ => p.Tipo,
        };

        void Mostrar(ProgramaEnDisco pd)
        {
            elegido = pd; var p = pd.Programa;
            col.SuspendLayout(); col.Controls.Clear();
            var (t, g) = Estilo.Seccion(p.Nombre);
            Estilo.Fila(g, "Instalador", Estilo.Etiqueta(string.IsNullOrEmpty(p.Instalador) ? "falta" : p.Instalador, Estilo.Mono, File.Exists(pd.RutaInstalador) || Directory.Exists(pd.RutaInstalador) ? Estilo.Texto : Estilo.Error));
            Estilo.Fila(g, "Cómo se instala", Estilo.Etiqueta(ComoSeInstala(p)));
            Estilo.Fila(g, "Cómo se comprueba", Estilo.Etiqueta(p.Verificar.Tipo == "desinstalar" ? $"Buscando \"{p.Verificar.Valor}\" en Programas instalados" :
                                                             p.Verificar.Tipo == "archivo" ? $"Buscando el archivo {p.Verificar.Valor}" : "No se comprueba (revísalo a mano en el primer PC)", null, null, 700));
            if (p.Acciones.Any()) Estilo.Fila(g, "Después de instalar", Estilo.Etiqueta(string.Join("\n", p.Acciones.Select(a => a.Describir())), null, Estilo.TextoSuave, 700));
            var usan = ctx.At.Salas().Where(s => s.Sala.Programas.Any(x => x.Id == p.Id)).Select(s => s.Sala.Id).ToList();
            Estilo.Fila(g, "Lo usan", Estilo.Etiqueta(usan.Any() ? "salas " + string.Join(", ", usan) : "ninguna sala todavía (se marca en el paso 4 de la sala)"));
            Estilo.FilaCompleta(g, Estilo.Linea(
                Estilo.Boton("Reemplazar instalador...", false, (o, e) => Reemplazar()),
                Estilo.Boton("Opciones avanzadas...", false, (o, e) => Avanzado(pd)),
                Estilo.Boton("Eliminar", false, (o, e) => Eliminar())));
            col.Controls.Add(t);
            col.ResumeLayout();
        }

        public void SeleccionarPrimero() { if (lista.Items.Count > 0) lista.Items[0].Selected = true; }

        void Agregar()
        {
            using (var f = new AgregarProgramaForm(ctx))
            {
                var r = f.ShowDialog(FindForm());
                if (r != DialogResult.OK && r != DialogResult.Retry) return;
                Cargar(f.Resultado.Programa.Id); ctx.Notificar();
                if (r == DialogResult.Retry) Avanzado(f.Resultado);
            }
        }

        void Reemplazar()
        {
            if (elegido == null) return;
            using (var d = new OpenFileDialog { Title = $"Nuevo instalador de {elegido.Programa.Nombre}", Filter = "Instaladores (*.exe;*.msi)|*.exe;*.msi|Todos|*.*" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                var det = Detector.Analizar(d.FileName);
                var p = elegido.Programa;
                string viejo = elegido.RutaInstalador;
                p.Instalador = AreaTrabajo.CopiarA(d.FileName, elegido.Dir);
                if (File.Exists(viejo) && !string.Equals(Path.GetFileName(viejo), p.Instalador, StringComparison.OrdinalIgnoreCase)) File.Delete(viejo);
                if (det.Reconocido) { p.Tipo = det.Tipo; p.Argumentos = det.Argumentos; }
                ctx.At.GuardarPrograma(p, p.Id);
                Cargar(p.Id); ctx.Notificar();
            }
        }

        void Avanzado(ProgramaEnDisco pd)
        {
            using (var f = new Form { Text = $"Opciones avanzadas - {pd.Programa.Nombre}", Size = new Size(940, 760), StartPosition = FormStartPosition.CenterParent, Icon = Estilo.Icono(), Font = Estilo.Fuente, MinimizeBox = false })
            {
                var ed = new EditorPrograma(ctx) { Dock = DockStyle.Fill };
                ed.Editar(pd);
                ed.Guardado += id => { Cargar(id); ctx.Notificar(); };
                f.Controls.Add(ed);
                f.ShowDialog(FindForm());
            }
            Cargar(elegido?.Programa.Id);
        }

        void Eliminar()
        {
            if (elegido == null) return;
            var usan = ctx.At.Salas().Where(s => s.Sala.Programas.Any(x => x.Id == elegido.Programa.Id)).Select(s => s.Sala.Id).ToList();
            if (!Estilo.Preguntar(this, $"¿Eliminar {elegido.Programa.Nombre}?" + (usan.Any() ? $"\n\nLo usan las salas {string.Join(", ", usan)}: habrá que quitarlo de ellas." : "") + "\n\nSe mueve a la papelera de LabSetup.")) return;
            ctx.At.EliminarPrograma(elegido); elegido = null; Cargar(null); ctx.Notificar();
        }
    }

    /// <summary>Agregar un programa: eliges el instalador y se detecta como instalarlo sin ventanas.</summary>
    public class AgregarProgramaForm : Form
    {
        readonly Contexto ctx;
        public ProgramaEnDisco Resultado;
        string archivo; InstaladorDetectado det;
        readonly Label lblArchivo = Estilo.Etiqueta("", Estilo.Mono);
        readonly FlowLayoutPanel deteccion = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Left | AnchorStyles.Right };
        readonly TextBox nombre = Estilo.Texto_();
        readonly Button agregar;

        public AgregarProgramaForm(Contexto ctx)
        {
            this.ctx = ctx;
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = "Agregar programa"; Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(720, 520);
            StartPosition = FormStartPosition.CenterParent; FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = MinimizeBox = false; BackColor = Estilo.Fondo;
            var col = Estilo.Columna();
            var (t, g) = Estilo.Seccion("1. Elige el instalador", "El archivo .exe o .msi que descargaste del sitio del programa.");
            Estilo.FilaCompleta(g, Estilo.Linea(Estilo.Boton("Elegir archivo...", true, (s, e) => Elegir()), lblArchivo));
            col.Controls.Add(t);
            var (t2, g2) = Estilo.Seccion("2. Lo que LabSetup detectó");
            Estilo.FilaCompleta(g2, deteccion);
            Estilo.Fila(g2, "Nombre", nombre);
            col.Controls.Add(t2);
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 56, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(16, 10, 16, 0), BackColor = Color.White };
            agregar = Estilo.Boton("Agregar a Programas", true, (s, e) => Crear(DialogResult.OK));
            barra.Controls.Add(agregar);
            barra.Controls.Add(Estilo.Boton("Opciones avanzadas...", false, (s, e) => Crear(DialogResult.Retry)));
            barra.Controls.Add(Estilo.Boton("Cancelar", false, (s, e) => DialogResult = DialogResult.Cancel));
            Controls.Add(col); Controls.Add(barra);
            deteccion.Controls.Add(Estilo.Etiqueta("Elige primero el instalador.", null, Estilo.TextoSuave));
            Shown += (s, e) => { if (archivo == null) Elegir(); };
        }

        public void Analizar(string ruta)   // tambien para capturas
        {
            archivo = ruta; det = Detector.Analizar(ruta);
            lblArchivo.Text = Path.GetFileName(ruta) + $"  ({Pendrive.Mb(new FileInfo(ruta).Length)})";
            nombre.Text = det.Nombre + (string.IsNullOrWhiteSpace(det.Version) || det.Nombre.Any(char.IsDigit) ? "" : " " + det.Version.Split(' ')[0]);
            deteccion.Controls.Clear();
            void L(bool ok, string t) => deteccion.Controls.Add(Estilo.Etiqueta((ok ? "✓  " : "!  ") + t, null, ok ? Estilo.Ok : Estilo.Aviso, 620));
            if (det.Reconocido) L(true, $"Instalador {det.Formato}: se instala solo, sin ventanas.");
            else L(false, "No se reconoce el tipo de instalador: en cada PC se abrirá su asistente para completarlo a mano. Si sabes cómo instalarlo en silencio, usa Opciones avanzadas.");
            L(true, $"Nombre leído del instalador: {det.Nombre}{(string.IsNullOrWhiteSpace(det.Version) ? "" : " (versión " + det.Version + ")")}");
            if (det.VerTipo == "desinstalar") L(true, $"Para comprobar que quedó instalado se busca \"{det.VerValor}\" en Programas instalados.");
            else L(false, "No se podrá comprobar solo si quedó instalado.");
        }

        void Elegir()
        {
            using (var d = new OpenFileDialog { Title = "Instalador del programa", Filter = "Instaladores (*.exe;*.msi)|*.exe;*.msi",
                InitialDirectory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads") })
                if (d.ShowDialog(this) == DialogResult.OK) Analizar(d.FileName);
        }

        void Crear(DialogResult r)
        {
            if (archivo == null) { Estilo.Avisar(this, "Elige primero el instalador."); return; }
            string id = AreaTrabajo.NombreArchivo(string.IsNullOrWhiteSpace(nombre.Text) ? det.Nombre : nombre.Text);
            var existentes = ctx.At.Programas().Select(p => p.Programa.Id).ToHashSet();
            if (id == "netsupport" || id == "autologon") id += "-extra";
            string baseId = id; for (int i = 2; existentes.Contains(id); i++) id = $"{baseId}-{i}";
            var p = new Programa
            {
                Id = id, Nombre = string.IsNullOrWhiteSpace(nombre.Text) ? det.Nombre : nombre.Text.Trim(), Tipo = det.Tipo,
                Argumentos = string.IsNullOrEmpty(det.Argumentos) ? null : det.Argumentos, TiempoMaximoMin = 20,
                Verificar = new Verificar { Tipo = det.VerTipo, Valor = det.VerTipo == "ninguno" ? null : det.VerValor },
            };
            try
            {
                Cursor = Cursors.WaitCursor;
                var pd = ctx.At.GuardarPrograma(p, null);
                p.Instalador = AreaTrabajo.CopiarA(archivo, pd.Dir);
                Resultado = ctx.At.GuardarPrograma(p, p.Id);
                DialogResult = r;
            }
            catch (Exception e) { Estilo.Avisar(this, "No se pudo agregar: " + e.Message, true); }
            finally { Cursor = Cursors.Default; }
        }
    }

    /// <summary>Archivos del kit base (NetSupport y Autologon), compartidos por todas las salas. Solo en Modo tecnico.</summary>
    public class EditorModulos
    {
        readonly Contexto ctx;
        public readonly FlowLayoutPanel Contenido = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true, Anchor = AnchorStyles.Left | AnchorStyles.Right };
        public EditorModulos(Contexto ctx) { this.ctx = ctx; }

        public void Refrescar()
        {
            Contenido.SuspendLayout(); Contenido.Controls.Clear();
            Archivo("Instalador de NetSupport", Path.Combine(ctx.At.DirNetSupport, "Setup.exe"), "Setup.exe de NetSupport School");
            Archivo("CKSINI.exe", Path.Combine(ctx.At.DirNetSupport, "CKSINI.exe"), "CKSINI.exe (calcula el checksum de los .ini)");
            Archivo("Plantilla client32u.ini", Path.Combine(ctx.At.DirNetSupport, NetSupportIni.PlantillaU), "client32u.ini de un PC alumno que funciona");
            Archivo("Plantilla client32.ini", Path.Combine(ctx.At.DirNetSupport, NetSupportIni.Plantilla), "Client32.ini de un PC alumno que funciona");
            Archivo("Autologon64.exe", ctx.At.RutaAutologon, "Autologon64.exe (Sysinternals)");
            Contenido.ResumeLayout();
        }

        void Archivo(string etiqueta, string destino, string titulo)
        {
            bool existe = File.Exists(destino);
            var estado = new Pastilla(existe ? "✓ " + Pendrive.Mb(new FileInfo(destino).Length) : "falta", existe ? Estilo.Ok : Estilo.Error);
            var b = Estilo.Boton(existe ? "Reemplazar..." : "Elegir...", false, (s, e) =>
            {
                using (var d = new OpenFileDialog { Title = titulo })
                {
                    if (d.ShowDialog(Contenido.FindForm()) != DialogResult.OK) return;
                    Directory.CreateDirectory(Path.GetDirectoryName(destino));
                    File.Copy(d.FileName, destino, true);
                    Refrescar(); ctx.Notificar();
                }
            });
            var l = new Label { Text = etiqueta, AutoSize = false, Width = 180, Height = 30, TextAlign = ContentAlignment.MiddleLeft, ForeColor = Estilo.TextoSuave, Font = Estilo.Fuente };
            var fila = Estilo.Linea(l, estado, b); fila.WrapContents = false;
            Contenido.Controls.Add(fila);
        }
    }
    public class EditorPrograma : UserControl
    {
        readonly Contexto ctx;
        public event Action<string> Guardado;
        public string IdActual { get; private set; }
        string dirActual;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        TextBox id, nombre, argumentos, codigos, destino, adNombre, adEjecutable, verValor;
        ComboBox tipo, verTipo;
        NumericUpDown tiempo;
        Label instalador, ayudaTipo;
        ListBox acciones;
        string instaladorNuevo; bool instaladorEsCarpeta;
        List<Accion> listaAcciones = new List<Accion>();
        readonly List<string> archivosNuevos = new List<string>();   // plantillas u origenes elegidos: se copian al guardar
        Control filaDestino, filaAcceso;

        public EditorPrograma(Contexto ctx)
        {
            this.ctx = ctx;
            var barra = new Panel { Dock = DockStyle.Bottom, Height = 56, BackColor = Color.White };
            var bf = new FlowLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(24, 10, 24, 0) };
            bf.Controls.Add(Estilo.Boton("Guardar programa", true, (s, e) => Guardar()));
            estado.Margin = new Padding(8, 9, 0, 0); bf.Controls.Add(estado);
            barra.Controls.Add(bf);
            Controls.Add(col); Controls.Add(barra);

            var (t1, g1) = Estilo.Seccion("Programa");
            Estilo.Fila(g1, "Identificador", id = Estilo.Texto_("", 160), "minúsculas, números y - (ej. 7zip, autocad-2025)");
            id.CharacterCasing = CharacterCasing.Lower;
            Estilo.Fila(g1, "Nombre visible", nombre = Estilo.Texto_());
            tipo = Estilo.Combo(false, Programa.Tipos); tipo.Width = 180; tipo.Anchor = AnchorStyles.Left;
            Estilo.Fila(g1, "Tipo de instalación", tipo);
            Estilo.FilaCompleta(g1, ayudaTipo = Estilo.Etiqueta("", null, Estilo.TextoSuave, 860));
            Estilo.Fila(g1, "Instalador", Estilo.Linea(instalador = Estilo.Etiqueta("", Estilo.Mono), Estilo.Boton("Elegir...", false, (s, e) => ElegirInstalador())));
            Estilo.Fila(g1, "Argumentos", argumentos = Estilo.Texto_(), "admite comodines");
            argumentos.Font = Estilo.Mono;
            Estilo.Fila(g1, "Códigos de salida OK", codigos = Estilo.Texto_("0, 3010, 1641", 160));
            Estilo.Fila(g1, "Tiempo máximo (min)", tiempo = Estilo.Numero(1, 240, 20));
            destino = Estilo.Texto_(); destino.Font = Estilo.Mono;
            Estilo.Fila(g1, "Carpeta de destino", destino, "solo tipo copiar");
            filaDestino = destino;
            adNombre = Estilo.Texto_("", 180); adEjecutable = Estilo.Texto_("", 180);
            Estilo.Fila(g1, "Acceso directo", filaAcceso = Estilo.Linea(Estilo.Etiqueta("nombre", null, Estilo.TextoSuave), adNombre, Estilo.Etiqueta("ejecutable", null, Estilo.TextoSuave), adEjecutable));
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Cómo saber si quedó instalado", "Se revisa antes (si ya está, no se reinstala), después de instalar y en la verificación (fase 3).");
            verTipo = Estilo.Combo(false, "archivo", "desinstalar", "ninguno"); verTipo.Width = 140; verTipo.Anchor = AnchorStyles.Left;
            Estilo.Fila(g2, "Regla", verTipo);
            Estilo.Fila(g2, "Valor", verValor = Estilo.Texto_(), "archivo: ruta (ej. %ProgramFiles%\\7-Zip\\7z.exe)  /  desinstalar: parte del nombre en Programas");
            verValor.Font = Estilo.Mono;
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("Acciones después de instalar",
                "Para configurar el programa en cada PC: copiar un archivo distinto por sala, una plantilla con comodines, un valor del registro, un comando o un servicio.");
            acciones = new ListBox { Height = 150, Font = Estilo.Fuente, Anchor = AnchorStyles.Left | AnchorStyles.Right, IntegralHeight = false, HorizontalScrollbar = true };
            Estilo.FilaCompleta(g3, acciones);
            Estilo.FilaCompleta(g3, Estilo.Linea(
                Estilo.Boton("+ Agregar", false, (s, e) => EditarAccion(-1)), Estilo.Boton("Editar", false, (s, e) => EditarAccion(acciones.SelectedIndex)),
                Estilo.Boton("Quitar", false, (s, e) => { if (acciones.SelectedIndex >= 0) { listaAcciones.RemoveAt(acciones.SelectedIndex); Pintar(); } }),
                Estilo.Boton("Subir", false, (s, e) => Mover(-1)), Estilo.Boton("Bajar", false, (s, e) => Mover(1))));
            acciones.DoubleClick += (s, e) => EditarAccion(acciones.SelectedIndex);
            col.Controls.Add(t3);

            var (t4, g4) = Estilo.Seccion("Comodines", null);
            Estilo.FilaCompleta(g4, Estilo.Etiqueta(
                "{SALA} id de la sala     {SALA_NOMBRE} nombre de la sala     {EQUIPO} numero del PC     {NOMBRE} nombre del PC\n" +
                "{PREFIJO} prefijo de la sala     {TIPO_EQUIPO} alumno o profesor     {TECNICO} dueno del pendrive     {DOMINIO} dominio\n" +
                "{PROGRAMA} carpeta del programa en el pendrive     {SALA_DIR} carpeta de la sala     %ProgramFiles%, %PUBLIC%... variables de Windows", Estilo.Mono, Estilo.TextoSuave));
            col.Controls.Add(t4);

            tipo.SelectedIndexChanged += (s, e) => AyudaTipo();
        }

        void AyudaTipo()
        {
            string t = (string)tipo.SelectedItem;
            ayudaTipo.Text = t switch
            {
                "msi" => "Se ejecuta msiexec /i <instalador> /qn /norestart + tus argumentos (ej. propiedades INSTALLDIR=...). Espera si Windows Installer esta ocupado.",
                "exe-silencioso" => "Se ejecuta el .exe con tus argumentos. Switches silenciosos comunes: NSIS /S   Inno Setup /VERYSILENT /NORESTART   InstallShield /s /v\"/qn\"   WiX/Burn /quiet /norestart.",
                "asistente" => "Abre el instalador normal y espera a que lo completes en pantalla (para los que no tienen modo silencioso).",
                "copiar" => "Copia la carpeta elegida (programa portable) a la carpeta de destino y puede crear un acceso directo en el Escritorio publico.",
                "comando" => "Ejecuta el archivo con tus argumentos, oculto (ej. un .bat o .cmd de configuracion).",
                _ => "",
            };
            bool copiar = t == "copiar";
            filaDestino.Enabled = filaAcceso.Enabled = copiar;
            argumentos.Enabled = codigos.Enabled = !copiar;
        }

        public void Nuevo() => Cargar(new Programa(), null);
        public void Editar(ProgramaEnDisco p) => Cargar(p.Programa, p.Dir);

        void Cargar(Programa p, string dir)
        {
            p.Normalizar();
            IdActual = dir == null ? null : p.Id; dirActual = dir; instaladorNuevo = null; archivosNuevos.Clear();
            id.Text = p.Id; nombre.Text = p.Nombre; tipo.SelectedItem = Programa.Tipos.Contains(p.Tipo) ? p.Tipo : "exe-silencioso";
            instalador.Text = string.IsNullOrEmpty(p.Instalador) ? "(sin elegir)" : p.Instalador;
            argumentos.Text = p.Argumentos; codigos.Text = string.Join(", ", p.CodigosOk ?? new List<int> { 0, 3010, 1641 });
            tiempo.Value = Math.Max(1, Math.Min(240, p.TiempoMaximoMin)); destino.Text = p.Destino;
            adNombre.Text = p.AccesoDirecto?.Nombre; adEjecutable.Text = p.AccesoDirecto?.Ejecutable;
            verTipo.SelectedItem = p.Verificar.Tipo ?? "ninguno"; verValor.Text = p.Verificar.Valor;
            listaAcciones = p.Acciones.ToList();
            Pintar(); AyudaTipo(); estado.Text = "";
        }

        void Pintar() { acciones.Items.Clear(); foreach (var a in listaAcciones) acciones.Items.Add(a.Describir()); }

        void Mover(int d)
        {
            int i = acciones.SelectedIndex, j = i + d;
            if (i < 0 || j < 0 || j >= listaAcciones.Count) return;
            (listaAcciones[i], listaAcciones[j]) = (listaAcciones[j], listaAcciones[i]); Pintar(); acciones.SelectedIndex = j;
        }

        void EditarAccion(int i)
        {
            using (var f = new AccionForm(i >= 0 ? listaAcciones[i] : new Accion()))
            {
                if (f.ShowDialog(this) != DialogResult.OK) return;
                if (f.ArchivoElegido != null) archivosNuevos.Add(f.ArchivoElegido);
                if (i >= 0) listaAcciones[i] = f.Resultado; else listaAcciones.Add(f.Resultado);
                Pintar();
            }
        }

        void ElegirInstalador()
        {
            if ((string)tipo.SelectedItem == "copiar")
            {
                using (var d = new FolderBrowserDialog { Description = "Carpeta del programa portable" })
                    if (d.ShowDialog(this) == DialogResult.OK) { instaladorNuevo = d.SelectedPath; instaladorEsCarpeta = true; instalador.Text = Path.GetFileName(d.SelectedPath) + "\\ (se copia al guardar)"; }
            }
            else
            {
                using (var d = new OpenFileDialog { Title = "Instalador", Filter = "Instaladores (*.exe;*.msi;*.bat;*.cmd)|*.exe;*.msi;*.bat;*.cmd|Todos|*.*" })
                    if (d.ShowDialog(this) == DialogResult.OK)
                    {
                        instaladorNuevo = d.FileName; instaladorEsCarpeta = false; instalador.Text = Path.GetFileName(d.FileName) + " (se copia al guardar)";
                        if (d.FileName.EndsWith(".msi", StringComparison.OrdinalIgnoreCase)) tipo.SelectedItem = "msi";
                        if (string.IsNullOrWhiteSpace(nombre.Text)) nombre.Text = Path.GetFileNameWithoutExtension(d.FileName);
                        if (string.IsNullOrWhiteSpace(id.Text)) id.Text = AreaTrabajo.NombreArchivo(Path.GetFileNameWithoutExtension(d.FileName));
                    }
            }
        }

        void Guardar()
        {
            string nid = id.Text.Trim();
            if (!Programa.IdValido(nid)) { Estilo.Avisar(this, "El identificador solo admite minúsculas, números y '-'.", true); return; }
            if ((IdActual == null || IdActual != nid) && ctx.At.Programas().Any(p => p.Programa.Id == nid)) { Estilo.Avisar(this, $"Ya existe el programa {nid}.", true); return; }
            List<int> cods;
            try { cods = codigos.Text.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries).Select(int.Parse).ToList(); }
            catch { Estilo.Avisar(this, "Los códigos de salida deben ser números separados por coma.", true); return; }
            var p = new Programa
            {
                Id = nid, Nombre = string.IsNullOrWhiteSpace(nombre.Text) ? nid : nombre.Text.Trim(), Tipo = (string)tipo.SelectedItem,
                Instalador = instalador.Text.StartsWith("(") ? "" : instalador.Text.Replace(" (se copia al guardar)", "").TrimEnd('\\'),
                Argumentos = string.IsNullOrWhiteSpace(argumentos.Text) ? null : argumentos.Text.Trim(), CodigosOk = cods.Any() ? cods : null,
                TiempoMaximoMin = (int)tiempo.Value,
                Destino = (string)tipo.SelectedItem == "copiar" ? destino.Text.Trim() : null,
                AccesoDirecto = (string)tipo.SelectedItem == "copiar" && !string.IsNullOrWhiteSpace(adEjecutable.Text) ? new AccesoDirecto { Nombre = adNombre.Text.Trim(), Ejecutable = adEjecutable.Text.Trim() } : null,
                Verificar = new Verificar { Tipo = (string)verTipo.SelectedItem, Valor = string.IsNullOrWhiteSpace(verValor.Text) ? null : verValor.Text.Trim() },
                Acciones = listaAcciones,
            };
            try
            {
                var pd = ctx.At.GuardarPrograma(p, IdActual);
                if (instaladorNuevo != null)
                {
                    if (instaladorEsCarpeta) { AreaTrabajo.CopiarCarpeta(instaladorNuevo, Path.Combine(pd.Dir, Path.GetFileName(instaladorNuevo))); p.Instalador = Path.GetFileName(instaladorNuevo); }
                    else p.Instalador = AreaTrabajo.CopiarA(instaladorNuevo, pd.Dir);
                }
                foreach (var a in archivosNuevos.Where(File.Exists)) AreaTrabajo.CopiarA(a, pd.Dir);
                pd = ctx.At.GuardarPrograma(p, p.Id);
                Cargar(pd.Programa, pd.Dir);
                estado.Text = $"Guardado a las {DateTime.Now:HH:mm}"; estado.ForeColor = Estilo.Ok;
                Guardado?.Invoke(p.Id);
            }
            catch (Exception e) { Estilo.Avisar(this, "No se pudo guardar: " + e.Message, true); }
        }
    }

    /// <summary>Editar una accion posterior a la instalacion (los campos cambian segun el tipo).</summary>
    public class AccionForm : Form
    {
        public Accion Resultado; public string ArchivoElegido;
        readonly ComboBox tipo = Estilo.Combo(false, Accion.Tipos), aplica = Estilo.Combo(false, "todos", "alumnos", "profesor"),
                          tipoValor = Estilo.Combo(false, "String", "DWord", "QWord", "ExpandString", "MultiString"),
                          accionSrv = Estilo.Combo(false, "detener", "iniciar", "automatico", "manual");
        readonly TextBox archivo = Estilo.Texto_(), origen = Estilo.Texto_(), destino = Estilo.Texto_(), ruta = Estilo.Texto_(), nombre = Estilo.Texto_(),
                         valor = Estilo.Texto_(), ejecutable = Estilo.Texto_(), argumentos = Estilo.Texto_(), codigos = Estilo.Texto_("0");
        readonly Dictionary<Control, string[]> visiblePara = new Dictionary<Control, string[]>();
        readonly Label ayuda = Estilo.Etiqueta("", null, Estilo.TextoSuave, 560);

        public AccionForm(Accion a)
        {
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = "Accion"; Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(680, 560); StartPosition = FormStartPosition.CenterParent;
            FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = MinimizeBox = false; BackColor = Color.White;
            var g = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, Padding = new Padding(18), AutoScroll = true };
            g.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 150)); g.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            Estilo.Fila(g, "Tipo", tipo); Estilo.Fila(g, "Aplica a", aplica);
            Estilo.FilaCompleta(g, ayuda);
            F(g, "Archivo de la sala", archivo, "copiar-por-sala");
            var elegir = Estilo.Boton("Elegir...", false, (s, e) => ElegirOrigen());
            F(g, "Origen", Estilo.Linea(origen, elegir), "plantilla", "copiar"); origen.Width = 300; origen.Anchor = AnchorStyles.Left;
            F(g, "Destino en el PC", destino, "copiar-por-sala", "plantilla", "copiar");
            F(g, "Ruta del registro", ruta, "registro");
            F(g, "Nombre", nombre, "registro", "servicio");
            F(g, "Valor", valor, "registro"); F(g, "Tipo de valor", tipoValor, "registro");
            F(g, "Ejecutable", ejecutable, "comando"); F(g, "Argumentos", argumentos, "comando"); F(g, "Codigos OK", codigos, "comando");
            F(g, "Accion", accionSrv, "servicio");
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 52, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(12, 10, 12, 0) };
            var ok = Estilo.Boton("Aceptar", true, (s, e) => Aceptar()); barra.Controls.Add(ok); barra.Controls.Add(Estilo.Boton("Cancelar", false, (s, e) => DialogResult = DialogResult.Cancel));
            Controls.Add(g); Controls.Add(barra); AcceptButton = ok;

            tipo.SelectedItem = Accion.Tipos.Contains(a.Tipo) ? a.Tipo : Accion.Tipos[0];
            aplica.SelectedItem = string.IsNullOrEmpty(a.AplicaA) ? "todos" : a.AplicaA;
            archivo.Text = a.Archivo; origen.Text = a.Origen; destino.Text = a.Destino; ruta.Text = a.Ruta; nombre.Text = a.Nombre; valor.Text = a.Valor;
            tipoValor.SelectedItem = a.TipoValor ?? "String"; ejecutable.Text = a.Ejecutable; argumentos.Text = a.Argumentos;
            codigos.Text = a.CodigosOk == null ? "0" : string.Join(", ", a.CodigosOk); accionSrv.SelectedItem = a.AccionServicio ?? "detener";
            tipo.SelectedIndexChanged += (s, e) => Visibilidad(); Visibilidad();
        }

        void F(TableLayoutPanel g, string etq, Control c, params string[] tipos)
        {
            int fila = g.RowCount; Estilo.Fila(g, etq, c);
            visiblePara[g.GetControlFromPosition(0, fila)] = tipos; visiblePara[c] = tipos;
        }

        void Visibilidad()
        {
            string t = (string)tipo.SelectedItem;
            foreach (var kv in visiblePara) kv.Key.Visible = kv.Value.Contains(t);
            ayuda.Text = t switch
            {
                "copiar-por-sala" => "Cada sala aporta su propio archivo (se elige en Salas > Programas extra). Ej.: el .ini con la sala de un programa de aula.",
                "plantilla" => "Un archivo de texto del programa con comodines ({SALA}, {NOMBRE}...) que se completa en cada PC y se copia al destino.",
                "copiar" => "Copia un archivo o carpeta del programa tal cual (ej. un manual en %PUBLIC%\\Desktop).",
                "registro" => "Crea o cambia un valor del registro. Ej.: HKLM:\\SOFTWARE\\Programa  Sala = {SALA}",
                "comando" => "Ejecuta un comando oculto y espera. Ej.: %ProgramFiles%\\Programa\\config.exe /sala {SALA}",
                "servicio" => "Detener, iniciar o cambiar el inicio de un servicio. Ojo: iniciar herramientas de control remoto desde el script puede hacer que el antivirus lo corte; mejor 'automatico'.",
                _ => "",
            };
        }

        void ElegirOrigen()
        {
            using (var d = new OpenFileDialog { Title = "Archivo del programa (plantilla u origen)" })
                if (d.ShowDialog(this) == DialogResult.OK) { ArchivoElegido = d.FileName; origen.Text = Path.GetFileName(d.FileName); }
        }

        void Aceptar()
        {
            string t = (string)tipo.SelectedItem;
            string N(TextBox x) => string.IsNullOrWhiteSpace(x.Text) ? null : x.Text.Trim();
            Resultado = new Accion { Tipo = t, AplicaA = (string)aplica.SelectedItem == "todos" ? null : (string)aplica.SelectedItem };
            switch (t)
            {
                case "copiar-por-sala": Resultado.Archivo = N(archivo); Resultado.Destino = N(destino); break;
                case "plantilla": case "copiar": Resultado.Origen = N(origen); Resultado.Destino = N(destino); break;
                case "registro": Resultado.Ruta = N(ruta); Resultado.Nombre = N(nombre); Resultado.Valor = valor.Text; Resultado.TipoValor = (string)tipoValor.SelectedItem; break;
                case "comando":
                    Resultado.Ejecutable = N(ejecutable); Resultado.Argumentos = N(argumentos);
                    try { Resultado.CodigosOk = codigos.Text.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries).Select(int.Parse).ToList(); }
                    catch { Estilo.Avisar(this, "Codigos OK: numeros separados por coma.", true); return; }
                    break;
                case "servicio": Resultado.Nombre = N(nombre); Resultado.AccionServicio = (string)accionSrv.SelectedItem; break;
            }
            bool falta = (t == "copiar-por-sala" && (Resultado.Archivo == null || Resultado.Destino == null)) || ((t == "plantilla" || t == "copiar") && (Resultado.Origen == null || Resultado.Destino == null))
                      || (t == "registro" && (Resultado.Ruta == null || Resultado.Nombre == null)) || (t == "comando" && Resultado.Ejecutable == null) || (t == "servicio" && Resultado.Nombre == null);
            if (falta) { Estilo.Avisar(this, "Completa los campos de esta accion.", true); return; }
            DialogResult = DialogResult.OK;
        }
    }
}
