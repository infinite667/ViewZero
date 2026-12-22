Unicode true
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!define VERSION "0.2.0"
!ifndef BOOTSTRAPPER
!define BOOTSTRAPPER "..\.tools\MicrosoftEdgeWebview2Setup.exe"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ViewZero"
!define WV "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "ViewZero"
Caption "ViewZero Setup"
OutFile "..\dist\ViewZero-Setup.exe"
Icon "..\assets\viewzero.ico"
UninstallIcon "..\assets\viewzero.ico"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\ViewZero"
SetCompressor /SOLID lzma
BrandingText "ViewZero  /  Darkus   0.2.0"
InstallButtonText "Install ViewZero"
ShowInstDetails nevershow
Page custom Welcome Leave
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Var Desk
Var Menu
Var Shortcuts
Var Runtime
Var Logo
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "ViewZero needs 64-bit Windows."
    Abort
  ${EndIf}
  StrCpy $Shortcuts 1
  StrCpy $Runtime 0
  SetRegView 32
  ReadRegStr $0 HKLM "${WV}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WV}" "pv"
    ${If} $0 == ""
    ${OrIf} $0 == "0.0.0.0"
      StrCpy $Runtime 1
    ${EndIf}
  ${EndIf}
FunctionEnd
Function Welcome
  nsDialogs::Create 1018
  Pop $0
  SetCtlColors $0 F8F5FF 171420
  ${NSD_CreateIcon} 16u 15u 32u 32u ""
  Pop $1
  ${NSD_SetIconFromInstaller} $1 $Logo
  ${NSD_CreateLabel} 51u 11u 229u 24u "Install ViewZero"
  Pop $1
  CreateFont $2 "Segoe UI" 18 700
  SendMessage $1 ${WM_SETFONT} $2 1
  SetCtlColors $1 F5F2FF 171420
  ${NSD_CreateLabel} 52u 36u 230u 15u "Darkus   /   A lightweight browser for Windows"
  Pop $1
  SetCtlColors $1 C4A4FF 171420
  ${NSD_CreateCheckbox} 17u 61u 123u 18u "Desktop shortcut"
  Pop $Desk
  ${NSD_Check} $Desk
  SetCtlColors $Desk F8F5FF 171420
  ${NSD_CreateCheckbox} 145u 61u 136u 18u "Start menu shortcut"
  Pop $Menu
  ${NSD_Check} $Menu
  SetCtlColors $Menu F8F5FF 171420
  ${If} $Runtime == 1
    StrCpy $2 "Setup will download and install Microsoft WebView2. Internet access is required for this step."
  ${Else}
    StrCpy $2 "Microsoft WebView2 is already installed. Setup will use the shared runtime."
  ${EndIf}
  ${NSD_CreateLabel} 17u 90u 264u 27u "$2"
  Pop $1
  SetCtlColors $1 D7D2E6 171420
  ${NSD_CreateLabel} 17u 119u 265u 18u "For your account only. Close ViewZero before updating."
  Pop $1
  SetCtlColors $1 BFB4D5 171420
  nsDialogs::Show
FunctionEnd
Function Leave
  ${NSD_GetState} $Desk $Shortcuts
  ${NSD_GetState} $Menu $Menu
FunctionEnd
Section "ViewZero"
  ${If} $Runtime == 1
    InitPluginsDir
    File "/oname=$PLUGINSDIR\WebView2Setup.exe" "${BOOTSTRAPPER}"
    DetailPrint "Installing Microsoft WebView2..."
    ExecWait '"$PLUGINSDIR\WebView2Setup.exe" /silent /install' $0
    ${If} $0 != 0
        MessageBox MB_ICONSTOP "WebView2 setup could not finish. Install the Microsoft Evergreen runtime, then run ViewZero Setup again." /SD IDOK
        SetErrorLevel 2
        Abort
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "/oname=ViewZero.exe" "..\dist\ViewZero.exe"
  File "..\NOTICE.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  ${If} $Shortcuts == 1
    CreateShortcut "$DESKTOP\ViewZero.lnk" "$INSTDIR\ViewZero.exe"
  ${EndIf}
  ${If} $Menu != 0
    CreateShortcut "$SMPROGRAMS\ViewZero.lnk" "$INSTDIR\ViewZero.exe"
  ${EndIf}
  WriteRegStr HKCU "${KEY}" "DisplayName" "ViewZero"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\ViewZero.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\ViewZero.exe"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$DESKTOP\ViewZero.lnk"
  Delete "$SMPROGRAMS\ViewZero.lnk"
  DeleteRegKey HKCU "${KEY}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
