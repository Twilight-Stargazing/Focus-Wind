@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"
echo === Focus Wind (Tauri/Rust): build release + bo cai ===

where cargo >nul 2>nul || (echo Can cai Rust/Cargo truoc: https://rustup.rs & pause & exit /b 1)

REM ---- Version lay tu file VERSION (nguon duy nhat) ----
set "APPVER="
set /p APPVER=<VERSION
if not defined APPVER set "APPVER=2.0.2"
echo Phien ban: !APPVER!
REM Dong bo VERSION -> Cargo.toml + tauri.conf.json
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\sync-version.ps1" >nul || (echo Dong bo version that bai & goto :err)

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

echo Dung trinh bien dich: "!ISCC!"
"!ISCC!" /DAppVersion=!APPVER! "installer.iss" || goto :err

echo.
echo === HOAN TAT ===
echo Exe:    dist\FocusWind\FocusWind.exe
echo Bo cai: dist\FocusWind-Setup.exe

REM ---- Tu ghi latest.json: version + url + sha256 (giu nguyen notes) ----
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\write-latest.ps1" -Version "!APPVER!" || goto :err

echo.
echo BUOC TIEP: tao Release v!APPVER! tren GitHub kem dist\FocusWind-Setup.exe, ROI MOI commit + push latest.json.
if "%~1"=="--nopause" exit /b 0
pause
exit /b 0

:err
echo Build loi, xem thong bao phia tren.
if "%~1"=="--nopause" exit /b 1
pause
exit /b 1
