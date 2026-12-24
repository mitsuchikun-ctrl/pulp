; Explorer's right-click item and "Open with", for this person only. The default app for PDFs
; is never touched. Saved as UTF-8 with a BOM: the words below are not all Latin.

!define PULP_VERB_KEY "Software\Classes\SystemFileAssociations\.pdf\shell\Pulp.Squeeze"
!define PULP_PROGID "Pulp.pdf"

!macro NSIS_HOOK_POSTINSTALL
  ; The words of src-tauri/lproj/*/ServicesMenu.strings, by the installer's language.
  Push $R0
  StrCpy $R0 "Squeeze with Pulp"
  ${If} $LANGUAGE = 2052
    StrCpy $R0 "用 Pulp 压缩"
  ${ElseIf} $LANGUAGE = 1028
    StrCpy $R0 "用 Pulp 壓縮"
  ${ElseIf} $LANGUAGE = 1041
    StrCpy $R0 "Pulpで圧縮"
  ${ElseIf} $LANGUAGE = 1042
    StrCpy $R0 "Pulp로 압축"
  ${ElseIf} $LANGUAGE = 1034
    StrCpy $R0 "Comprimir con Pulp"
  ${ElseIf} $LANGUAGE = 1036
    StrCpy $R0 "Compresser avec Pulp"
  ${ElseIf} $LANGUAGE = 1031
    StrCpy $R0 "Mit Pulp komprimieren"
  ${ElseIf} $LANGUAGE = 1046
    StrCpy $R0 "Comprimir com o Pulp"
  ${ElseIf} $LANGUAGE = 1049
    StrCpy $R0 "Сжать в Pulp"
  ${ElseIf} $LANGUAGE = 1054
    StrCpy $R0 "บีบอัดด้วย Pulp"
  ${EndIf}
  WriteRegStr HKCU "${PULP_VERB_KEY}" "MUIVerb" "$R0"
  WriteRegStr HKCU "${PULP_VERB_KEY}" "Icon" "$INSTDIR\${MAINBINARYNAME}.exe"
  ; One start of the app for each selected file, for up to 100 files.
  WriteRegStr HKCU "${PULP_VERB_KEY}" "MultiSelectModel" "Player"
  WriteRegStr HKCU "${PULP_VERB_KEY}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --squeeze "%1"'
  Pop $R0

  WriteRegStr HKCU "Software\Classes\${PULP_PROGID}" "" "PDF"
  WriteRegStr HKCU "Software\Classes\${PULP_PROGID}\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\${PULP_PROGID}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "${PULP_PROGID}" ""
  ; Tell Explorer that file types changed.
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Only what is ours. The shared keys above these stay, with whatever others keep in them.
  DeleteRegKey HKCU "${PULP_VERB_KEY}"
  DeleteRegKey HKCU "Software\Classes\${PULP_PROGID}"
  DeleteRegValue HKCU "Software\Classes\.pdf\OpenWithProgids" "${PULP_PROGID}"
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
!macroend
