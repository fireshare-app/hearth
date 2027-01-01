; The key helper is in Program Files and has a task in Windows' Task Scheduler. Both go with the app, which Windows
; asks about, since an administrator put them there. Not for an update, which puts the app back a moment later.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PROGRAMFILES64\Hearth\hearth-keys.exe"
  ${AndIf} ${FileExists} "$INSTDIR\hearth-keys.exe"
    ExecShellWait "runas" "$INSTDIR\hearth-keys.exe" "--remove" SW_HIDE
  ${EndIf}
!macroend
