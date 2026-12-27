; Until 0.12.0 the app was called Screen Time Tracker. To Windows a new name is another app, so
; the old one has to make way: its shortcuts and "Start with Windows" move over and it is
; uninstalled. The data stays, because its folder is named after the identifier.
!define OLD_NAME "Screen Time Tracker"
!define OLD_UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_NAME}"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
Var OldUninstaller
Var OldDir
Var OldValue
Var WasUpdate

!macro ReplaceOldName
  ReadRegStr $OldUninstaller HKCU "${OLD_UNINSTALL}" "UninstallString"
  ${If} $OldUninstaller != ""
    ; Without its quotes
    StrCpy $OldUninstaller $OldUninstaller -1 1
    ${GetParent} "$OldUninstaller" $OldDir

    ; An update creates no shortcuts, but there are none with the new name yet.
    StrCpy $WasUpdate $UpdateMode
    StrCpy $UpdateMode 0
    ${If} ${FileExists} "$SMPROGRAMS\${OLD_NAME}.lnk"
      Call CreateOrUpdateStartMenuShortcut
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${OLD_NAME}.lnk"
      Call CreateOrUpdateDesktopShortcut
    ${EndIf}
    StrCpy $UpdateMode $WasUpdate

    ReadRegStr $OldValue HKCU "${RUN}" "${OLD_NAME}"
    ${If} $OldValue != ""
      ; An odd first byte means that it was turned off in Task Manager.
      System::Call 'advapi32::RegGetValueW(p 0x80000001, w "${RUN_APPROVED}", w "${OLD_NAME}", i 8, p 0, @ r2, *i 1024) i .r1'
      StrCpy $3 0
      ${If} $1 = 0
        System::Call '*$2(&i1 .r3)'
        IntOp $3 $3 & 1
      ${EndIf}
      ${If} $3 = 0
        WriteRegStr HKCU "${RUN}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
      ${EndIf}
    ${EndIf}

    ; "_?=" makes it wait, but then it cannot delete itself.
    ExecWait '"$OldUninstaller" /S _?=$OldDir'
    Delete "$OldUninstaller"
    RMDir "$OldDir"
    DeleteRegValue HKCU "${RUN}" "${OLD_NAME}"
    DeleteRegKey HKCU "Software\${MANUFACTURER}\${OLD_NAME}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro ReplaceOldName
  ; Windows remembers old icons. Ask it to draw shortcuts again after an install or update.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
!macroend
