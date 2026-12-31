Unicode true
RequestExecutionLevel user
!ifdef BETA
    !define PRODUCT "Blue Beta"
    !define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BlueBeta-${BUILD}"
    VIProductVersion "3.0.0.${BETA}"
    VIAddVersionKey "ProductName" "${PRODUCT}"
    VIAddVersionKey "FileDescription" "${PRODUCT} installer"
    VIAddVersionKey "ProductVersion" "${BUILD}"
    VIAddVersionKey "FileVersion" "${BUILD}"
    VIAddVersionKey "LegalCopyright" "Steven Yi and contributors"
    UninstPage uninstConfirm
    UninstPage instfiles
!else
    !define PRODUCT "Blue Test"
!endif
!define DEST "$LOCALAPPDATA\Programs\${PRODUCT}\${BUILD}"
!define LINK "$SMPROGRAMS\${PRODUCT} ${BUILD}.lnk"
Name "${PRODUCT} ${BUILD}"
OutFile "installer.exe"
Icon "blue.ico"
SetCompressor /SOLID lzma

Page instfiles

Section
    SetShellVarContext current
    ; Ignore any /D override and never merge with an existing installation.
    StrCpy $INSTDIR "${DEST}"
    IfFileExists "$INSTDIR\*.*" occupied
    IfFileExists "${LINK}" occupied
!ifdef BETA
    SetRegView 64
    ClearErrors
    ReadRegStr $0 HKCU "${KEY}" "UninstallString"
    IfErrors +2
    Goto occupied
!endif
    ClearErrors
    CreateDirectory "$LOCALAPPDATA\Programs\${PRODUCT}"
    IfErrors failed
    ; Claim an empty destination exclusively, including on concurrent installs.
    System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR", p 0) i .r0'
    StrCmp $0 1 0 failed
    SetOutPath "$INSTDIR"
    IfErrors failed
    File /r "payload\*"
    IfErrors failed
    CreateShortcut "${LINK}" "$INSTDIR\Blue.exe" "" "$INSTDIR\blue.ico"
    IfErrors failed
!ifdef BETA
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfErrors failed
    WriteRegStr HKCU "${KEY}" "DisplayName" "${PRODUCT} ${BUILD}"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "${BUILD}"
    WriteRegStr HKCU "${KEY}" "Publisher" "Steven Yi"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\blue.ico"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
    IfErrors failed
!endif
    Goto done
failed:
    MessageBox MB_OK|MB_ICONSTOP "Installation failed. Check permissions, free space and any partially installed files in $INSTDIR." /SD IDOK
    SetErrorLevel 1
    Abort
occupied:
    MessageBox MB_OK|MB_ICONSTOP "${PRODUCT} ${BUILD} already exists. Remove that version before reinstalling." /SD IDOK
    SetErrorLevel 1
    Abort
done:
SectionEnd

!ifdef BETA
Function un.CheckDirectory
    ; Missing paths are harmless. Refuse inaccessible paths and reparse
    ; points before descending into any package-owned directory.
    System::Call 'kernel32::GetFileAttributesW(w r1) i .r0 ?e'
    Pop $2
    StrCmp $0 -1 missing
    IntOp $0 $0 & 0x410
    IntCmp $0 0x10 done blocked blocked
missing:
    StrCmp $2 2 done
    StrCmp $2 3 done
blocked:
    MessageBox MB_OK|MB_ICONSTOP "Cannot safely remove ${PRODUCT}. Restore the original folder at $1 and retry." /SD IDOK
    SetErrorLevel 1
    Abort
done:
FunctionEnd

Section "Uninstall"
    SetShellVarContext current
    SetRegView 64
    ; Never follow an override or remove unrelated files recursively.
    StrCmp $INSTDIR "${DEST}" 0 failed
    ReadRegStr $0 HKCU "${KEY}" "UninstallString"
    StrCmp $0 '"$INSTDIR\Uninstall.exe"' 0 failed
    ClearErrors
    StrCpy $1 "$LOCALAPPDATA\Programs"
    Call un.CheckDirectory
    StrCpy $1 "$LOCALAPPDATA\Programs\${PRODUCT}"
    Call un.CheckDirectory
    StrCpy $1 "$INSTDIR"
    Call un.CheckDirectory
    !include "check-directories.nsh"
    ClearErrors
    !include "remove-files.nsh"
    Delete "${LINK}"
    IfErrors failed
    !include "remove-directories.nsh"
    DeleteRegKey HKCU "${KEY}"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    RMDir "$LOCALAPPDATA\Programs\${PRODUCT}"
    Goto done
failed:
    MessageBox MB_OK|MB_ICONSTOP "Close ${PRODUCT} and retry from its original installation folder." /SD IDOK
    SetErrorLevel 1
    Abort
done:
SectionEnd
!endif
