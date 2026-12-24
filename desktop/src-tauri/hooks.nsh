; Remove o registro da webcam virtual antes de apagar os arquivos.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\fotograma.exe" --uninstall'
!macroend
