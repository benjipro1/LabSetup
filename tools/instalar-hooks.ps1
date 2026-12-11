# Activa los hooks del repositorio (.githooks\pre-commit -> verificar-publico.ps1). Ejecutar una vez tras clonar.
$raiz = Split-Path $PSScriptRoot -Parent
git -C $raiz config core.hooksPath .githooks
if (-not (Test-Path (Join-Path $raiz 'tools\textos-prohibidos.txt'))) {
    Write-Host "Crea tools\textos-prohibidos.txt a partir de tools\textos-prohibidos.ejemplo.txt" -ForegroundColor Yellow
}
Write-Host "Hooks activados: cada commit se revisa con tools\verificar-publico.ps1" -ForegroundColor Green
