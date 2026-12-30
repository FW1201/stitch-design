Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
; Windows File uses a native path to split the directory from the file mask.
; Native builds pass an absolute staged folder. Keep cross builds script-relative.
!ifndef STAGE
  !define STAGE "..\dist\${VERSION}\windows"
!endif
!define MUI_ICON "..\assets\brand\StitchDesign.ico"
!define MUI_UNICON "..\assets\brand\StitchDesign.ico"
Name "Stitch Design 試繡版"
OutFile "..\dist\${VERSION}\Stitch-Design-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Stitch Design"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StitchDesign"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "TradChinese"

Section "Stitch Design"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${STAGE}\stitch-design.exe"
  File "${STAGE}\README.md"
  File "${STAGE}\LICENSE"
  SetOutPath "$INSTDIR\licenses"
  File "${STAGE}\licenses\LICENSE"
  File "${STAGE}\licenses\NOTICE"
  File "${STAGE}\licenses\OFL.txt"
  File "${STAGE}\licenses\THIRD-PARTY-NOTICES.md"
  File "${STAGE}\licenses\DESKTOP-DEPENDENCIES.md"
  SetOutPath "$INSTDIR"
  ; Register Open With without changing the user's default application.
  WriteRegStr HKCU "Software\Classes\StitchDesign.Document" "" "Stitch Design"
  WriteRegStr HKCU "Software\Classes\StitchDesign.Document\DefaultIcon" "" '"$INSTDIR\stitch-design.exe",0'
  WriteRegStr HKCU "Software\Classes\StitchDesign.Document\shell\open\command" "" '"$INSTDIR\stitch-design.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.stitch\OpenWithProgids" "StitchDesign.Document" ""
  WriteRegStr HKCU "Software\Classes\.stitchtemplate\OpenWithProgids" "StitchDesign.Document" ""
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
  Delete "$INSTDIR\licenses\DESKTOP-DEPENDENCIES.md"
  DeleteRegValue HKCU "Software\Classes\.stitch\OpenWithProgids" "StitchDesign.Document"
  DeleteRegValue HKCU "Software\Classes\.stitchtemplate\OpenWithProgids" "StitchDesign.Document"
  DeleteRegKey HKCU "Software\Classes\StitchDesign.Document"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
