# Impede o RivaTuner (RTSS) de tratar o PrismHub como jogo (sem sobreposição de desempenho).
# Rode uma vez; ele pede permissão de administrador porque a pasta de perfis fica em Arquivos de Programas.
$rtss = "${env:ProgramFiles(x86)}\RivaTuner Statistics Server\Profiles"
if (-not (Test-Path $rtss)) { Write-Host "RivaTuner não encontrado."; exit 0 }
$id = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  Start-Process pwsh -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`"" -Wait
  exit
}
$perfil = "[Hooking]`r`nEnableHooking=0`r`n[OSD]`r`nEnableOSD=0`r`n[Framerate]`r`nLimit=0`r`n"
Set-Content -Path (Join-Path $rtss "PrismHub.exe") -Value $perfil -Encoding ASCII
Write-Host "Pronto: o PrismHub.exe agora tem um perfil sem overlay no RivaTuner. Reinicie o PrismHub."
