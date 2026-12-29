Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!define MUI_ICON "../assets/brand/StitchDesign.ico"
!define MUI_UNICON "../assets/brand/StitchDesign.ico"
Name "Stitch Design 試繡版"
OutFile "../dist/${VERSION}/Stitch-Design-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Stitch Design"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StitchDesign"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "../LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "TradChinese"

Section "Stitch Design"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "../dist/${VERSION}/windows/stitch-design.exe"
  File "../README.md"
  File "../LICENSE"
  SetOutPath "$INSTDIR\licenses"
  File "../licenses/LICENSE"
  File "../licenses/NOTICE"
  File "../licenses/OFL.txt"
  File "../licenses/THIRD-PARTY-NOTICES.md"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Stitch Design.lnk" "$INSTDIR\stitch-design.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Stitch Design 試繡版"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\stitch-design.exe"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\Stitch Design.lnk"
  Delete "$INSTDIR\stitch-design.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\licenses\LICENSE"
  Delete "$INSTDIR\licenses\NOTICE"
  Delete "$INSTDIR\licenses\OFL.txt"
  Delete "$INSTDIR\licenses\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
