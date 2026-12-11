using System;
using System.IO;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text;
using System.Xml;

namespace LabSetup
{
    /// <summary>JSON con lo que trae .NET Framework (sin DLL extra). UTF-8 sin BOM, con sangria.</summary>
    public static class Json
    {
        static readonly DataContractJsonSerializerSettings Ajustes = new DataContractJsonSerializerSettings
        {
            UseSimpleDictionaryFormat = true,
            EmitTypeInformation = EmitTypeInformation.Never,
        };

        public static T Leer<T>(string ruta)
        {
            try
            {
                using (var fs = File.OpenRead(ruta))
                    return (T)new DataContractJsonSerializer(typeof(T), Ajustes).ReadObject(fs);
            }
            catch (Exception e) when (e is SerializationException || e is XmlException)
            {
                throw new InvalidDataException($"{ruta} esta mal escrito (JSON): {e.Message}", e);
            }
        }

        public static string Texto<T>(T obj)
        {
            using (var ms = new MemoryStream())
            {
                using (var w = JsonReaderWriterFactory.CreateJsonWriter(ms, new UTF8Encoding(false), false, true, "  "))
                {
                    new DataContractJsonSerializer(typeof(T), Ajustes).WriteObject(w, obj);
                    w.Flush();
                }
                // DataContractJsonSerializer escapa "/" como "\/": valido, pero se lee peor
                return new UTF8Encoding(false).GetString(ms.ToArray()).Replace("\\/", "/");
            }
        }

        public static void Escribir<T>(string ruta, T obj)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(ruta));
            // Escritura segura: primero a un temporal y luego se reemplaza (no deja un JSON a medias)
            string tmp = ruta + ".tmp";
            File.WriteAllText(tmp, Texto(obj), new UTF8Encoding(false));
            if (File.Exists(ruta)) File.Replace(tmp, ruta, null); else File.Move(tmp, ruta);
        }
    }
}
