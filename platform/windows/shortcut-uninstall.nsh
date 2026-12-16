; Remove the application menu entry only if it is still a copy of a link we installed.
; The NSIS installer has no desktop entry. Personal and pinned shortcuts stay with the user.
Function un.RemoveInstalledMenuLink
  Exch $9
  IfFileExists "$9" 0 done
  FindFirst $0 $1 "$INSTDIR\app-icons\*.lnk"
next_template:
  StrCmp $1 "" close_search
  ClearErrors
  FileOpen $2 "$9" r
  IfErrors close_search
  FileOpen $3 "$INSTDIR\app-icons\$1" r
  IfErrors close_candidate
compare_bytes:
  ClearErrors
  FileReadByte $2 $4
  IfErrors candidate_end
  FileReadByte $3 $5
  IfErrors close_pair
  StrCmp $4 $5 compare_bytes close_pair
candidate_end:
  ClearErrors
  FileReadByte $3 $5
  IfErrors equal close_pair
equal:
  FileClose $3
  FileClose $2
  Delete "$9"
  Goto close_search
close_pair:
  FileClose $3
close_candidate:
  FileClose $2
  FindNext $0 $1
  Goto next_template
close_search:
  FindClose $0
done:
  Pop $9
FunctionEnd
