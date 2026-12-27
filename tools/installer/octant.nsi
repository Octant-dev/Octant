; Octant's Windows installer. Built by tools/installer/build.sh, which passes:
;   VERSION   the workspace's version, for example 1.0.0
;   EXE       octant.exe
;   NOTICES   the licenses of what is built into it
;   OUTPUT    the installer to write
;   ROOT      the repository
;
; It installs for the current user only, so it needs no administrator:
;   the program    %LOCALAPPDATA%\Programs\Octant
;   Start menu     Octant
;   opens          .octrec (a recording) and .octant (a workspace); .csv only
;                  offers Octant under "Open with", the default stays
; An installer over an older version replaces it. The uninstaller takes away
; what the installer put there and leaves recordings, workspaces and settings.
;
; Silent:  Octant-<version>-setup.exe /S [/D=C:\folder]     uninstall.exe /S
;
; Copyright (c) 2026 Arturo de los Rios.
; Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
RequestExecutionLevel user

!include MUI2.nsh
!include x64.nsh

!define NAME "Octant"
!define PUBLISHER "Arturo de los Rios"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Octant"
!define CLASSES "Software\Classes"

Name "${NAME}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Octant"
; An update goes where the last version is.
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
BrandingText "${NAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${NAME} installer"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ${PUBLISHER}"

!define MUI_ICON "${ROOT}\app\assets\app-icon\octant-app-icon.ico"
!define MUI_UNICON "${ROOT}\app\assets\app-icon\octant-app-icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\octant.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Octant"

!insertmacro MUI_PAGE_LICENSE "${ROOT}\target\installer\LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Stops while Octant runs: Windows does not let its program be replaced or
; deleted. A silent run ends with exit code 2 instead of asking.
!macro WAIT_UNTIL_CLOSED
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\octant.exe"
      ${Break}
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\octant.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${Break}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Octant is open. Close it, then try again." /SD IDCANCEL IDRETRY +3
    SetErrorLevel 2
    Quit
  ${Loop}
!macroend

; Tells Explorer that the kinds of file it knows have changed.
!macro REFRESH_EXPLORER
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; Makes files that end in EXTENSION open in Octant as KIND.
!macro OPENS EXTENSION KIND DESCRIPTION
  WriteRegStr HKCU "${CLASSES}\${KIND}" "" "${DESCRIPTION}"
  WriteRegStr HKCU "${CLASSES}\${KIND}\DefaultIcon" "" "$INSTDIR\octant.exe,0"
  ; After --, a name that starts with - is still a file.
  WriteRegStr HKCU "${CLASSES}\${KIND}\shell\open\command" "" '"$INSTDIR\octant.exe" -- "%1"'
  WriteRegStr HKCU "${CLASSES}\${EXTENSION}\OpenWithProgids" "${KIND}" ""
!macroend

; Takes that away, and the kind only when it is Octant's.
!macro NO_LONGER_OPENS EXTENSION KIND
  DeleteRegKey HKCU "${CLASSES}\${KIND}"
  DeleteRegValue HKCU "${CLASSES}\${EXTENSION}\OpenWithProgids" "${KIND}"
  ReadRegStr $0 HKCU "${CLASSES}\${EXTENSION}" ""
  ${If} $0 == "${KIND}"
    DeleteRegValue HKCU "${CLASSES}\${EXTENSION}" ""
  ${EndIf}
  DeleteRegKey /ifempty HKCU "${CLASSES}\${EXTENSION}\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${CLASSES}\${EXTENSION}"
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Octant needs a 64-bit Windows." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
FunctionEnd

Section "Octant"
  !insertmacro WAIT_UNTIL_CLOSED
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "/oname=octant.exe" "${EXE}"
  File "${ROOT}\target\installer\LICENSE.txt"
  ; Up to 0.0.3 the license had another name.
  Delete "$INSTDIR\LICENSE.md"
  File "/oname=THIRD-PARTY-NOTICES.txt" "${NOTICES}"
  File "/oname=guide.html" "${GUIDE}"
  File "${ROOT}\target\installer\scene-format.html"
  SetOutPath "$INSTDIR\samples"
  File "${ROOT}\app\assets\samples\hop_test.csv"
  File "${ROOT}\app\assets\samples\motor_run_a.csv"
  File "${ROOT}\app\assets\samples\motor_run_b.csv"
  SetOutPath "$INSTDIR\samples\scenes"
  File "${ROOT}\target\samples\scenes\Kestrel flight.octant"
  File "${ROOT}\target\samples\scenes\Kestrel flight.octrec"
  File "${ROOT}\target\samples\scenes\kestrel.scene.toml"
  File "${ROOT}\target\samples\scenes\kestrel.glb"
  File "${ROOT}\target\samples\scenes\Petrel flight.octant"
  File "${ROOT}\target\samples\scenes\Petrel flight.octrec"
  File "${ROOT}\target\samples\scenes\petrel.scene.toml"
  File "${ROOT}\target\samples\scenes\petrel.glb"
  File "${ROOT}\target\samples\scenes\Magpie drive.octant"
  File "${ROOT}\target\samples\scenes\Magpie drive.octrec"
  File "${ROOT}\target\samples\scenes\magpie.scene.toml"
  File "${ROOT}\target\samples\scenes\magpie.glb"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Octant.lnk" "$INSTDIR\octant.exe"
  CreateShortcut "$SMPROGRAMS\Octant guide.lnk" "$INSTDIR\guide.html"
  CreateShortcut "$SMPROGRAMS\Octant samples.lnk" "$INSTDIR\samples"

  !insertmacro OPENS ".octrec" "Octant.Recording" "Octant recording"
  WriteRegStr HKCU "${CLASSES}\.octrec" "" "Octant.Recording"
  !insertmacro OPENS ".octant" "Octant.Workspace" "Octant workspace"
  WriteRegStr HKCU "${CLASSES}\.octant" "" "Octant.Workspace"
  !insertmacro OPENS ".csv" "Octant.Csv" "CSV recording"
  !insertmacro REFRESH_EXPLORER

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\octant.exe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

Section "Uninstall"
  !insertmacro WAIT_UNTIL_CLOSED
  ; Each file by name: the folder may hold the user's own files too.
  Delete "$INSTDIR\octant.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\guide.html"
  Delete "$INSTDIR\scene-format.html"
  Delete "$INSTDIR\samples\hop_test.csv"
  Delete "$INSTDIR\samples\motor_run_a.csv"
  Delete "$INSTDIR\samples\motor_run_b.csv"
  Delete "$INSTDIR\samples\scenes\Kestrel flight.octant"
  Delete "$INSTDIR\samples\scenes\Kestrel flight.octrec"
  Delete "$INSTDIR\samples\scenes\kestrel.scene.toml"
  Delete "$INSTDIR\samples\scenes\kestrel.glb"
  Delete "$INSTDIR\samples\scenes\Petrel flight.octant"
  Delete "$INSTDIR\samples\scenes\Petrel flight.octrec"
  Delete "$INSTDIR\samples\scenes\petrel.scene.toml"
  Delete "$INSTDIR\samples\scenes\petrel.glb"
  Delete "$INSTDIR\samples\scenes\Magpie drive.octant"
  Delete "$INSTDIR\samples\scenes\Magpie drive.octrec"
  Delete "$INSTDIR\samples\scenes\magpie.scene.toml"
  Delete "$INSTDIR\samples\scenes\magpie.glb"
  RMDir "$INSTDIR\samples\scenes"
  RMDir "$INSTDIR\samples"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Octant.lnk"
  Delete "$SMPROGRAMS\Octant guide.lnk"
  Delete "$SMPROGRAMS\Octant samples.lnk"

  !insertmacro NO_LONGER_OPENS ".octrec" "Octant.Recording"
  !insertmacro NO_LONGER_OPENS ".octant" "Octant.Workspace"
  !insertmacro NO_LONGER_OPENS ".csv" "Octant.Csv"
  !insertmacro REFRESH_EXPLORER
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
