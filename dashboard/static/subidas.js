// Sube archivos grandes por partes de 16 MB. Si se corta, sigue donde quedo; al final compara el sha256.
// Uso: Subidas.agregar(archivo, ruta) devuelve una promesa que falla con el mensaje para la persona. Cada cambio se
// avisa ademas con el evento "subida" (detail = la subida).
(function () {
  'use strict';
  // ---------------------------------------------------------------- sha256 por partes (crypto.subtle no lo permite)
  var K = new Int32Array(64);
  (function () {
    var n = 0, x = 2;
    for (; n < 64; x++) {
      var primo = true;
      for (var i = 2; i * i <= x; i++) if (x % i === 0) { primo = false; break; }
      if (primo) K[n++] = (Math.cbrt(x) % 1) * 4294967296 | 0;
    }
  })();
  function Sha256() {
    this.h = new Int32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
    this.w = new Int32Array(64);
    this.resto = new Uint8Array(64);
    this.usados = 0;
    this.total = 0;
  }
  Sha256.prototype.bloques = function (b, desde, hasta) {
    var w = this.w, h = this.h;
    for (; desde < hasta; desde += 64) {
      for (var i = 0; i < 16; i++) { var p = desde + i * 4; w[i] = b[p] << 24 | b[p + 1] << 16 | b[p + 2] << 8 | b[p + 3]; }
      for (i = 16; i < 64; i++) {
        var a = w[i - 15], c = w[i - 2];
        w[i] = (w[i - 16] + w[i - 7] + ((a >>> 7 | a << 25) ^ (a >>> 18 | a << 14) ^ a >>> 3) + ((c >>> 17 | c << 15) ^ (c >>> 19 | c << 13) ^ c >>> 10)) | 0;
      }
      var A = h[0], B = h[1], C = h[2], D = h[3], E = h[4], F = h[5], G = h[6], H = h[7];
      for (i = 0; i < 64; i++) {
        var t1 = (H + ((E >>> 6 | E << 26) ^ (E >>> 11 | E << 21) ^ (E >>> 25 | E << 7)) + (E & F ^ ~E & G) + K[i] + w[i]) | 0;
        var t2 = (((A >>> 2 | A << 30) ^ (A >>> 13 | A << 19) ^ (A >>> 22 | A << 10)) + (A & B ^ A & C ^ B & C)) | 0;
        H = G; G = F; F = E; E = D + t1 | 0; D = C; C = B; B = A; A = t1 + t2 | 0;
      }
      h[0] += A; h[1] += B; h[2] += C; h[3] += D; h[4] += E; h[5] += F; h[6] += G; h[7] += H;
    }
  };
  Sha256.prototype.sumar = function (b) {
    this.total += b.length;
    var i = 0;
    if (this.usados) {
      i = Math.min(64 - this.usados, b.length);
      this.resto.set(b.subarray(0, i), this.usados);
      this.usados += i;
      if (this.usados < 64) return;
      this.bloques(this.resto, 0, 64);
    }
    var hasta = i + Math.floor((b.length - i) / 64) * 64;
    this.bloques(b, i, hasta);
    this.resto.set(b.subarray(hasta));
    this.usados = b.length - hasta;
  };
  Sha256.prototype.terminar = function () {
    var largo = this.total, fin = new Uint8Array(this.usados < 56 ? 64 : 128), v = new DataView(fin.buffer);
    fin.set(this.resto.subarray(0, this.usados));
    fin[this.usados] = 0x80;
    v.setUint32(fin.length - 8, Math.floor(largo / 536870912));
    v.setUint32(fin.length - 4, largo * 8 >>> 0);
    this.bloques(fin, 0, fin.length);
    return Array.prototype.map.call(this.h, function (x) { return (x >>> 0).toString(16).padStart(8, '0'); }).join('');
  };

  // ---------------------------------------------------------------- pedidos
  var esperar = function (s) { return new Promise(function (r) { setTimeout(r, s * 1000); }); };
  /** Un pedido. Falla con {grave, mensaje}: grave = no sirve insistir. */
  function pedir(sub, metodo, url, cuerpo, avance) {
    return new Promise(function (bien, mal) {
      var x = new XMLHttpRequest();
      sub.pedido = x;
      x.open(metodo, url);
      x.setRequestHeader('HX-Request', 'true');
      if (!(cuerpo instanceof Blob)) { x.setRequestHeader('Content-Type', 'application/json'); cuerpo = cuerpo && JSON.stringify(cuerpo); }
      else x.setRequestHeader('Content-Type', 'application/octet-stream');
      if (avance) x.upload.onprogress = function (e) { avance(e.loaded); };
      x.onload = function () {
        var r = null;
        try { r = JSON.parse(x.responseText); } catch (e) { /* no era del dashboard */ }
        if (x.status === 200 && r) return bien(r);
        if (x.status === 200) return mal({ grave: true, mensaje: 'Tu sesión venció. Recarga la página y elige el mismo archivo: sigue donde quedó.' });
        mal({ grave: x.status >= 400 && x.status < 500 && [404, 408, 409, 429].indexOf(x.status) < 0 || x.status === 507 || x.status === 503 && !!r, mensaje: r && r.error || '', estado: x.status });
      };
      x.onerror = x.onabort = function () { mal({ grave: false, mensaje: '' }); };
      x.send(cuerpo);
    });
  }

  // ---------------------------------------------------------------- cola: de a uno
  var todas = {}, cola = [], ocupado = false;
  function avisar(s, estado, mensaje) {
    if (s.estado === 'cancelada') return;
    if (estado) { s.estado = estado; s.mensaje = mensaje || ''; }
    document.dispatchEvent(new CustomEvent('subida', { detail: s }));
  }
  var CANCELADA = {};
  function sigue(s) { if (s.estado === 'cancelada') throw CANCELADA; }

  /** Repite `f` hasta que resulte, salvo que no sirva insistir. Antes de cada nuevo intento corre `antes`. */
  async function insistir(s, f, antes) {
    for (var fallos = 0; ; fallos++) {
      sigue(s);
      try {
        if (fallos && antes) await antes();
        return await f();
      } catch (e) {
        sigue(s);
        if (e.grave !== false) throw e;
        if (fallos > 0) avisar(s, 'cortada', 'Se cortó la conexión. Sigue sola apenas vuelva.');
        await esperar(Math.min(15, Math.pow(2, fallos)));
      }
    }
  }

  async function leer(s, desde, hasta) {
    try {
      return new Uint8Array(await s.archivo.slice(desde, hasta).arrayBuffer());
    } catch (e) {
      throw { grave: true, mensaje: 'No se pudo leer el archivo. Elígelo de nuevo.' };
    }
  }

  async function subir(s) {
    var MB = 1048576, h = new Sha256(), sumados = 0, inicio;
    var iniciar = async function () {
      inicio = await pedir(s, 'POST', '/subidas', { ruta: s.ruta, bytes: s.total, huella: String(s.archivo.lastModified) });
      s.id = inicio.id;
    };
    avisar(s, 'revisando');
    await insistir(s, iniciar);
    if (inicio.lista) { s.enviados = s.total; return; } // ya estaba guardado
    var trozos = Math.ceil(s.total / inicio.trozo), partio = 0, base = 0;
    for (var n = 0; n < trozos; ) {
      var desde = n * inicio.trozo, hasta = Math.min(s.total, desde + inicio.trozo);
      for (; sumados < hasta; sumados = Math.min(hasta, sumados + MB)) {
        sigue(s);
        h.sumar(await leer(s, sumados, Math.min(hasta, sumados + MB)));
      }
      if (n >= inicio.recibidos) {
        if (!partio) { partio = Date.now(); base = desde; }
        var medir = function (b) {
          s.enviados = Math.min(hasta, desde + b);
          var seg = (Date.now() - partio) / 1000;
          s.quedan = seg > 4 ? (s.total - s.enviados) / ((s.enviados - base) / seg) : 0;
          avisar(s, 'subiendo');
        };
        medir(0);
        var r = await insistir(s, function () {
          if (n < inicio.recibidos || n > inicio.recibidos) return inicio; // cambio mientras no habia conexion
          return pedir(s, 'PUT', '/subidas/' + s.id + '/' + n, s.archivo.slice(desde, hasta), medir);
        }, iniciar);
        inicio.recibidos = r.recibidos;
        n = Math.min(n + 1, r.recibidos);
      } else {
        s.enviados = hasta;
        avisar(s, 'revisando');
        n++;
      }
    }
    s.enviados = s.total;
    avisar(s, 'comprobando');
    var sha = h.terminar();
    await insistir(s, function () {
      return pedir(s, 'POST', '/subidas/' + s.id + '/terminar', { sha256: sha }).catch(function (e) { if (e.estado === 404) e.grave = true; throw e; });
    });
  }

  async function atender() {
    if (ocupado) return;
    ocupado = true;
    while (cola.length) {
      var s = cola.shift();
      if (s.estado === 'cancelada') continue;
      try {
        await subir(s);
        avisar(s, 'lista');
        s.bien();
      } catch (e) {
        if (e !== CANCELADA) avisar(s, 'mal', e.mensaje || 'No se pudo subir. Intenta de nuevo.');
        s.mal(s.mensaje);
      }
    }
    ocupado = false;
  }

  window.Sha256PorPartes = Sha256;
  window.Subidas = {
    agregar: function (archivo, ruta) {
      this.cancelar(ruta);
      var s = todas[ruta] = { archivo: archivo, ruta: ruta, total: archivo.size, enviados: 0, quedan: 0, estado: '', mensaje: '', id: '' };
      s.promesa = new Promise(function (bien, mal) { s.bien = bien; s.mal = mal; });
      s.promesa.catch(function () { /* quien no la use, igual ve el mensaje */ });
      avisar(s, 'espera');
      cola.push(s);
      atender();
      return s.promesa;
    },
    /** Deja de subir. Con `botar`, tambien borra lo que ya estaba en el servidor. */
    cancelar: function (ruta, botar) {
      var s = todas[ruta];
      if (!s) return Promise.resolve();
      var activa = this.activa(s);
      s.estado = 'cancelada';
      delete todas[ruta];
      if (activa && s.pedido) s.pedido.abort();
      s.mal('');
      return botar && s.id ? fetch('/subidas/' + s.id, { method: 'DELETE', headers: { 'HX-Request': 'true' } }).catch(function () {}) : Promise.resolve();
    },
    activa: function (s) { return ['lista', 'mal', 'cancelada'].indexOf(s.estado) < 0; },
    todas: function () { return Object.keys(todas).map(function (r) { return todas[r]; }); },
    tamano: function (b) {
      var MB = 1048576;
      return b >= 1024 * MB ? (b / 1024 / MB).toFixed(1).replace('.', ',') + ' GB' : b >= MB ? (b / MB).toFixed(1).replace('.', ',') + ' MB' : Math.ceil(b / 1024) + ' KB';
    },
    /** Muestra una subida en su caja (.sube): barra, texto y boton. Sin subida, la esconde. */
    pintar: function (caja, s) {
      caja.hidden = !s;
      if (!s) return;
      var b = caja.querySelector('progress');
      caja.classList.toggle('t-error', s.estado === 'mal');
      caja.querySelector('span').textContent = this.texto(s);
      b.hidden = s.estado === 'mal';
      b.max = s.total || 1;
      b.value = s.enviados;
      caja.querySelector('button').textContent = s.estado === 'mal' ? 'Cerrar' : 'Cancelar';
    },
    /** Que decir de una subida. */
    texto: function (s) {
      var p = s.total ? Math.floor(s.enviados * 100 / s.total) : 100, q = s.quedan;
      switch (s.estado) {
        case 'espera': return 'En espera';
        case 'revisando': return s.enviados ? 'Buscando dónde quedó, ' + p + ' %' : 'Preparando…';
        case 'subiendo': return p + ' % de ' + this.tamano(s.total) + (q > 90 ? ', quedan ' + Math.round(q / 60) + ' min' : q > 5 ? ', quedan unos ' + Math.ceil(q / 10) * 10 + ' s' : '');
        case 'comprobando': return 'Comprobando que llegó igual…';
        case 'lista': return 'Listo';
        default: return s.mensaje;
      }
    }
  };
  window.addEventListener('beforeunload', function (e) {
    if (window.Subidas.todas().some(window.Subidas.activa)) e.preventDefault();
  });
})();
