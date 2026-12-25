; The BrailleCraft installer for Windows (NSIS 3), plan line B53 (in place of the WiX .msi of 0.1 and 0.2). Built by the
; Build workflow:
;   python3 packaging/windows/nsis_lists.py dist/BrailleCraft > files.nsh
;   makensis -DVERSION=<x.y.z> -DSRC=<repository> -DFILES=<files.nsh> -DOUTFILE=<installer.exe> braillecraft.nsi
;
; It installs what the .msi installed, as re/spec/26-installer.md lays it out: the program with its tables, templates,
; embosser models and help; the braille fonts for every program; the JAWS scripts and the NVDA add-on; Start menu and
; desktop shortcuts; the .dxp and .dxb document types with their icons and their Open, Print and Emboss verbs; an
; uninstaller in Settings, Apps; and on the last page a box to start BrailleCraft (to set up the embossers when the
; user has none yet). The parts are chosen on the Components page (Typical: all of them).
;
; Who it is for is asked first: everyone who uses the computer (Program Files, the Windows Fonts folder, HKLM; needs
; an administrator) or only the installing user (%LOCALAPPDATA%\Programs\BrailleCraft, the user's own fonts folder,
; HKCU; no administrator), as the .msi could be installed either way. An administrator gets "everyone" first, anyone
; else "only for me"; a reinstall or update takes the choice made before. /AllUsers or /CurrentUser on the command
; line choose it, /D=<folder> (last) the folder, and /S installs with no questions (BlindCraft Launcher's updates, Check for Updates).
;
; A BrailleCraft installed by the .msi (0.1.x, 0.2.x) is removed first, found by the .msi's upgrade code. Over a copy
; this installer put there, that copy's own uninstaller takes its program files and fonts away first (Uninstall.exe
; /UPDATE), so nothing an older version had and this one has not stays behind, wherever it was installed; the settings,
; the shared templates and everything else that is not the installer's stay. The parts chosen before (or in the .msi)
; are the ones offered, and installed with /S; a part left out this time is taken away. A program that is still open is
; waited for: a box asks to close it, and with /S the installer waits up to 30 seconds, then ends with exit code 2.

Unicode true
SetCompressor /SOLID lzma
!if /FileExists "${NSISDIR}\Stubs\lzma_solid-amd64-unicode"
  Target amd64-unicode
!endif
ManifestDPIAware true

!ifndef VERSION
  !error "pass -DVERSION=x.y.z"
!endif
!ifndef SRC
  !error "pass -DSRC=<repository folder>"
!endif
!ifndef FILES
  !error "pass -DFILES=<files.nsh from nsis_lists.py>"
!endif
!ifndef OUTFILE
  !define OUTFILE "BrailleCraft-${VERSION}-x64-setup.exe"
!endif

!define APP "BrailleCraft"
!define EXE "braillecraft-desktop.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BrailleCraft"
!define INSTALLER_KEY "Software\BrailleCraft\Installer"
; The upgrade code of the .msi of 0.1 and 0.2 (packaging/windows/braillecraft.wxs before B53).
!define MSI_UPGRADE_CODE "{6C1E8B9A-3F4D-4E27-9B6A-2D5C8F1A7E43}"

!define MULTIUSER_EXECUTIONLEVEL Highest
!define MULTIUSER_MUI
!define MULTIUSER_INSTALLMODE_COMMANDLINE
!define MULTIUSER_USE_PROGRAMFILES64
!define MULTIUSER_INSTALLMODE_INSTDIR "BrailleCraft"
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_KEY "${INSTALLER_KEY}"
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_VALUENAME "InstallDir"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${INSTALLER_KEY}"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "InstallDir"
!include "MultiUser.nsh"
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "${FILES}"

Name "${APP} ${VERSION}"
OutFile "${OUTFILE}"
BrandingText "BrailleCraft ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "BrailleCraft"
VIAddVersionKey "FileDescription" "BrailleCraft installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "BlindCraft Team"
VIAddVersionKey "LegalCopyright" "MIT License or Apache License 2.0"

!define MUI_ICON "${SRC}\packaging\icons\braillecraft.ico"
!define MUI_UNICON "${SRC}\packaging\icons\braillecraft.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Start BrailleCraft"
!define MUI_FINISHPAGE_RUN_FUNCTION StartBrailleCraft

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${SRC}\packaging\windows\license.rtf"
!insertmacro MULTIUSER_PAGE_INSTALLMODE
!define MUI_PAGE_CUSTOMFUNCTION_PRE RestoreParts
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

InstType "Typical"

; The install mode the parts chosen before were last read for.
Var PartsReadFor
; Set in the uninstaller by /UPDATE: a newer version is about to be installed.
Var Updating
; Tries made at deleting locked fonts, over all of them.
Var FontTries

!macro KeepPart SECTION NAME
  ${If} ${SectionIsSelected} ${SECTION}
    WriteRegDWORD SHCTX "${INSTALLER_KEY}" "${NAME}" 1
  ${Else}
    WriteRegDWORD SHCTX "${INSTALLER_KEY}" "${NAME}" 0
  ${EndIf}
!macroend

; Selects the part as it was chosen before: in this installer (the registry), else in the .msi $R3, whose features have
; the same names (2: left out), else as Typical has it.
!macro RestorePart SECTION NAME
  ClearErrors
  ReadRegDWORD $R4 SHCTX "${INSTALLER_KEY}" "${NAME}"
  ${If} ${Errors}
    StrCpy $R4 1
    ${If} $R3 != ""
      System::Call 'msi::MsiQueryFeatureStateW(w R3, w "${NAME}") i .R4'
      ${If} $R4 == 2
        StrCpy $R4 0
      ${Else}
        StrCpy $R4 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ${If} $R4 == 0
    !insertmacro UnselectSection ${SECTION}
  ${Else}
    !insertmacro SelectSection ${SECTION}
  ${EndIf}
!macroend

; Moves a locked font file aside, under a name of its own, to be deleted at the next start of Windows (which only an
; administrator can arrange; else by the next update or uninstall). The font's own name is never left to be deleted at
; that start: a BrailleCraft installed again before it would lose its font.
!macro MoveFontAside FILE
  Push $R7
  System::Call "kernel32::GetTickCount() i .R7"
  Rename "${FILE}" "${FILE}.$R7.old"
  Delete /REBOOTOK "${FILE}.$R7.old"
  Pop $R7
!macroend

Section "BrailleCraft" SecProgram
  SectionIn 1 RO
  Call OldFolder
  Call WaitUntilClosed
  Call RemoveOldMsi
  Call RemoveOldFiles
  SetOutPath "$INSTDIR"
  !insertmacro BC_PROGRAM_FILES
  ; The document icons the document types show.
  SetOutPath "$INSTDIR\icons"
  File "${SRC}\packaging\icons\braillecraft.ico"
  File "${SRC}\packaging\icons\print-document.ico"
  File "${SRC}\packaging\icons\braille-document.ico"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr SHCTX "${INSTALLER_KEY}" "InstallDir" "$INSTDIR"

  ; The Start menu.
  CreateDirectory "$SMPROGRAMS\BrailleCraft"
  CreateShortCut "$SMPROGRAMS\BrailleCraft\BrailleCraft.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icons\braillecraft.ico" 0 SW_SHOWNORMAL "" "Braille translation and embossing"

  ; The document types, with their icons and verbs.
  WriteRegStr SHCTX "Software\Classes\.dxp" "" "BrailleCraft.dxp"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp" "" "BrailleCraft Print Document"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\DefaultIcon" "" "$INSTDIR\icons\print-document.ico"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\open" "" "&Open with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\print" "" "&Print with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\print\command" "" '"$INSTDIR\${EXE}" /print "%1"'
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\emboss" "" "&Emboss with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxp\shell\emboss\command" "" '"$INSTDIR\${EXE}" /braille "%1"'
  WriteRegStr SHCTX "Software\Classes\.dxb" "" "BrailleCraft.dxb"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb" "" "BrailleCraft Braille Document"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\DefaultIcon" "" "$INSTDIR\icons\braille-document.ico"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\open" "" "&Open with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\emboss" "" "&Emboss with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\emboss\command" "" '"$INSTDIR\${EXE}" /braille "%1"'
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\print" "" "&Print with BrailleCraft"
  WriteRegStr SHCTX "Software\Classes\BrailleCraft.dxb\shell\print\command" "" '"$INSTDIR\${EXE}" /simulate "%1"'
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"

  ; Settings, Apps.
  WriteRegStr SHCTX "${UNINST_KEY}" "DisplayName" "BrailleCraft"
  WriteRegStr SHCTX "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINST_KEY}" "Publisher" "BlindCraft Team"
  WriteRegStr SHCTX "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icons\braillecraft.ico"
  WriteRegStr SHCTX "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${UNINST_KEY}" "URLInfoAbout" "https://github.com/BlindCraftTeam/braillecraft"
  WriteRegStr SHCTX "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe" /$MultiUser.InstallMode'
  WriteRegStr SHCTX "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /$MultiUser.InstallMode /S'
  WriteRegDWORD SHCTX "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD SHCTX "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Braille Fonts" SecFonts
  SectionIn 1
  !insertmacro BC_FONT_FILES
  SendMessage ${HWND_BROADCAST} ${WM_FONTCHANGE} 0 0 /TIMEOUT=5000
SectionEnd

Section "JAWS Scripts" SecJaws
  SectionIn 1
  !insertmacro BC_JAWS_FILES
SectionEnd

Section "NVDA Add-on" SecNvda
  SectionIn 1
  !insertmacro BC_NVDA_FILES
SectionEnd

Section "Desktop Shortcut" SecDesktop
  SectionIn 1
  CreateShortCut "$DESKTOP\BrailleCraft.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icons\braillecraft.ico" 0 SW_SHOWNORMAL "" "Braille translation and embossing"
SectionEnd

; The parts chosen, kept for the next version. The files of a part left out are gone already (RemoveOldFiles).
Section "-Parts"
  !insertmacro KeepPart ${SecFonts} "Fonts"
  !insertmacro KeepPart ${SecJaws} "Jaws"
  !insertmacro KeepPart ${SecNvda} "Nvda"
  !insertmacro KeepPart ${SecDesktop} "Desktop"
  ${IfNot} ${SectionIsSelected} ${SecDesktop}
    Delete "$DESKTOP\BrailleCraft.lnk"
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecProgram} "The program, its translation tables, templates, embosser models and help."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecFonts} "The braille and simulated braille fonts, for every program."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecJaws} "The BrailleCraft scripts for JAWS; BrailleCraft offers to put them in each JAWS version's settings when it starts."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecNvda} "The BrailleCraft add-on for NVDA (the nvda folder); open the .nvda-addon file to install it into NVDA."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A shortcut to BrailleCraft on the desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "BrailleCraft needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  ; /D=folder, which MULTIUSER_INIT writes over.
  StrCpy $R2 $INSTDIR
  !insertmacro MULTIUSER_INIT
  ${If} $R2 != ""
    StrCpy $INSTDIR $R2
  ${EndIf}
  ${If} ${Silent}
    Call RestoreParts
  ${EndIf}
FunctionEnd

; The parts chosen before, read once for each install mode, so going back a page keeps what the user has ticked since.
Function RestoreParts
  ${If} $PartsReadFor == $MultiUser.InstallMode
    Return
  ${EndIf}
  StrCpy $PartsReadFor $MultiUser.InstallMode
  StrCpy $R3 ""
  System::Call 'msi::MsiEnumRelatedProductsW(w "${MSI_UPGRADE_CODE}", i 0, i 0, w .r1) i .r0'
  ${If} $0 == 0
    StrCpy $R3 $1
  ${EndIf}
  !insertmacro RestorePart ${SecFonts} "Fonts"
  !insertmacro RestorePart ${SecJaws} "Jaws"
  !insertmacro RestorePart ${SecNvda} "Nvda"
  !insertmacro RestorePart ${SecDesktop} "Desktop"
FunctionEnd

; The folder this installer last installed to for this user or for everyone, in $R5 ("" for none).
Function OldFolder
  ReadRegStr $R5 SHCTX "${INSTALLER_KEY}" "InstallDir"
  ${IfNot} ${FileExists} "$R5\Uninstall.exe"
    StrCpy $R5 ""
  ${EndIf}
FunctionEnd

!macro OpenFunctions UN
; $R7 is set to 1 when the program or the command-line program in the folder $R6 is running.
Function ${UN}IsOpen
  StrCpy $R7 0
  ${ForEach} $R8 1 2 + 1
    ${If} $R8 == 1
      StrCpy $R9 "$R6\${EXE}"
    ${Else}
      StrCpy $R9 "$R6\braillecraft-cli.exe"
    ${EndIf}
    ${If} ${FileExists} "$R9"
      ClearErrors
      FileOpen $0 "$R9" a
      ${If} ${Errors}
        StrCpy $R7 1
      ${Else}
        FileClose $0
      ${EndIf}
    ${EndIf}
  ${Next}
FunctionEnd

; Waits until BrailleCraft is closed: its files cannot be replaced or removed while it runs. $R5 is another folder to look
; in, or "".
Function ${UN}WaitUntilClosed
  StrCpy $R1 0
  ${Do}
    StrCpy $R6 $INSTDIR
    Call ${UN}IsOpen
    ${If} $R7 == 0
    ${AndIf} $R5 != ""
      StrCpy $R6 $R5
      Call ${UN}IsOpen
    ${EndIf}
    ${If} $R7 == 0
      ${Break}
    ${EndIf}
    ; Check for Updates starts the installer and then ends the program, so the first seconds pass with no question.
    ${If} $R1 < 10
    ${OrIf} ${Silent}
      ${If} $R1 >= 60
        SetErrorLevel 2
        Abort "BrailleCraft is still open."
      ${EndIf}
      IntOp $R1 $R1 + 1
      Sleep 500
    ${Else}
      ${IfNot} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "BrailleCraft is open. Close it, then choose Retry." IDRETRY`
        SetErrorLevel 2
        Abort "BrailleCraft is still open."
      ${EndIf}
    ${EndIf}
  ${Loop}
FunctionEnd
!macroend
!insertmacro OpenFunctions ""
!insertmacro OpenFunctions "un."

; The program files and fonts of the version installed before, taken away by its own uninstaller, which knows them.
Function RemoveOldFiles
  Call OldFolder
  ${If} $R5 == ""
    Return
  ${EndIf}
  DetailPrint "Removing the files of the earlier version"
  ExecWait '"$R5\Uninstall.exe" /$MultiUser.InstallMode /UPDATE /S _?=$R5' $0
  ${If} $R5 != $INSTDIR
    ; The user's templates shared with others go along to the new folder.
    ${If} ${FileExists} "$R5\templates\Shared\*.*"
      CreateDirectory "$INSTDIR\templates\Shared"
      CopyFiles /SILENT "$R5\templates\Shared\*.*" "$INSTDIR\templates\Shared"
    ${EndIf}
    Delete "$R5\Uninstall.exe"
    RMDir "$R5"
  ${EndIf}
FunctionEnd

; A BrailleCraft installed by the .msi of 0.1 or 0.2 is removed first: every product of the .msi's upgrade code, for
; this user or for the computer. With /S it is removed with no questions; otherwise its progress shows. A copy
; installed for everyone needs an administrator, which Windows asks for.
Function RemoveOldMsi
  StrCpy $R0 0
  StrCpy $R1 0
  ${Do}
    System::Call 'msi::MsiEnumRelatedProductsW(w "${MSI_UPGRADE_CODE}", i 0, i R0, w .r1) i .r0'
    ${If} $0 != 0
      ${Break}
    ${EndIf}
    DetailPrint "Removing the earlier BrailleCraft ($1)"
    ${If} ${Silent}
      ExecWait '"$SYSDIR\msiexec.exe" /x $1 /qn' $2
    ${Else}
      ExecWait '"$SYSDIR\msiexec.exe" /x $1 /passive' $2
    ${EndIf}
    ; Not removed: the next product of the code, so the loop ends.
    ${If} $2 != 0
      DetailPrint "The earlier BrailleCraft was not removed (Windows Installer: $2)"
      IntOp $R0 $R0 + 1
    ${EndIf}
    IntOp $R1 $R1 + 1
    ${If} $R1 > 8
      ${Break}
    ${EndIf}
  ${Loop}
FunctionEnd

; The last page's box says the program will set up the embossers when the user has none yet (spec 26 section 26.6;
; the program opens Embosser Setup at start-up then).
Function FinishShow
  ReadRegStr $0 HKCU "Software\BrailleCraft\BrailleCraft\Embosser" "Setups"
  ${If} $0 == ""
  ${OrIf} $0 == "[]"
    SendMessage $mui.FinishPage.Run ${WM_SETTEXT} 0 "STR:Start BrailleCraft to set up your embossers"
  ${EndIf}
FunctionEnd

; Started as the user, not with the installer's administrator rights.
Function StartBrailleCraft
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
FunctionEnd

Function un.onInit
  SetRegView 64
  !insertmacro MULTIUSER_UNINIT
  StrCpy $Updating 0
  ${un.GetParameters} $R0
  ClearErrors
  ${un.GetOptions} "$R0" "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Updating 1
  ${EndIf}
FunctionEnd

; Deletes the font file on the stack, trying for up to two seconds while Windows lets go of it after it was unloaded
; (ten seconds over all the fonts), then moving it aside to go at the next start of Windows.
Function un.DeleteFont
  Exch $R9
  Push $R8
  ${If} ${FileExists} "$R9"
    StrCpy $R8 0
    ${Do}
      Delete "$R9"
      ${IfNot} ${FileExists} "$R9"
        ${Break}
      ${EndIf}
      IntOp $R8 $R8 + 1
      IntOp $FontTries $FontTries + 1
      ${If} $R8 > 10
      ${OrIf} $FontTries > 50
        !insertmacro MoveFontAside "$R9"
        ${Break}
      ${EndIf}
      Sleep 200
    ${Loop}
  ${EndIf}
  Pop $R8
  Pop $R9
FunctionEnd

Section "Uninstall"
  ${If} $Updating == 0
    StrCpy $R5 ""
    Call un.WaitUntilClosed
  ${EndIf}
  !insertmacro BC_REMOVE_FILES
  Delete "$INSTDIR\icons\braillecraft.ico"
  Delete "$INSTDIR\icons\print-document.ico"
  Delete "$INSTDIR\icons\braille-document.ico"
  RMDir "$INSTDIR\icons"
  ReadRegDWORD $0 SHCTX "${INSTALLER_KEY}" "Fonts"
  ${If} $0 == 1
    !insertmacro BC_REMOVE_FONTS
  ${EndIf}
  ; Font files moved aside earlier (MoveFontAside), by now free.
  ${If} $MultiUser.InstallMode == "AllUsers"
    Delete "$FONTS\BrailleCraft-*.old"
  ${Else}
    Delete "$LOCALAPPDATA\Microsoft\Windows\Fonts\BrailleCraft-*.old"
  ${EndIf}
  ${If} $Updating == 1
    Return
  ${EndIf}
  Delete "$SMPROGRAMS\BrailleCraft\BrailleCraft.lnk"
  RMDir "$SMPROGRAMS\BrailleCraft"
  Delete "$DESKTOP\BrailleCraft.lnk"
  ; The document types, when they are still BrailleCraft's.
  ReadRegStr $0 SHCTX "Software\Classes\.dxp" ""
  ${If} $0 == "BrailleCraft.dxp"
    DeleteRegKey SHCTX "Software\Classes\.dxp"
  ${EndIf}
  ReadRegStr $0 SHCTX "Software\Classes\.dxb" ""
  ${If} $0 == "BrailleCraft.dxb"
    DeleteRegKey SHCTX "Software\Classes\.dxb"
  ${EndIf}
  DeleteRegKey SHCTX "Software\Classes\BrailleCraft.dxp"
  DeleteRegKey SHCTX "Software\Classes\BrailleCraft.dxb"
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
  DeleteRegKey SHCTX "${UNINST_KEY}"
  ; Only the installer's own key: the program's settings (Software\BrailleCraft\BrailleCraft) stay the user's.
  DeleteRegKey SHCTX "${INSTALLER_KEY}"
  DeleteRegKey /ifempty SHCTX "Software\BrailleCraft"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
