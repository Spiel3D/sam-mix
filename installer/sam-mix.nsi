Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!define NAME "Sam Mix"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SamMix"
Name "${NAME}"
OutFile "../dist/Sam Mix Installation.exe"
InstallDir "$LOCALAPPDATA\Programs\Sam Mix"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "Sam Mix ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductName" "${NAME}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation de Sam Mix"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Sam Mix"
!define MUI_ICON "../assets/icon.ico"
!define MUI_UNICON "../assets/icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "cote.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "bandeau.bmp"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\sam-mix.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Ouvrir Sam Mix"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Sam Mix demande un Windows 64 bits."
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Sam Mix demande Windows 10 ou 11."
    Abort
  ${EndIf}
FunctionEnd

; Sam Mix remplace Nova Mix : l'ancienne appli est fermée puis retirée. Ses réglages sont repris au premier lancement
; et ses touches Stream Deck restent en place (même identifiant de plugin).
Function RetireNova
  !define OLDKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NovaMix"
  ReadRegStr $0 HKCU "${OLDKEY}" "InstallLocation"
  StrCmp $0 "" fin
  IfFileExists "$0\nova-mix.exe" 0 cle
    DetailPrint "Remplacement de Nova Mix..."
    ExecWait '"$0\nova-mix.exe" --quit'
    ExecWait '"$0\nova-mix.exe" --no-autostart'
    Delete "$0\nova-mix.exe"
    Delete "$0\WebView2Loader.dll"
    Delete "$0\Licences.txt"
    Delete "$0\Desinstaller.exe"
    RMDir /r "$0\stream-deck"
    RMDir "$0"
  cle:
  Delete "$SMPROGRAMS\Nova Mix.lnk"
  Delete "$DESKTOP\Nova Mix.lnk"
  RMDir /r "$LOCALAPPDATA\Nova Mix\affichage"
  RMDir "$LOCALAPPDATA\Nova Mix"
  DeleteRegKey HKCU "${OLDKEY}"
  fin:
FunctionEnd

Section "Sam Mix" Main
  SectionIn RO
  ; Mise à jour : l'ancienne version se ferme proprement et rend leur sortie aux applis.
  IfFileExists "$INSTDIR\sam-mix.exe" 0 +3
    DetailPrint "Fermeture de Sam Mix..."
    ExecWait '"$INSTDIR\sam-mix.exe" --quit'
  Call RetireNova
  ; Cache de l'ancien affichage : remplacé par « affichage-leger », recréé seulement avec la carte graphique.
  RMDir /r "$LOCALAPPDATA\Sam Mix\affichage"
  SetOutPath "$INSTDIR"
  ClearErrors
  File "../dist/sam-mix.exe"
  IfErrors 0 +3
    MessageBox MB_ICONSTOP "Sam Mix est encore ouvert. Ferme-le (clic droit sur son icône près de l'horloge, Quitter) puis relance l'installation."
    Abort
  File "../dist/WebView2Loader.dll"
  File "../dist/Licences.txt"
  SetOutPath "$INSTDIR\stream-deck\fr.novamix.deck.sdPlugin"
  File /r "../deck/fr.novamix.deck.sdPlugin/*.*"
  File "../dist/sam-deck.exe"
  SetOutPath "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\Sam Mix.lnk" "$INSTDIR\sam-mix.exe"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Sam Mix"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\sam-mix.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section "Raccourci sur le Bureau"
  CreateShortcut "$DESKTOP\Sam Mix.lnk" "$INSTDIR\sam-mix.exe"
SectionEnd

Section "un.Sam Mix" UnMain
  SectionIn RO
  ExecWait '"$INSTDIR\sam-mix.exe" --quit'
  ExecWait '"$INSTDIR\sam-mix.exe" --no-autostart'
  Delete "$INSTDIR\sam-mix.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Licences.txt"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir /r "$INSTDIR\stream-deck"
  RMDir /r "$LOCALAPPDATA\Sam Mix\affichage"
  RMDir /r "$LOCALAPPDATA\Sam Mix\affichage-leger"
  RMDir /r "$LOCALAPPDATA\Sam Mix\sons-prets"
  RMDir "$LOCALAPPDATA\Sam Mix"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Sam Mix.lnk"
  Delete "$DESKTOP\Sam Mix.lnk"
  RMDir /r "$APPDATA\Elgato\StreamDeck\Plugins\fr.novamix.deck.sdPlugin"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
Section /o "un.Mes réglages et sauvegardes" UnData
  RMDir /r "$APPDATA\Sam Mix"
SectionEnd
