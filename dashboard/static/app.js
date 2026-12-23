// Modo claro u oscuro y menu del celular. Va en <head> sin defer: asi la pagina no parpadea al cargar.
(function () {
  var raiz = document.documentElement, CLAVE = 'labsetup-tema';
  function guardado() { try { return localStorage.getItem(CLAVE); } catch (e) { return null; } }
  var sistema = matchMedia('(prefers-color-scheme: dark)');
  function poner() { raiz.dataset.tema = guardado() || (sistema.matches ? 'oscuro' : 'claro'); }
  poner();
  sistema.addEventListener('change', poner);
  // Filtros que se envian al cambiar
  document.addEventListener('change', function (e) { if (e.target.matches('[data-enviar]')) e.target.form.submit(); });

  // Confirmar antes de algo delicado: hx-confirm es la pregunta; data-detalle, data-nota y data-boton, el resto
  document.addEventListener('htmx:confirm', function (e) {
    if (!e.detail.question) return;
    e.preventDefault();
    var de = e.detail.elt, d = document.createElement('dialog');
    var crear = function (tag, clase, texto) { var x = document.createElement(tag); if (clase) x.className = clase; x.textContent = texto || ''; return x; };
    d.className = 'confirmar';
    d.setAttribute('aria-label', e.detail.question);
    var botones = crear('div'), no = crear('button', 'btn', 'Cancelar'), si = crear('button', 'btn ' + (de.dataset.clase || 'rojo'), de.dataset.boton || 'Aceptar');
    no.type = si.type = 'button';
    botones.append(no, si);
    d.append(crear('h2', '', e.detail.question), crear('p', '', de.dataset.detalle));
    if (de.dataset.nota) d.append(crear('p', 'gris', de.dataset.nota));
    d.append(botones);
    no.onclick = function () { d.close(); };
    si.onclick = function () { d.close(); e.detail.issueRequest(true); };
    d.onclose = function () { d.remove(); };
    document.body.append(d);
    d.showModal();
  });

  document.addEventListener('click', function (e) {
    if (e.target.closest('#tema')) {
      try { localStorage.setItem(CLAVE, raiz.dataset.tema === 'oscuro' ? 'claro' : 'oscuro'); } catch (x) { /* sin almacenamiento */ }
      poner();
    }
    var menu = e.target.closest('#menu');
    if (menu) menu.setAttribute('aria-expanded', String(document.getElementById('nav').classList.toggle('abierto')));
  });
})();
