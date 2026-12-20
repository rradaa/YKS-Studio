; YKS Studio — NSIS Kurulum ve Güncelleme Kancaları (Tauri v2)
; - Güncelleme sırasında eski kurulum dosyalarını yedekleyip temizler
; - Eski "TYT Studio" kalıntılarını ve kısayollarını temizler
; - Masaüstü ve Başlat Menüsü kısayollarını yeni ikonla her zaman yeniler
; - Windows Explorer ikon önbelleğini anında günceller (SHChangeNotify)

!macro NSIS_HOOK_PREINSTALL
  SetOverwrite on

  ; 1. Mevcut kurulum dosyaları varsa silmeden önce önceki sürüm yedeğini al
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    RMDir /r "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install"
    CreateDirectory "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install"
    CopyFiles /SILENT "$INSTDIR\*.*" "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install"
  ${EndIf}

  ; 2. Eski ikili adları ve mevcut kurulum dosyalarını temizle (temiz üstüne yazım)
  Delete "$INSTDIR\YKS Studio.exe"
  Delete "$INSTDIR\tyt-studio.exe"
  Delete "$INSTDIR\tyt-studio-rust.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\${MAINBINARYNAME}.exe"

  ; 3. Eski "TYT Studio" kurulum klasörü varsa yedekle ve temizle (çift kurulum olmasın)
  ${If} "$INSTDIR" != "$LOCALAPPDATA\TYT Studio"
    ${If} ${FileExists} "$LOCALAPPDATA\TYT Studio\*.*"
      ${IfNot} ${FileExists} "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install\*.*"
        CreateDirectory "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install"
        CopyFiles /SILENT "$LOCALAPPDATA\TYT Studio\*.*" "$LOCALAPPDATA\com.tytstudio.desktop\update-backup\previous-install"
      ${EndIf}
      RMDir /r "$LOCALAPPDATA\TYT Studio"
      DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TYT Studio"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 1. Eski/güncel olmayan masaüstü kısayollarını kaldır ve yeni ikonla yeniden oluştur
  Delete "$DESKTOP\TYT Studio.lnk"
  Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  SetOutPath "$INSTDIR"
  CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\${MAINBINARYNAME}.exe" 0

  ; 2. Başlat Menüsü kısayollarını da temizleyip yeni ikonla güncelle
  Delete "$SMPROGRAMS\TYT Studio.lnk"
  Delete "$SMPROGRAMS\TYT Studio\TYT Studio.lnk"
  RMDir "$SMPROGRAMS\TYT Studio"
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\${MAINBINARYNAME}.exe" 0

  ; 3. Windows Explorer ikon önbelleğini anında yenile (SHCNE_ASSOCCHANGED)
  System::Call 'Shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
!macroend
