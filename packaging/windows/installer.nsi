; Per-user installer for Blink (no admin rights), built by the release workflow:
;   makensis -DVERSION=<x.y.z> -DARCH=<x64|arm64> -DEXE=<Blink.exe> -DLICENSE=<LICENSE> -DICON=<blink.ico> -DSIDE=<setup.bmp> -DOUTPUT=<Setup.exe> installer.nsi
; The portable zip holds the same Blink.exe; settings live in %LOCALAPPDATA%\Blink either way
; and are removed on uninstall; screenshots are not.
Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "FileFunc.nsh"

Name "Blink"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Blink"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDE}"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${SIDE}"
BrandingText "blink.wedevit.in"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Blink.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Blink"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Blink"
VIAddVersionKey /LANG=1033 "FileDescription" "Blink installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (c) 2026 Microck. Changes (c) 2026 WEDEVIT PRIVATE LIMITED. AGPL-3.0"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Blink"

; Three pages, no choices to get wrong. It installs for this person only, so there is no admin question.
!define MUI_WELCOMEPAGE_TITLE "Install Blink"
!define MUI_WELCOMEPAGE_TEXT "Blink takes screenshots. After this, Win + Shift + S and Print Screen open Blink.$\r$\n$\r$\nThe Snipping Tool stays on your PC. Remove Blink any time and those keys open the Snipping Tool again.$\r$\n$\r$\nPress Install."
!define MUI_FINISHPAGE_TITLE "Blink is ready"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_TEXT "1.  Press Win + Shift + S.$\r$\n2.  Drag a box.$\r$\n3.  Paste it with Ctrl + V, or click the small picture in the corner.$\r$\n$\r$\nWant more than one? Press Several at the top, then Enter when you are done.$\r$\n$\r$\nThe gallery is in the Blink icon near the clock."
!define MUI_UNCONFIRMPAGE_TEXT_TOP "This removes Blink. Your screenshots stay in Pictures\Blink."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Blink is removed"
!define MUI_FINISHPAGE_TEXT "Win + Shift + S opens the Snipping Tool again. Your screenshots are still in Pictures\Blink."
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Blink requires 64-bit Windows."
    Abort
  ${EndIf}
  ; The Arm64 build runs only on Windows on Arm; x64 Windows needs the x64 installer.
  !if "${ARCH}" == "arm64"
    ${IfNot} ${IsNativeARM64}
      MessageBox MB_OK|MB_ICONSTOP "This installer is for Windows on Arm. Download the x64 installer instead."
      Abort
    ${EndIf}
  !endif
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Blink requires Windows 10 or newer."
    Abort
  ${EndIf}
FunctionEnd

; The tray keeps Blink.exe open; it saves its settings as they change, so it can be stopped.
!macro StopBlink
  nsExec::Exec 'taskkill /f /im Blink.exe'
  Pop $0
  Sleep 300
!macroend

Section "Blink"
  SetShellVarContext current
  SetRegView 64
  !insertmacro StopBlink
  SetOutPath "$INSTDIR"
  File "/oname=Blink.exe" "${EXE}"
  File "/oname=LICENSE.txt" "${LICENSE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Blink.lnk" "$INSTDIR\Blink.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Blink"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "WEDEVIT PRIVATE LIMITED"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://blink.wedevit.in"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Blink.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  ; Winget and other tools remove it with this, without a window.
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; Silent in-app updates pass /S /RELAUNCH /D=<dir> so the updated tray starts automatically.
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/RELAUNCH" $R1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\Blink.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  !insertmacro StopBlink
  Delete "$INSTDIR\Blink.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  ; Windows cannot remove the folder a program is working in.
  SetOutPath "$TEMP"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Blink.lnk"
  ; Only Blink's own settings. Screenshots are in Pictures\Blink and are never touched.
  Delete "$LOCALAPPDATA\Blink\settings.txt"
  Delete "$LOCALAPPDATA\Blink\settings.lock"
  Delete "$LOCALAPPDATA\Blink\words.txt"
  Delete "$LOCALAPPDATA\Blink\update.lock"
  ; Working copies of pictures that were dragged or pasted.
  RMDir /r "$TEMP\Blink"
  RMDir "$LOCALAPPDATA\Blink"
  ; Start with Windows points at the removed exe.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Blink"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
