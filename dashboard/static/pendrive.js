// Configurar > Pendrive: elegir salas y llevarlas, en un .zip o escribiendo directo en el pendrive (Chrome y Edge).
// Al escribir directo se copia solo lo que cambio, se vuelve a leer cada archivo para comprobarlo y no se toca logs\.
// Chrome y Edge no dejan que una pagina escriba algunos tipos (.ini, .cfg, .dll, .lnk...), ni los muestran al listar: esos
// van juntos en config/aparte.zip y el motor los pone en su lugar al abrir INICIAR.bat (Completar-Pendrive).
(function () {
  'use strict';
  var $ = function (id) { return document.getElementById(id); };
  var CARPETA = 'LabSetup', INDICE = 'config/contenido.json', APARTE = 'config/aparte.zip', PUESTOS = 'config/aparte.txt';
  /** Lo unico que se limpia: lo demas del pendrive (y los registros) no se toca. */
  var PROPIAS = ['config', 'motor', 'programas', 'salas'];
  var tamano = window.Subidas.tamano;

  function pedir(url, datos) {
    return fetch(url, { method: 'POST', headers: { 'HX-Request': 'true', 'Content-Type': 'application/json' }, body: JSON.stringify(datos) }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (j) {
        if (!r.ok) throw new Error(j.error || 'No se pudo preparar. Recarga la página e intenta de nuevo.');
        return j;
      });
    }, function () { throw new Error('No hay conexión con el dashboard. Intenta de nuevo.'); });
  }

  // ================================================================ escribir en una carpeta
  function Cancelado() {}
  async function carpetaDe(raiz, ruta, crear) {
    var partes = ruta.split('/').slice(0, -1), d = raiz;
    for (var i = 0; i < partes.length; i++) d = await d.getDirectoryHandle(partes[i], { create: !!crear });
    return d;
  }
  var hoja = function (ruta) { return ruta.split('/').pop(); };
  async function abrir(raiz, ruta) {
    try { return await (await (await carpetaDe(raiz, ruta)).getFileHandle(hoja(ruta))).getFile(); } catch (e) { if (e.name === 'NotFoundError' || e.name === 'TypeMismatchError') return null; throw e; }
  }
  /** El navegador no deja usar ese nombre: lo dice con un TypeError, exista o no el archivo. */
  async function rechaza(raiz, ruta) {
    var partes = ruta.split('/');
    for (var i = 0; i < partes.length; i++) {
      try { await raiz.getFileHandle(partes[i]); } catch (e) { if (e.name === 'TypeError') return true; }
    }
    return false;
  }
  async function sha(archivo, sigue) {
    var h = new window.Sha256PorPartes(), MB = 1048576;
    for (var i = 0; i < archivo.size; i += MB) { sigue(); h.sumar(new Uint8Array(await archivo.slice(i, i + MB).arrayBuffer())); }
    return h.terminar();
  }
  /** Rutas de los archivos que hay en las carpetas propias. */
  async function listar(d, antes, v) {
    for await (var e of d.values()) {
      if (e.kind === 'directory') { if (antes || PROPIAS.indexOf(e.name) >= 0) await listar(e, antes + e.name + '/', v); }
      else if (antes) v.push(antes + e.name);
    }
    return v;
  }
  /** Borra las carpetas sin nada a la vista. Si queda algo que el navegador no muestra (un .ini), se va con ella: era de
      LabSetup y, si todavia hace falta, el motor lo pone de nuevo. */
  async function limpiarVacias(d, arriba) {
    var quedan = 0, hijas = [];
    for await (var e of d.values()) { quedan++; if (e.kind === 'directory') hijas.push(e); }
    for (var i = 0; i < hijas.length; i++) {
      if (arriba && PROPIAS.indexOf(hijas[i].name) < 0) continue;
      if (await limpiarVacias(hijas[i]) && !arriba) { await d.removeEntry(hijas[i].name, { recursive: true }); quedan--; }
    }
    return quedan === 0;
  }
  /** La carpeta LabSetup dentro de lo elegido (o lo elegido, si ya es esa). null = todavia no existe. */
  async function destino(elegida, crear) {
    if (elegida.name === CARPETA) return elegida;
    try { return await elegida.getDirectoryHandle(CARPETA, { create: !!crear }); } catch (e) { if (e.name === 'NotFoundError') return null; throw e; }
  }
  /** Que tiene ahora: sus salas y cuantos reportes faltan por subir. */
  async function mirar(base) {
    var r = { salas: [], pendientes: 0 };
    var hijos = async function (ruta, con) { try { for await (var e of (await carpetaDe(base, ruta + '/x')).values()) con(e); } catch (x) { /* no existe */ } };
    await hijos('salas', function (e) { if (e.kind === 'directory') r.salas.push(e.name.replace(/^Sala/, '')); });
    await hijos('logs/reportes', function (e) { if (e.kind === 'file' && /\.json$/i.test(e.name)) r.pendientes++; });
    r.salas.sort();
    return r;
  }
  /** Lo que el navegador no deja o el pendrive no puede, dicho para la persona. */
  function explicar(e, ruta) {
    var n = hoja(ruta);
    if (e.name === 'QuotaExceededError' || /space|quota/i.test(e.message)) return 'No cabe en el pendrive. Libera espacio y prepáralo de nuevo: sigue con lo que falte.';
    if (e.name === 'NotAllowedError' || e.name === 'SecurityError' || e.name === 'AbortError' || e.name === 'TypeError') return 'El navegador no dejó escribir ' + n + '. Usa Descargar .zip.';
    if (e.name === 'NotFoundError' || e.name === 'InvalidStateError' || e.name === 'NoModificationAllowedError') return 'No se pudo escribir ' + n + '. Revisa que el pendrive siga conectado y que nadie lo esté usando.';
    return 'No se pudo escribir ' + n + '. ' + e.message;
  }

  /** Deja `base` igual al plan. avance(hecho, total, texto). Devuelve cuantos se copiaron y cuantos ya estaban. */
  async function escribir(base, plan, avance, sigue) {
    var r = { copiados: 0, iguales: 0, quitados: 0 }, va = 0, indice = {}, nuevo = {};
    try { var f = await abrir(base, INDICE); if (f) indice = JSON.parse(await f.text()); } catch (e) { indice = {}; }
    // Primero se quita lo que ya no va: libera espacio
    var rutas = {};
    plan.archivos.forEach(function (a) { rutas[a.ruta.toLowerCase()] = true; });
    rutas[INDICE] = true;
    var aparte = [];
    for (var k = 0; k < plan.archivos.length; k++) if (await rechaza(base, plan.archivos[k].ruta)) aparte.push(k);
    if (aparte.length) rutas[APARTE] = rutas[PUESTOS] = true;
    var hay = await listar(base, '', []);
    for (var i = 0; i < hay.length; i++) {
      if (rutas[hay[i].toLowerCase()]) continue;
      await (await carpetaDe(base, hay[i])).removeEntry(hoja(hay[i]));
      r.quitados++;
    }
    await limpiarVacias(base, true);
    var guardarIndice = async function () {
      var h = await (await carpetaDe(base, INDICE, true)).getFileHandle(hoja(INDICE), { create: true }), w = await h.createWritable();
      await w.write(JSON.stringify(nuevo));
      await w.close();
    };
    /** Los que el navegador no deja escribir, juntos en un .zip. */
    var alAparte = async function () {
      var suyos = aparte.map(function (n) { return plan.archivos[n]; }), pesan = suyos.reduce(function (s, a) { return s + a.bytes; }, 0);
      var de = suyos.map(function (a) { return a.ruta + ' ' + a.sha256; }).join('\n'), i0 = indice[APARTE];
      avance(va, plan.bytes, 'Copiando los últimos archivos');
      try {
        var x = await abrir(base, APARTE);
        if (x && i0 && i0.de === de && await sha(x, sigue) === i0.sha256) {
          r.iguales += suyos.length;
          nuevo[APARTE] = i0;
          return;
        }
        var suma = await copiar(base, APARTE, '/configurar/pendrive/' + plan.id + '/aparte', null, function (b) { avance(va + Math.min(b, pesan), plan.bytes, 'Copiando los últimos archivos'); }, sigue, aparte);
        x = await abrir(base, APARTE);
        if (!x || await sha(x, sigue) !== suma) throw new Error('Quedó distinto después de copiarlo: el pendrive puede estar dañado.');
        r.copiados += suyos.length;
        nuevo[APARTE] = { sha256: suma, de: de };
      } catch (e) {
        if (e instanceof Cancelado) throw e;
        throw e.dicho ? e : new Error(explicar(e, APARTE));
      }
    };
    try {
      for (var n = 0; n < plan.archivos.length; n++) {
        var a = plan.archivos[n], antes = va;
        sigue();
        if (aparte.indexOf(n) >= 0) continue;
        avance(va, plan.bytes, 'Revisando ' + hoja(a.ruta));
        try {
          var x = await abrir(base, a.ruta), i0 = indice[a.ruta];
          if (x && x.size === a.bytes && (i0 && i0.sha256 === a.sha256 && i0.fecha === x.lastModified || await sha(x, sigue) === a.sha256)) {
            r.iguales++;
          } else {
            await copiar(base, a.ruta, '/configurar/pendrive/' + plan.id + '/' + n, a.bytes, function (b) { avance(antes + b, plan.bytes, 'Copiando ' + hoja(a.ruta)); }, sigue);
            avance(antes + a.bytes, plan.bytes, 'Comprobando ' + hoja(a.ruta));
            x = await abrir(base, a.ruta);
            if (!x || await sha(x, sigue) !== a.sha256) throw new Error('Quedó distinto después de copiarlo: el pendrive puede estar dañado.');
            r.copiados++;
          }
          nuevo[a.ruta] = { sha256: a.sha256, fecha: x.lastModified };
        } catch (e) {
          if (e instanceof Cancelado) throw e;
          throw e.dicho ? e : new Error(explicar(e, a.ruta));
        }
        va = antes + a.bytes;
      }
      if (aparte.length) await alAparte();
    } finally {
      try { await guardarIndice(); } catch (e) { /* solo sirve para ir mas rapido la proxima vez */ }
    }
    avance(plan.bytes, plan.bytes, 'Listo');
    return r;
  }
  var esperar = function (s) { return new Promise(function (b) { setTimeout(b, s * 1000); }); };
  function dicho(m) { var e = new Error(m); e.dicho = true; return e; }
  /** Segundos sin recibir nada para darla por cortada: a veces la conexion queda muda y no avisa. */
  var MUDA = 30;
  /** Baja `url` y lo escribe en `ruta`. Si se corta internet, lo intenta de nuevo. bytes: null = no se sabe cuanto pesa.
      cuales: si viene, se piden esas piezas juntas. Devuelve el SHA-256 de lo que bajo. */
  async function copiar(base, ruta, url, bytes, van, sigue, cuales) {
    var dir = await carpetaDe(base, ruta, true), h = await dir.getFileHandle(hoja(ruta), { create: true });
    var llego, opciones = cuales && { method: 'POST', headers: { 'HX-Request': 'true', 'Content-Type': 'application/json' }, body: JSON.stringify(cuales) };
    for (var intento = 1; ; intento++) {
      var w = await h.createWritable(), corte = null, suma = new window.Sha256PorPartes(), freno = new AbortController();
      llego = Date.now();
      // Tambien suelta la espera si se cancela
      var vigia = setInterval(function (freno) {
        try { sigue(); if (Date.now() - llego > MUDA * 1000) freno.abort(); } catch (e) { freno.abort(); }
      }, 500, freno);
      try {
        var r = null;
        try { r = await fetch(url, Object.assign({ signal: freno.signal }, opciones)); } catch (e) { corte = e; }
        if (r && r.status === 404) throw dicho('La preparación venció. Prepáralo de nuevo: sigue con lo que falte.');
        if (r && (r.redirected || !r.ok)) corte = r;
        if (r && !corte) {
          var lector = r.body.getReader(), total = 0;
          for (;;) {
            sigue();
            var p;
            try { p = await lector.read(); } catch (e) { corte = e; break; }
            if (p.done) break;
            llego = Infinity; // un pendrive lento no es una conexion cortada
            await w.write(p.value);
            llego = Date.now();
            if (bytes === null) suma.sumar(p.value);
            total += p.value.length;
            van(total);
          }
          if (!corte && bytes !== null && total !== bytes) corte = true;
        }
        if (!corte) { await w.close(); return suma.terminar(); }
        await w.abort();
      } catch (e) {
        try { await w.abort(); } catch (x) { /* ya estaba cerrado */ }
        throw e;
      } finally { clearInterval(vigia); }
      if (intento === 6) throw dicho('Se cortó la conexión con el dashboard. Prepáralo de nuevo: sigue con lo que falte.');
      sigue();
      await esperar(Math.pow(2, intento));
    }
  }
  window.Pendrive = { escribir: escribir, destino: destino, mirar: mirar, Cancelado: Cancelado };

  // ================================================================ pagina
  var f = $('pendrive');
  if (!f) return;
  var directo = 'showDirectoryPicker' in window, ocupado = false, cancelar = false, turno = 0;
  var elegidas = function () { return Array.prototype.slice.call(f.querySelectorAll('[name=sala]:checked')).map(function (c) { return c.value; }); };
  function decir(caja, texto) { caja.hidden = !texto; caja.textContent = texto || ''; }
  function botones(si) { $('escribir').disabled = $('bajar-zip').disabled = !si; }
  $('escribir').hidden = !directo;
  $('bajar-zip').classList.toggle('pri', !directo);
  $('sin-directo').hidden = directo;

  function pesar() {
    var ids = elegidas(), mio = ++turno;
    $('listo-p').hidden = true;
    decir($('problema-p'), '');
    decir($('nota-p'), '');
    if (!ids.length) { $('pesa').textContent = 'Elige al menos una sala.'; botones(false); return; }
    pedir('/configurar/pendrive/calcular', { salas: ids }).then(function (r) {
      if (mio !== turno || ocupado) return;
      $('pesa').textContent = 'Pesa ' + r.tamano + '.';
      decir($('nota-p'), r.grande ? 'Lleva un archivo de más de 4 GB: el pendrive tiene que estar en formato exFAT, no FAT32.' : '');
      botones(true);
    }).catch(function (e) { if (mio === turno) { botones(false); decir($('problema-p'), e.message); } });
  }
  f.addEventListener('change', pesar);
  f.addEventListener('submit', function (e) { e.preventDefault(); });
  pesar();

  function trabajar(si) {
    ocupado = si;
    cancelar = false;
    botones(!si);
    $('avance-p').hidden = !si;
    Array.prototype.forEach.call(f.querySelectorAll('[name=sala]'), function (c) { if (si) { c.dataset.antes = c.disabled; c.disabled = true; } else c.disabled = c.dataset.antes === 'true'; });
    if (si) { decir($('problema-p'), ''); $('listo-p').hidden = true; avance(0, 0, 'Preparando…'); }
  }
  function avance(b, total, texto) {
    var p = $('avance-p').querySelector('progress');
    if (total) { p.max = total; p.value = b; } else p.removeAttribute('value');
    $('avance-p').querySelector('span').textContent = (total ? Math.floor(b * 100 / total) + ' % de ' + tamano(total) + '. ' : '') + texto;
  }
  $('avance-p').querySelector('button').onclick = function () { cancelar = true; avance(0, 0, 'Cancelando…'); };
  window.addEventListener('beforeunload', function (e) { if (ocupado) e.preventDefault(); });
  function listo(titulo, pasos) {
    var c = $('listo-p'), t = document.createElement('div'), ol = document.createElement('ol');
    c.textContent = '';
    t.className = 'av';
    t.append(titulo);
    ol.className = 'lista';
    pasos.forEach(function (p) { var li = document.createElement('li'); li.textContent = p; ol.append(li); });
    c.append(t, ol);
    c.hidden = false;
  }

  $('bajar-zip').onclick = function () {
    var ids = elegidas();
    trabajar(true);
    pedir('/configurar/pendrive/preparar', { salas: ids }).then(function (p) {
      var a = document.createElement('a');
      a.href = '/configurar/pendrive/' + p.id + '/zip';
      a.download = '';
      a.click();
      listo('Se está descargando el .zip.', [
        'Cuando termine, descomprímelo en la raíz del pendrive: tiene que quedar la carpeta LabSetup.',
        'Si ya había una, sube antes sus registros en Subir registros y bórrala: así no quedan salas ni programas antiguos.',
        'Borra el .zip de este equipo: lleva las contraseñas de esas salas.',
        'En cada PC de la sala, abre INICIAR.bat.']);
    }).catch(function (e) { decir($('problema-p'), e.message); }).then(function () { trabajar(false); });
  };

  $('escribir').onclick = async function () {
    var ids = elegidas(), elegida;
    try {
      elegida = await window.showDirectoryPicker({ id: 'pendrive', mode: 'readwrite' });
    } catch (e) {
      if (e.name !== 'AbortError') decir($('problema-p'), 'El navegador no dejó usar esa carpeta. Elige la raíz del pendrive o usa Descargar .zip.');
      return;
    }
    var seguir = function () { alPendrive(elegida, ids); };
    try {
      var base = await destino(elegida), hay = base && await mirar(base);
      window.confirmar({
        pregunta: '¿Escribir en ' + (elegida.name && elegida.name !== '\\' ? '«' + elegida.name + '»' : 'el pendrive') + '?',
        detalle: hay && hay.salas.join() === ids.slice().sort().join() ? 'Ya tiene LabSetup con ' + (ids.length === 1 ? 'esa sala' : 'esas salas') + ': se pondrá al día.' : hay && hay.salas.length ? 'Ya tiene LabSetup con ' + (hay.salas.length === 1 ? 'la sala ' : 'las salas ') + hay.salas.join(', ') + '. Quedará solo con ' + (ids.length === 1 ? 'la sala ' : 'las salas ') + ids.join(', ') + '.' : 'Se creará la carpeta LabSetup con ' + (ids.length === 1 ? 'la sala ' : 'las salas ') + ids.join(', ') + '.',
        nota: 'Los registros (logs) y todo lo demás que haya en el pendrive no se tocan.' + (hay && hay.pendientes ? ' Tiene ' + (hay.pendientes === 1 ? '1 reporte' : hay.pendientes + ' reportes') + ' sin enviar: después sube su carpeta logs en Subir registros.' : ''),
        boton: 'Escribir', clase: 'pri'
      }, seguir);
    } catch (e) { decir($('problema-p'), explicar(e, elegida.name || 'el pendrive')); }
  };
  async function alPendrive(elegida, ids) {
    trabajar(true);
    try {
      var p = await pedir('/configurar/pendrive/preparar', { salas: ids });
      var r = await escribir(await destino(elegida, true), p, avance, function () { if (cancelar) throw new Cancelado(); });
      listo('Pendrive listo: ' + (r.copiados === 1 ? '1 archivo copiado y comprobado' : r.copiados + ' archivos copiados y comprobados') + (r.iguales ? ', ' + r.iguales + ' ya estaban' : '') + '.', [
        'Expulsa el pendrive antes de sacarlo.', 'En cada PC de la sala, abre INICIAR.bat.']);
    } catch (e) {
      decir($('problema-p'), e instanceof Cancelado ? 'Cancelado. El pendrive quedó a medias: prepáralo de nuevo antes de usarlo.' : e.message);
    }
    trabajar(false);
  }
})();
