@echo off
cd /d "%~dp0"
echo === Focus Wind: build exe + bo cai ===

where python >nul 2>nul || (echo Can cai Python 3 truoc: https://www.python.org/downloads/ ^(tick "Add python.exe to PATH"^) & pause & exit /b 1)

python -m venv .venv || goto :err
call .venv\Scripts\activate.bat
python -m pip install -q --upgrade pip
pip install -q "pywebview>=5.3" pyinstaller winrt-runtime winrt-Windows.Media.Control winrt-Windows.Foundation winrt-Windows.Foundation.Collections winrt-Windows.Storage.Streams || goto :err

for /f "delims=" %%V in ('python -c "import version;print(version.APP_VERSION)"') do set "APPVER=%%V"
if not defined APPVER (echo Khong doc duoc APP_VERSION trong version.py & goto :err)
echo Phien ban: %APPVER%

rem Goi pyinstaller qua file .spec de giu cau hinh on dinh (khong bi ghi de)
pyinstaller --noconfirm --clean FocusWind.spec || goto :err

rem Tro shortcut Start Menu / Desktop / Khoi dong cung Windows ve ban vua build trong dist
start /wait "" "dist\FocusWind\FocusWind.exe" --shortcuts

rem --- Tim Inno Setup: uu tien ban 7, roi ban 6 ---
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
  echo Chua co Inno Setup 6 hoac 7. Tai ban mien phi: https://jrsoftware.org/isdl.php roi chay lai build.bat
  echo Exe da duoc tao tai dist\FocusWind\FocusWind.exe
  pause
  exit /b 0
)

echo Dung trinh bien dich: "%ISCC%"
"%ISCC%" /DAppVersion=%APPVER% installer.iss || goto :err

echo.
echo Xong! File exe: dist\FocusWind\FocusWind.exe   Bo cai: dist\FocusWind-Setup.exe

rem latest.json dang ghi dung so phien ban nay = ban nay da phat hanh truoc do:
rem khong ghi lai, vi sha256 se la cua ban build moi trong khi file tren Release van la ban cu.
set "CURVER="
for /f "delims=" %%V in ('python -c "import json;print(json.load(open('latest.json',encoding='utf-8'))['version'])" 2^>nul') do set "CURVER=%%V"
if /i "%CURVER%"=="%APPVER%" (
  echo CANH BAO: latest.json van dang ghi ban %APPVER% - ban nay da phat hanh roi.
  echo Khong ghi lai latest.json de tranh sha256 sai. Hay tang APP_VERSION trong version.py roi build lai.
  pause
  exit /b 0
)

rem Ghi latest.json: so phien ban + link tai truc tiep file cua Release + sha256 cua bo cai vua build
python -c "import hashlib,json,pathlib,sys;v=sys.argv[1];p=pathlib.Path('latest.json');d=json.loads(p.read_text(encoding='utf-8'));d['version']=v;d['url']='https://github.com/Twilight-Stargazing/Focus-Wind/releases/download/v'+v+'/FocusWind-Setup.exe';d['sha256']=hashlib.sha256(pathlib.Path('dist/FocusWind-Setup.exe').read_bytes()).hexdigest();p.write_text(json.dumps(d,ensure_ascii=False)+chr(10),encoding='utf-8');print(json.dumps(d,ensure_ascii=False))" %APPVER% || goto :err

echo.
echo latest.json da cap nhat cho ban %APPVER%.
echo BUOC TIEP: tao Release v%APPVER% tren GitHub kem FocusWind-Setup.exe, ROI MOI commit + push latest.json.
pause
exit /b 0

:err
echo Build loi, xem thong bao phia tren.
pause
exit /b 1