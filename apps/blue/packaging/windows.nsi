Unicode true
RequestExecutionLevel user
Name "Blue Test ${BUILD}"
OutFile "installer.exe"
Icon "blue.ico"
SetCompressor /SOLID lzma

Page instfiles

Section
    SetShellVarContext current
    ; Ignore any /D override and never merge with an existing installation.
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Blue Test\${BUILD}"
    IfFileExists "$INSTDIR\*.*" occupied
    IfFileExists "$SMPROGRAMS\Blue Test ${BUILD}.lnk" occupied
    ClearErrors
    CreateDirectory "$LOCALAPPDATA\Programs\Blue Test"
    IfErrors failed
    ; Claim an empty destination exclusively, including on concurrent installs.
    System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR", p 0) i .r0'
    StrCmp $0 1 0 failed
    SetOutPath "$INSTDIR"
    IfErrors failed
    File /r "payload\*"
    IfErrors failed
    CreateShortcut "$SMPROGRAMS\Blue Test ${BUILD}.lnk" "$INSTDIR\Blue.exe" "" "$INSTDIR\blue.ico"
    IfErrors failed
    Goto done
failed:
    MessageBox MB_OK|MB_ICONSTOP "Installation failed. Check permissions, free space and any partially installed files in $INSTDIR." /SD IDOK
    SetErrorLevel 1
    Abort
occupied:
    MessageBox MB_OK|MB_ICONSTOP "This test build already exists. Move its folder and shortcut before reinstalling." /SD IDOK
    SetErrorLevel 1
    Abort
done:
SectionEnd
