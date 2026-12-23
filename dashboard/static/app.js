// Modo claro u oscuro y menu del celular. Va en <head> sin defer: asi la pagina no parpadea al cargar.
(function () {
  var raiz = document.documentElement, CLAVE = 'labsetup-tema';
  function guardado() { try { return localStorage.getItem(CLAVE); } catch (e) { return null; } }
  var sistema = matchMedia('(prefers-color-scheme: dark)');
  function poner() { raiz.dataset.tema = guardado() || (sistema.matches ? 'oscuro' : 'claro'); }
  poner();
  sistema.addEventListener('change', poner);
  document.addEventListener('click', function (e) {
    if (e.target.closest('#tema')) {
      try { localStorage.setItem(CLAVE, raiz.dataset.tema === 'oscuro' ? 'claro' : 'oscuro'); } catch (x) { /* sin almacenamiento */ }
      poner();
    }
    var menu = e.target.closest('#menu');
    if (menu) menu.setAttribute('aria-expanded', String(document.getElementById('nav').classList.toggle('abierto')));
  });
})();
