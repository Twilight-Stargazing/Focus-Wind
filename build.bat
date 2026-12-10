@echo off
setlocal
cd /d "%~dp0"
echo === Focus Wind (Tauri/Rust): build release + bo cai ===

where cargo >nul 2>nul || (echo Can cai Rust/Cargo truoc: https://rustup.rs & pause & exit /b 1)

set "APPVER="
for /f "tokens=3 delims== " %%V in ('findstr /r "^version *=" "src-tauri\Cargo.toml"') do if not defined APPVER set "APPVER=%%~V"
if not defined APPVER set "APPVER=2.0.1"
echo Phien ban: %APPVER%

pushd "src-tauri"
cargo build --release || (popd & goto :err)
popd

if not exist "dist\FocusWind\sounds" mkdir "dist\FocusWind\sounds"
copy /y "src-tauri\target\release\focus-wind.exe" "dist\FocusWind\FocusWind.exe" >nul || goto :err
copy /y "sounds\*.mp3" "dist\FocusWind\sounds\" >nul || goto :err

set "ISCC="
for /f "delims=" %%I in ('where iscc 2^>nul') do if not defined ISCC set "ISCC=%%I"
for %%P in (
  "D:\file\Inno Setup 7\ISCC.exe"
  "%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe"
  "%ProgramFiles%\Inno Setup 7\ISCC.exe"
  "%LocalAppData%\Programs\Inno Setup 7\ISCC.exe"
  "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
  "%ProgramFiles%\Inno Setup 6\ISCC.exe"
  "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"
) do if not defined ISCC if exist "%%~P" set "ISCC=%%~P"

if not defined ISCC (
  echo Chua co Inno Setup 6 hoac 7. Tai tai: https://jrsoftware.org/isdl.php
  echo Ban portable da tao tai: dist\FocusWind\FocusWind.exe
  if "%~1"=="--nopause" exit /b 0
  pause
  exit /b 0
)

echo Dung trinh bien dich: "%ISCC%"
"%ISCC%" /DAppVersion=%APPVER% "installer.iss" || goto :err

echo.
echo === HOAN TAT ===
echo Exe:    dist\FocusWind\FocusWind.exe
echo Bo cai: dist\FocusWind-Setup.exe
powershell -NoProfile -Command ^
  "$e=Get-Item 'dist\FocusWind\FocusWind.exe'; $s=Get-Item 'dist\FocusWind-Setup.exe'; $h=(Get-FileHash $s.FullName -Algorithm SHA256).Hash.ToLower(); Write-Host ('Size EXE:   {0:N2} MB' -f ($e.Length/1MB)); Write-Host ('Size Setup: {0:N2} MB' -f ($s.Length/1MB)); Write-Host ('SHA256:     ' + $h)"
if "%~1"=="--nopause" exit /b 0
pause
exit /b 0

:err
echo Build loi, xem thong bao phia tren.
if "%~1"=="--nopause" exit /b 1
pause
exit /b 1
