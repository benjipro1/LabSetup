# Publicar el dashboard con Cloudflare Tunnel + Access (paso a paso)

Esta guía es para quien **nunca ha usado Cloudflare**. Al final, el dashboard queda en una dirección como
`https://labsetup.tu-dominio`:

- las personas entran con un **código que les llega por correo**;
- los PCs de las salas envían sus reportes con un **token de servicio**;
- **no se abre ningún puerto** en el firewall del instituto.

> **Antes de empezar: pide permiso a TI.** Esto publica en internet un servicio que corre en un servidor del
> instituto, con un dominio y una cuenta de Cloudflare. TI debe aprobarlo y, lo ideal, ser dueño de la cuenta
> y del dominio. **No uses una cuenta ni un dominio personales**: cuando dejes el trabajo, el dashboard tiene
> que seguir funcionando sin ti.

## Cómo funciona (en simple)

```
PC de la sala ──https──▶ Cloudflare ◀──túnel (conexión de salida)── cloudflared ──▶ dashboard
navegador     ──https──▶ (Access: ¿quién eres?)                     (en la VM, junto al dashboard)
```

- **Cloudflare Tunnel.** En la VM corre un contenedor llamado `cloudflared`. Abre una conexión de **salida**
  hacia Cloudflare y la mantiene abierta. Cuando alguien entra a `https://labsetup.tu-dominio`, Cloudflare
  manda la visita por ese túnel hasta el dashboard. Como la conexión sale desde la VM, no hay que abrir puertos
  hacia adentro.
- **Cloudflare Access.** Es un portero que se pone delante del dashboard:
  - A una **persona** le pide su correo y le manda un código de 6 dígitos (*One-time PIN*). Solo entran los
    correos que tú permitas.
  - A un **PC** no le pide nada en pantalla: el motor manda dos cabeceras (`CF-Access-Client-Id` y
    `CF-Access-Client-Secret`) con el **token de servicio**, que va en el pendrive.
  - Además, el dashboard pide su propio token (`LABSETUP_TOKEN`) y revisa la firma que agrega Access.

El plan **gratuito** de Cloudflare Zero Trust alcanza (hasta 50 personas). Al activarlo, Cloudflare puede
pedir un medio de pago aunque el plan sea gratis: eso lo decide TI.

## Qué necesitas

1. **Permiso de TI** y, en lo posible, alguien de TI que haga contigo los pasos 1 y 2.
2. **Una cuenta de Cloudflare del trabajo.** Por ejemplo, un correo de TI o del área (no el tuyo personal).
   Agrega después a otra persona como administradora (paso 8).
3. **Un dominio en esa cuenta.** El dominio tiene que usar los DNS de Cloudflare. Opciones, de mejor a peor:
   - **Un dominio del instituto que ya esté en Cloudflare:** solo se le agrega un subdominio
     (`labsetup.dominio-del-instituto`). Pregúntale a TI.
   - **Un dominio nuevo y barato, comprado por el instituto** en *Cloudflare Registrar* (Domain Registration →
     Register Domains), solo para esto.
   - Un dominio personal: **solo para pruebas**. Cuando te vayas habría que cambiarlo todo.
4. **Salida a internet desde la VM** hacia Cloudflare por el puerto **7844** (TCP y UDP), que es el que usa
   el túnel. Si el firewall lo bloquea, TI debe permitirlo.
5. **Desde las salas:** que la red de los PCs (y su filtro web, si hay) deje entrar a
   `https://labsetup.tu-dominio`. Se prueba con `PROBAR-CONEXION.bat` (paso 7).

## Paso 1: cuenta y dominio

1. Entra a <https://dash.cloudflare.com> y crea la cuenta con el correo del trabajo.
2. Agrega el dominio (**Add a domain**) y elige el plan **Free**.
3. Cloudflare te da dos *nameservers* (por ejemplo `ana.ns.cloudflare.com`). Quien administra el dominio debe
   ponerlos en el registrador (NIC u otro). El cambio puede tardar unas horas. Cuando esté listo, el dominio
   aparece como **Active**.
   - Si compraste el dominio en Cloudflare, este paso ya está hecho.

## Paso 2: activar Zero Trust

1. En el panel, menú izquierdo: **Zero Trust**. Se abre <https://one.dash.cloudflare.com>.
2. La primera vez pide un **nombre de equipo** (*team name*), por ejemplo `labsetup-ejemplo`. Ese nombre
   forma el dominio `labsetup-ejemplo.cloudflareaccess.com`.
   - Anótalo: es la variable **`LABSETUP_CF_EQUIPO`**.
   - Si ya existía, está en **Settings** → **Custom Pages** (*Team domain*).
3. Elige el plan **Free**.
4. En **Settings** → **Authentication** → *Login methods* debe estar **One-time PIN**. Viene activo.

## Paso 3: crear el túnel

1. **Networks** → **Tunnels** → **Create a tunnel**.
2. Tipo **Cloudflared**. Nombre: `labsetup`. **Save tunnel**.
3. En "Install and run a connector", elige **Docker**. Aparece un comando parecido a:
   ```
   docker run cloudflare/cloudflared:latest tunnel --no-autoupdate run --token eyJhIjoi...
   ```
   Copia **solo lo que va después de `--token`** (un texto largo que empieza con `eyJ`). Esa es la variable
   **`TUNNEL_TOKEN`**. No ejecutes el comando: el contenedor ya está en el `docker-compose.yml`.
4. **Next**. Ahora se dice a qué dirección responde el túnel. En versiones nuevas del panel esto se llama
   *Published application routes*; en las anteriores, *Public Hostname*:
   - **Subdomain:** `labsetup`
   - **Domain:** tu dominio
   - **Service type:** `HTTP`
   - **URL:** `dashboard:8080` (el nombre del servicio en el `docker-compose.yml` y su puerto)
5. **Save**. El túnel aparece como *Inactive* hasta que se levante el stack (paso 6).

## Paso 4: el portero (aplicación de Access)

1. **Access** → **Applications** → **Add an application** → **Self-hosted**.
2. **Application name:** `LabSetup`. **Session duration:** `24 hours` (o lo que prefiera TI).
3. **Application domain:** subdominio `labsetup`, tu dominio y la ruta vacía.
4. Agrega **dos políticas** (*Policies* → *Add a policy*):

   | Política | Action | Include (Selector → Value) | Para quién |
   |---|---|---|---|
   | `Personas` | **Allow** | *Emails* → el correo de cada técnico, o *Emails ending in* → `@dominio-del-trabajo` | los técnicos que miran el dashboard |
   | `PCs de sala` | **Service Auth** | *Service Token* → `labsetup-pcs` (lo creas en el paso 5) | los PCs que envían reportes |

   La segunda política debe ser **Service Auth**, no *Allow*. Con *Allow*, Cloudflare intenta mandar a los PCs
   a la página del código por correo y los reportes no llegan.
   - Si el token todavía no existe, crea primero la política de personas, haz el paso 5 y vuelve.
5. *Login methods*: **One-time PIN**.
6. Guarda la aplicación. En su página (**Overview** o **Basic information**) copia el **Application Audience
   (AUD) Tag** (64 caracteres). Esa es la variable **`LABSETUP_CF_AUD`**.

## Paso 5: token de servicio para los PCs

1. **Access** → **Service auth** → **Service Tokens** → **Create Service Token**.
2. Nombre: `labsetup-pcs`.
3. **Duration:** elige una duración. Si eliges un año, anota en el calendario cuándo vence: ese día los PCs
   dejan de poder enviar reportes, hasta que crees otro y lo cargues en los pendrives.
4. **Generate token**. Aparecen el **Client ID** y el **Client Secret**.
   - **El secreto se muestra una sola vez:** cópialo ahora a un lugar seguro (el gestor de contraseñas de TI).
5. Vuelve a la aplicación del paso 4 y agrega este token a la política `PCs de sala`.

## Paso 6: levantar el stack en Portainer

Sigue [dashboard.md → Instalar en Portainer](dashboard.md#instalar-en-portainer) con:

- Compose path: `dashboard/docker-compose.yml`.
- Variables:

  | Variable | Valor |
  |---|---|
  | `LABSETUP_TOKEN` | un token largo inventado (ver dashboard.md); es el mismo que va en el Kit base |
  | `TUNNEL_TOKEN` | el del paso 3 |
  | `LABSETUP_CF_EQUIPO` | `tu-equipo.cloudflareaccess.com` (paso 2) |
  | `LABSETUP_CF_AUD` | el AUD del paso 4 |
  | `LABSETUP_ADMINS` | tu correo, para ver el panel de administración (ver [Roles](dashboard.md#roles)) |

En este modo el `docker-compose.yml` **no publica ningún puerto**: solo se entra por el túnel. En
**Networks** → **Tunnels**, el túnel debe pasar a **Healthy**.

Prueba desde tu navegador: abre `https://labsetup.tu-dominio`, escribe tu correo, copia el código que llega y
debe aparecer el dashboard (todavía sin salas).

## Paso 7: cargar el token en los pendrives y probar desde una sala

1. En el configurador: **Modo técnico** → **Kit base** → **Dashboard**:
   - **Dirección:** `https://labsetup.tu-dominio`
   - **Token de la app:** el `LABSETUP_TOKEN`
   - **Cloudflare Access ID:** el *Client ID* del paso 5
   - **Cloudflare Access secreto:** el *Client Secret* del paso 5
2. **Preparar pendrive**.
3. En un PC de la sala, conectado a la red de la sala, abre `PROBAR-CONEXION.bat` desde el pendrive. Lo bueno
   es:
   ```
   [OK] Dashboard https://labsetup.tu-dominio responde y acepta el token (version 1.3.0)
   ```

Si sale otra cosa:

| Mensaje | Qué significa | Qué hacer |
|---|---|---|
| *No se encuentra el nombre (DNS)* | La red no resuelve el dominio | Revisar la dirección; el DNS del instituto puede bloquear dominios nuevos (TI). |
| *Sin conexión con ... puerto 443* | La red o el firewall no dejan salir | TI debe permitir `labsetup.tu-dominio` desde la red de las salas. |
| *Responde otra página, no el dashboard* | Un filtro web o portal cautivo contesta en su lugar | Pedir a TI una excepción para el dominio. |
| *Cloudflare Access pide iniciar sesión* | Falta el token de servicio o la política no es *Service Auth* | Revisar el paso 4 (política `PCs de sala`) y los dos campos de Access del Kit base. |
| *Acceso prohibido (HTTP 403)* | Access rechazó el token de servicio | El token venció o se copió mal: revisar el paso 5. |
| *El dashboard rechaza el token* | `Token de la app` distinto de `LABSETUP_TOKEN` | Copiar el mismo valor en los dos lados. |
| *El servidor o Cloudflare no llegan al dashboard (HTTP 502/530)* | El túnel o el contenedor no corren | Portainer: revisar que `dashboard` y `cloudflared` estén corriendo, y el túnel *Healthy*. |
| *El dashboard rechaza la credencial de Cloudflare Access* | `LABSETUP_CF_EQUIPO` o `LABSETUP_CF_AUD` mal copiados | Corregir las variables del stack y hacer *redeploy*. |

Si el pendrive todavía no tiene `PROBAR-CONEXION.bat` (versión anterior a la 1.2.0), en PowerShell:

```powershell
Test-NetConnection labsetup.tu-dominio -Port 443
```

```powershell
Invoke-WebRequest https://labsetup.tu-dominio/salud -UseBasicParsing -MaximumRedirection 0
```

- Si la primera dice `TcpTestSucceeded : True`, la red llega a Cloudflare.
- Si la segunda falla con una redirección (302) hacia `cloudflareaccess.com`, también está bien: llegaste a
  Cloudflare y Access pide el código, porque esta prueba no lleva token.

## Paso 8: dejarlo en buenas manos

- **Otra persona administradora.** En <https://dash.cloudflare.com>: **Manage Account** → **Members** →
  **Invite**. Invita a alguien de TI con rol de administrador.
- **Anota dónde está cada cosa** en el gestor de contraseñas de TI:
  - la cuenta de Cloudflare;
  - el `LABSETUP_TOKEN`;
  - el *Client ID* y el *Client Secret* del token de servicio;
  - cuándo vence el token de servicio.
- **Cambiar un token** (si se pierde un pendrive o se va alguien):
  - Token de servicio: crea uno nuevo (paso 5), agrégalo a la política `PCs de sala`, cárgalo en el Kit base y
    prepara de nuevo los pendrives. Después borra el viejo.
  - `LABSETUP_TOKEN`: cámbialo en las variables del stack (**Pull and redeploy**) y en el Kit base.
- **Quién entra:** la lista de correos está en la política `Personas` del paso 4. Qué puede hacer cada uno se
  decide en el dashboard, en **Administración** → **Usuarios**.
