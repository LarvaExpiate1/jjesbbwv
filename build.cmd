@echo off
setlocal
cd /d "%~dp0"
where cl.exe >nul 2>&1 || (echo Use an x64 Native Tools Command Prompt for Visual Studio 2022 or newer. & exit /b 1)
if not exist out mkdir out
cl /nologo /utf-8 /std:c11 /W4 /O2 /MT tests\test.c /Fo:out\test.obj /Fe:out\test.exe || exit /b 1
out\test.exe || exit /b 1
cl /nologo /utf-8 /std:c11 /W4 /O2 /MT tests\transport.c /Fo:out\transport.obj /Fe:out\transport.exe || exit /b 1
out\transport.exe || exit /b 1
cl /nologo /utf-8 /std:c11 /W4 /O2 /MT tests\icons.c /Fo:out\icons.obj /Fe:out\icons.exe || exit /b 1
out\icons.exe || exit /b 1
rc /nologo /fo out\pulse.res pulse.rc || exit /b 1
cl /nologo /utf-8 /std:c11 /W4 /O2 /MT src\pulse.c out\pulse.res /Fo:out\pulse.obj /Fe:out\Pulse.exe /link /SUBSYSTEM:WINDOWS /DYNAMICBASE /NXCOMPAT user32.lib gdi32.lib shell32.lib advapi32.lib setupapi.lib hid.lib dwmapi.lib || exit /b 1
echo Built out\Pulse.exe
