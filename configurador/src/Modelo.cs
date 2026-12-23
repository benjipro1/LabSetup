// Modelo de datos: refleja docs/formato-datos.md (contrato con el motor y el dashboard).
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.Serialization;
using System.Text.RegularExpressions;

namespace LabSetup
{
    [DataContract]
    public class Tecnico
    {
        [DataMember(Name = "version", Order = 0)] public int Version = 1;
        [DataMember(Name = "nombre", Order = 1)] public string Nombre = "";
        [DataMember(Name = "contacto", Order = 2)] public string Contacto = "";
        [DataMember(Name = "predeterminados", Order = 3)] public Predeterminados Predeterminados = new Predeterminados();
        /// <summary>Correo con que inicio sesion en el dashboard (vacio = perfil escrito a mano).</summary>
        [DataMember(Name = "cuenta", Order = 4, EmitDefaultValue = false)] public string Cuenta;

        public void Normalizar() { Predeterminados ??= new Predeterminados(); Predeterminados.Normalizar(); }
    }

    [DataContract]
    public class Predeterminados
    {
        [DataMember(Name = "nomenclatura", Order = 0)] public Nomenclatura Nomenclatura = new Nomenclatura();
        [DataMember(Name = "red", Order = 1)] public Red Red = new Red();
        [DataMember(Name = "dominio", Order = 2)] public Dominio Dominio = new Dominio();
        [DataMember(Name = "autologon", Order = 3)] public Autologon Autologon = new Autologon();

        public void Normalizar()
        {
            Nomenclatura ??= new Nomenclatura(); Red ??= new Red(); Dominio ??= new Dominio(); Autologon ??= new Autologon();
            if (Nomenclatura.DigitosEquipo == 0) Nomenclatura.DigitosEquipo = 2;
        }
    }

    [DataContract]
    public class Sala
    {
        [DataMember(Name = "version", Order = 0)] public int Version = 1;
        [DataMember(Name = "id", Order = 1)] public string Id = "";
        [DataMember(Name = "nombre", Order = 2)] public string Nombre = "";
        [DataMember(Name = "configuradaPor", Order = 3)] public string ConfiguradaPor = "";
        [DataMember(Name = "actualizada", Order = 4)] public string Actualizada = "";
        [DataMember(Name = "nomenclatura", Order = 5)] public Nomenclatura Nomenclatura = new Nomenclatura();
        [DataMember(Name = "red", Order = 6)] public Red Red = new Red();
        [DataMember(Name = "dominio", Order = 7)] public Dominio Dominio = new Dominio();
        [DataMember(Name = "autologon", Order = 8)] public Autologon Autologon = new Autologon();
        [DataMember(Name = "modulos", Order = 9)] public Modulos Modulos = new Modulos();
        [DataMember(Name = "programas", Order = 10)] public List<ProgramaSala> Programas = new List<ProgramaSala>();

        public void Normalizar()
        {
            Nomenclatura ??= new Nomenclatura(); Red ??= new Red(); Dominio ??= new Dominio(); Autologon ??= new Autologon();
            Modulos ??= new Modulos(); Modulos.Normalizar(); Programas ??= new List<ProgramaSala>();
            if (Nomenclatura.DigitosEquipo == 0) Nomenclatura.DigitosEquipo = 2;
            if (Nomenclatura.CantidadEquipos == 0) Nomenclatura.CantidadEquipos = 30;
            Red.Tipo = string.IsNullOrEmpty(Red.Tipo) ? "wifi" : Red.Tipo.ToLowerInvariant();
        }

        public static bool IdValido(string id) => !string.IsNullOrWhiteSpace(id) && Regex.IsMatch(id, "^[A-Za-z0-9-]+$");
        public string Carpeta => "Sala" + Id;
    }

    [DataContract]
    public class Nomenclatura
    {
        [DataMember(Name = "sede", Order = 0)] public string Sede = "";
        [DataMember(Name = "ambito", Order = 1)] public string Ambito = "";
        [DataMember(Name = "tipo", Order = 1)] public string Tipo = "";
        [DataMember(Name = "torre", Order = 2)] public string Torre = "";
        [DataMember(Name = "piso", Order = 3)] public string Piso = "";
        [DataMember(Name = "uso", Order = 4)] public string Uso = "";
        [DataMember(Name = "codigoSala", Order = 5)] public string CodigoSala = "";
        [DataMember(Name = "prefijo", Order = 6)] public string Prefijo = "";
        [DataMember(Name = "digitosEquipo", Order = 7)] public int DigitosEquipo = 2;
        [DataMember(Name = "numeroProfesor", Order = 8)] public string NumeroProfesor = "00";
        [DataMember(Name = "cantidadEquipos", Order = 9)] public int CantidadEquipos = 30;

        public string PrefijoCalculado => ((Sede ?? "") + (Ambito ?? "") + (Tipo ?? "") + (Torre ?? "") + (Piso ?? "") + (Uso ?? "") + (CodigoSala ?? "")).Trim().ToUpperInvariant();
        public string PrefijoEfectivo => (string.IsNullOrWhiteSpace(Prefijo) ? PrefijoCalculado : Prefijo.Trim()).ToUpperInvariant();
        public string Numero(int n) => n.ToString().PadLeft(Math.Max(1, DigitosEquipo), '0');
        public string NombreEquipo(int n) => PrefijoEfectivo + Numero(n);
        public string NumeroProfesorNormalizado => string.IsNullOrWhiteSpace(NumeroProfesor) ? "" : NumeroProfesor.Trim().PadLeft(DigitosEquipo, '0');
        public int Largo => PrefijoEfectivo.Length + DigitosEquipo;
    }

    [DataContract]
    public class Red
    {
        [DataMember(Name = "tipo", Order = 0)] public string Tipo = "wifi";
        [DataMember(Name = "ssid", Order = 1, EmitDefaultValue = false)] public string Ssid;
        public bool EsWifi => !string.Equals(Tipo, "cable", StringComparison.OrdinalIgnoreCase);
    }

    [DataContract]
    public class Dominio
    {
        [DataMember(Name = "unir", Order = 0)] public bool Unir;
        [DataMember(Name = "fqdn", Order = 1, EmitDefaultValue = false)] public string Fqdn;
        [DataMember(Name = "netbios", Order = 2, EmitDefaultValue = false)] public string Netbios;
        [DataMember(Name = "ou", Order = 3, EmitDefaultValue = false)] public string Ou;
    }

    [DataContract]
    public class Autologon
    {
        [DataMember(Name = "alumno", Order = 0, EmitDefaultValue = false)] public string Alumno;
        [DataMember(Name = "profesor", Order = 1, EmitDefaultValue = false)] public string Profesor;
    }

    [DataContract]
    public class Modulos
    {
        [DataMember(Name = "netsupport", Order = 0)] public ModNetSupport NetSupport = new ModNetSupport();
        [DataMember(Name = "office", Order = 1)] public ModOffice Office = new ModOffice();
        [DataMember(Name = "deepfreeze", Order = 2)] public ModDeepFreeze DeepFreeze = new ModDeepFreeze();
        public void Normalizar()
        {
            NetSupport ??= new ModNetSupport(); Office ??= new ModOffice(); DeepFreeze ??= new ModDeepFreeze();
            Office.ProductosSinClave ??= new List<string>();
        }
    }

    [DataContract]
    public class ModNetSupport
    {
        [DataMember(Name = "activo", Order = 0)] public bool Activo;
        [DataMember(Name = "roomSpec", Order = 1, EmitDefaultValue = false)] public string RoomSpec;
        [DataMember(Name = "tutorEnProfesor", Order = 2)] public bool TutorEnProfesor = true;
    }

    [DataContract]
    public class ModOffice
    {
        [DataMember(Name = "activo", Order = 0)] public bool Activo;
        [DataMember(Name = "claves", Order = 1, EmitDefaultValue = false)] public string Claves;
        [DataMember(Name = "productosSinClave", Order = 2)] public List<string> ProductosSinClave = new List<string>();
    }

    [DataContract]
    public class ModDeepFreeze
    {
        [DataMember(Name = "activo", Order = 0)] public bool Activo;
        [DataMember(Name = "instalador", Order = 1, EmitDefaultValue = false)] public string Instalador;
        [DataMember(Name = "enProfesor", Order = 2)] public bool EnProfesor;
    }

    [DataContract]
    public class ProgramaSala
    {
        [DataMember(Name = "id", Order = 0)] public string Id = "";
        [DataMember(Name = "aplicaA", Order = 1)] public string AplicaA = "todos";
    }

    [DataContract]
    public class Programa
    {
        public static readonly string[] Tipos = { "exe-silencioso", "msi", "asistente", "copiar", "comando" };

        [DataMember(Name = "version", Order = 0)] public int Version = 1;
        [DataMember(Name = "id", Order = 1)] public string Id = "";
        [DataMember(Name = "nombre", Order = 2)] public string Nombre = "";
        [DataMember(Name = "tipo", Order = 3)] public string Tipo = "exe-silencioso";
        [DataMember(Name = "instalador", Order = 4)] public string Instalador = "";
        [DataMember(Name = "argumentos", Order = 5, EmitDefaultValue = false)] public string Argumentos;
        [DataMember(Name = "codigosOk", Order = 6, EmitDefaultValue = false)] public List<int> CodigosOk;
        [DataMember(Name = "tiempoMaximoMin", Order = 7)] public int TiempoMaximoMin = 20;
        [DataMember(Name = "destino", Order = 8, EmitDefaultValue = false)] public string Destino;
        [DataMember(Name = "accesoDirecto", Order = 9, EmitDefaultValue = false)] public AccesoDirecto AccesoDirecto;
        [DataMember(Name = "verificar", Order = 10)] public Verificar Verificar = new Verificar();
        [DataMember(Name = "acciones", Order = 11)] public List<Accion> Acciones = new List<Accion>();

        public void Normalizar()
        {
            Verificar ??= new Verificar(); Acciones ??= new List<Accion>();
            if (TiempoMaximoMin <= 0) TiempoMaximoMin = 20;
        }
        public static bool IdValido(string id) => !string.IsNullOrWhiteSpace(id) && Regex.IsMatch(id, "^[a-z0-9-]+$");
        public IEnumerable<string> ArchivosPorSala => Acciones.Where(a => a.Tipo == "copiar-por-sala" && !string.IsNullOrEmpty(a.Archivo)).Select(a => a.Archivo);
    }

    [DataContract]
    public class AccesoDirecto
    {
        [DataMember(Name = "nombre", Order = 0)] public string Nombre = "";
        [DataMember(Name = "ejecutable", Order = 1)] public string Ejecutable = "";
    }

    [DataContract]
    public class Verificar
    {
        [DataMember(Name = "tipo", Order = 0)] public string Tipo = "ninguno";
        [DataMember(Name = "valor", Order = 1, EmitDefaultValue = false)] public string Valor;
    }

    [DataContract]
    public class Accion
    {
        public static readonly string[] Tipos = { "copiar-por-sala", "plantilla", "copiar", "registro", "comando", "servicio" };

        [DataMember(Name = "tipo", Order = 0)] public string Tipo = "copiar-por-sala";
        [DataMember(Name = "aplicaA", Order = 1, EmitDefaultValue = false)] public string AplicaA;
        [DataMember(Name = "archivo", Order = 2, EmitDefaultValue = false)] public string Archivo;
        [DataMember(Name = "origen", Order = 3, EmitDefaultValue = false)] public string Origen;
        [DataMember(Name = "destino", Order = 4, EmitDefaultValue = false)] public string Destino;
        [DataMember(Name = "ruta", Order = 5, EmitDefaultValue = false)] public string Ruta;
        [DataMember(Name = "nombre", Order = 6, EmitDefaultValue = false)] public string Nombre;
        [DataMember(Name = "valor", Order = 7, EmitDefaultValue = false)] public string Valor;
        [DataMember(Name = "tipoValor", Order = 8, EmitDefaultValue = false)] public string TipoValor;
        [DataMember(Name = "ejecutable", Order = 9, EmitDefaultValue = false)] public string Ejecutable;
        [DataMember(Name = "argumentos", Order = 10, EmitDefaultValue = false)] public string Argumentos;
        [DataMember(Name = "codigosOk", Order = 11, EmitDefaultValue = false)] public List<int> CodigosOk;
        [DataMember(Name = "accion", Order = 12, EmitDefaultValue = false)] public string AccionServicio;

        public string Describir()
        {
            string ap = string.IsNullOrEmpty(AplicaA) || AplicaA == "todos" ? "" : $"  [solo {AplicaA}]";
            switch (Tipo)
            {
                case "copiar-por-sala": return $"Copiar archivo de la sala '{Archivo}' -> {Destino}{ap}";
                case "plantilla": return $"Plantilla '{Origen}' (con comodines) -> {Destino}{ap}";
                case "copiar": return $"Copiar '{Origen}' -> {Destino}{ap}";
                case "registro": return $"Registro {Ruta}\\{Nombre} = {Valor} ({TipoValor ?? "String"}){ap}";
                case "comando": return $"Ejecutar {Ejecutable} {Argumentos}{ap}";
                case "servicio": return $"Servicio {Nombre}: {AccionServicio}{ap}";
                default: return Tipo;
            }
        }
    }

    [DataContract]
    public class Secretos
    {
        [DataMember(Name = "version", Order = 0)] public int Version = 1;
        [DataMember(Name = "redes", Order = 1)] public Dictionary<string, string> Redes = new Dictionary<string, string>();
        [DataMember(Name = "cuentas", Order = 2)] public Dictionary<string, string> Cuentas = new Dictionary<string, string>();
        [DataMember(Name = "office", Order = 3)] public Dictionary<string, List<ClaveOffice>> Office = new Dictionary<string, List<ClaveOffice>>();
        [DataMember(Name = "netsupport", Order = 4)] public LicenciaNss NetSupport = new LicenciaNss();
        [DataMember(Name = "dashboard", Order = 5)] public DashboardCfg Dashboard = new DashboardCfg();

        public void Normalizar()
        {
            Redes ??= new Dictionary<string, string>(); Cuentas ??= new Dictionary<string, string>();
            Office ??= new Dictionary<string, List<ClaveOffice>>(); NetSupport ??= new LicenciaNss(); Dashboard ??= new DashboardCfg();
        }
        public bool LicenciaCompleta => !string.IsNullOrWhiteSpace(NetSupport.Licenciatario) && !string.IsNullOrWhiteSpace(NetSupport.Serie)
                                        && !string.IsNullOrWhiteSpace(NetSupport.MaxClientes) && !string.IsNullOrWhiteSpace(NetSupport.CodigoAutorizacion);
        public static bool ClaveOfficeValida(string c) => c != null && Regex.IsMatch(c.Trim(), "^[A-Z0-9]{5}(-[A-Z0-9]{5}){4}$");
    }

    [DataContract]
    public class ClaveOffice
    {
        [DataMember(Name = "nombre", Order = 0)] public string Nombre = "";
        [DataMember(Name = "clave", Order = 1)] public string Clave = "";
    }

    [DataContract]
    public class LicenciaNss
    {
        [DataMember(Name = "licenciatario", Order = 0)] public string Licenciatario = "";
        [DataMember(Name = "serie", Order = 1)] public string Serie = "";
        [DataMember(Name = "maxClientes", Order = 2)] public string MaxClientes = "";
        [DataMember(Name = "codigoAutorizacion", Order = 3)] public string CodigoAutorizacion = "";
    }

    [DataContract]
    public class DashboardCfg
    {
        [DataMember(Name = "url", Order = 0)] public string Url = "";
        [DataMember(Name = "token", Order = 1)] public string Token = "";
        [DataMember(Name = "cfAccessClientId", Order = 2)] public string CfAccessClientId = "";
        [DataMember(Name = "cfAccessClientSecret", Order = 3)] public string CfAccessClientSecret = "";
    }

    [DataContract]
    public class Ajustes
    {
        [DataMember(Name = "perfil", Order = 0)] public string Perfil = "";
        [DataMember(Name = "ultimoDestino", Order = 1)] public string UltimoDestino = "";
        [DataMember(Name = "modoTecnico", Order = 2)] public bool ModoTecnico;
        /// <summary>Direccion donde se inicio sesion la ultima vez.</summary>
        [DataMember(Name = "dashboard", Order = 3, EmitDefaultValue = false)] public string Dashboard;
    }

    /// <summary>Listas para armar la nomenclatura (config\nomenclatura.json): codigo + significado.</summary>
    [DataContract]
    public class CatalogoNomenclatura
    {
        [DataMember(Name = "version", Order = 0)] public int Version = 1;
        [DataMember(Name = "sedes", Order = 1)] public List<Codigo> Sedes = new List<Codigo>();
        [DataMember(Name = "ambitos", Order = 2)] public List<Codigo> Ambitos = new List<Codigo>();
        [DataMember(Name = "tipos", Order = 3)] public List<Codigo> Tipos = new List<Codigo>();
        [DataMember(Name = "torres", Order = 4)] public List<Codigo> Torres = new List<Codigo>();
        [DataMember(Name = "usos", Order = 5)] public List<Codigo> Usos = new List<Codigo>();

        public void Normalizar()
        {
            Sedes ??= new List<Codigo>(); Ambitos ??= new List<Codigo>(); Tipos ??= new List<Codigo>(); Torres ??= new List<Codigo>(); Usos ??= new List<Codigo>();
        }

        /// <summary>Lo minimo para empezar (sin datos de ninguna institucion).</summary>
        public static CatalogoNomenclatura PorDefecto() => new CatalogoNomenclatura
        {
            Tipos = new List<Codigo> { new Codigo { Valor = "WS", Nombre = "Estación de trabajo" } },
            Torres = "ABCD".Select(c => new Codigo { Valor = c.ToString(), Nombre = "Torre " + c }).ToList(),
        };
    }

    [DataContract]
    public class Codigo
    {
        [DataMember(Name = "codigo", Order = 0)] public string Valor = "";
        [DataMember(Name = "nombre", Order = 1)] public string Nombre = "";
        public override string ToString() => string.IsNullOrWhiteSpace(Nombre) ? Valor : $"{Valor} - {Nombre}";
    }
}
