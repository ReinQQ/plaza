Unicode true
RequestExecutionLevel user
!include "LogicLib.nsh"
!include "x64.nsh"

!define APP "Nightwave Plaza"
!define EXE "nightwave-plaza.exe"
!define RELEASE "..\target\release"
!define ICON "..\crates\plaza-app\assets\icons\icon.ico"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NightwavePlazaNative"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!getdllversion "${RELEASE}\${EXE}" Ver
!define VERSION "${Ver1}.${Ver2}.${Ver3}"

Name "${APP}"
OutFile "${RELEASE}\Nightwave-Plaza-${VERSION}-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Nightwave Plaza"
Icon "${ICON}"
UninstallIcon "${ICON}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2014-2023 Alexander Morozov"
SetCompressor /SOLID lzma

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
    ${Unless} ${RunningX64}
        MessageBox MB_ICONSTOP "Nightwave Plaza requires 64-bit Windows." /SD IDOK
        Abort
    ${EndUnless}
    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $0 != ""
        StrCpy $INSTDIR $0
    ${EndIf}
FunctionEnd

; A hidden tray window still owns the executable. Verify both the native
; window marker and the full process path before closing the installed copy.
!macro StopPlayer
    StrCpy $9 50
  retry:
    IfFileExists "$INSTDIR\${EXE}" 0 ready
    StrCpy $0 0
  nextWindow:
    FindWindow $0 "" "${APP}" "" $0
    StrCmp $0 0 checkFile
    System::Call 'user32::GetPropW(p r0, w "NightwavePlaza.Native.Main.1") p.r1'
    StrCmp $1 0 nextWindow
    System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r2)'
    ; SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE
    System::Call 'kernel32::OpenProcess(i 0x101001, i 0, i r2) p.r3'
    StrCmp $3 0 nextWindow
    System::Call 'kernel32::QueryFullProcessImageNameW(p r3, i 0, w .r4, *i ${NSIS_MAX_STRLEN}) i.r5'
    ${If} $5 != 0
    ${AndIf} $4 == "$INSTDIR\${EXE}"
        System::Call 'kernel32::TerminateProcess(p r3, i 0) i.r5'
        ${If} $5 != 0
            System::Call 'kernel32::WaitForSingleObject(p r3, i 5000)'
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r3)'
        Goto checkFile
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r3)'
    Goto nextWindow
  checkFile:
    ; Also cover a player still starting up, before the HWND is marked.
    ClearErrors
    FileOpen $6 "$INSTDIR\${EXE}" a
    IfErrors locked
    FileClose $6
    Goto ready
  locked:
    Sleep 100
    IntOp $9 $9 - 1
    IntCmp $9 0 failed failed retry
  failed:
    MessageBox MB_ICONSTOP "Close Nightwave Plaza and try again. Windows still has the executable locked." /SD IDOK
    SetErrorLevel 1
    Abort
  ready:
!macroend

Section "Nightwave Plaza"
    !insertmacro StopPlayer
    SetOutPath "$INSTDIR"
    File "${RELEASE}\${EXE}"
    File "..\LICENSE"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Nightwave Plaza.lnk" "$INSTDIR\${EXE}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    !insertmacro StopPlayer
    Delete "$INSTDIR\${EXE}"
    ReadRegStr $0 HKCU "${RUN_KEY}" "NightwavePlazaNative"
    ${If} $0 == '"$INSTDIR\${EXE}"'
        DeleteRegValue HKCU "${RUN_KEY}" "NightwavePlazaNative"
    ${EndIf}
    Delete "$SMPROGRAMS\Nightwave Plaza.lnk"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
