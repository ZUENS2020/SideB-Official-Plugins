@echo off
setlocal EnableExtensions
if defined VCToolsInstallDir goto build
set "FINDER=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%FINDER%" goto missing
for /f "usebackq tokens=*" %%I in (`"%FINDER%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VCROOT=%%I"
if not defined VCROOT goto missing
call "%VCROOT%\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
:build
if not exist out mkdir out
if not exist target\release mkdir target\release
cl /nologo /std:c++17 /O2 /EHsc /MT /Fo:out\worker.obj /Fe:target\release\side-b-worker.exe sandbox\worker.cpp
exit /b %ERRORLEVEL%
:missing
echo Install the Visual C++ x64 build tools or use an x64 native tools prompt.
exit /b 1
