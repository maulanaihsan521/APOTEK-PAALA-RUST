@echo off
echo Menghapus shortcut Apotek Pahala ...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$desk = [Environment]::GetFolderPath('Desktop'); $menu = [Environment]::GetFolderPath('Programs'); Remove-Item (Join-Path $desk 'Apotek Pahala.lnk') -ErrorAction SilentlyContinue; Remove-Item (Join-Path $menu 'Apotek Pahala.lnk') -ErrorAction SilentlyContinue; Write-Host 'Shortcut dihapus. File aplikasi dan data tetap di folder ini.'"
pause
