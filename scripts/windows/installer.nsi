; Lumigloss Windows 安装程序（NSIS 3，在 Linux 上由 scripts/build-windows.sh 调用 makensis 生成）
;   makensis -DVERSION=3.6.0 -DSRC=dist/Lumigloss-win-x64 -DOUTFILE=dist/Lumigloss-Setup.exe -DICON=icon.ico installer.nsi
; - 按用户安装到 %LOCALAPPDATA%\Programs\Lumigloss：不需要管理员权限，不弹 UAC
; - 开始菜单快捷方式；桌面快捷方式可选；在「设置 → 应用」里可以卸载
; - 安装 / 卸载前自动关闭正在运行的 Lumigloss（它启动的 llama-server 等子进程会随之结束）
; - 用户数据（%APPDATA%\Lumigloss：设置、日志、下载的翻译模型）不在安装目录里，升级不受影响；卸载时询问是否一并删除
; - 不附带微软 VC++ 运行库：检查系统里是否已安装 VC++ 2015–2022 x64 运行库，没有时引导用户从微软官网下载安装

Unicode true
ManifestDPIAware true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

; 需要的最低 VC++ 运行库版本 14.<VCRT_MIN_MINOR>（随包的 ctranslate2.dll / onnxruntime.dll 由 VS 2022 编译）
!define VCRT_MIN_MINOR 40
!define VCRT_URL "https://aka.ms/vs/17/release/vc_redist.x64.exe"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumigloss"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "Lumigloss 翻译"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Lumigloss"
InstallDirRegKey HKCU "Software\Lumigloss" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
BrandingText "Lumigloss ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Lumigloss"
VIAddVersionKey "FileDescription" "Lumigloss 翻译安装程序"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright The Lumigloss Authors · GPL-3.0-or-later"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\Lumigloss.exe"
!define MUI_FINISHPAGE_RUN_TEXT "运行 Lumigloss"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\使用说明.txt"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "查看使用说明"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED

!insertmacro MUI_PAGE_WELCOME
; 许可页：本软件的许可证、随附第三方组件（尤其是 Intel 运行库）的使用条款
!ifdef LICENSE
  !define MUI_LICENSEPAGE_TEXT_TOP "请阅读以下许可条款（全部许可证安装后位于 resources\licenses）。"
  !insertmacro MUI_PAGE_LICENSE "${LICENSE}"
!endif
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

; 关闭正在运行的 Lumigloss（单实例：同一用户只有一个）
!macro CloseLumigloss
  nsExec::Exec 'taskkill /IM Lumigloss.exe /F'
  Pop $0
  Sleep 800
!macroend

; 检查 Microsoft Visual C++ 2015–2022 x64 运行库（微软的安装程序会写这个注册表项）
Function CheckVCRuntime
  SetRegView 64
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ReadRegDWORD $1 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Major"
  ReadRegDWORD $2 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Minor"
  SetRegView lastused
  ${If} $0 == 1
  ${AndIf} $1 >= 14
  ${AndIf} $2 >= ${VCRT_MIN_MINOR}
    Return
  ${EndIf}
  MessageBox MB_YESNO|MB_ICONEXCLAMATION "Lumigloss 需要 Microsoft Visual C++ 2015–2022 运行库（x64，14.${VCRT_MIN_MINOR} 或更新版本），当前系统中没有找到。$\r$\n$\r$\n是否现在从微软官方网站下载？下载后双击运行即可安装（需要管理员权限），之后再打开 Lumigloss。" /SD IDNO IDNO skip
    ExecShell "open" "${VCRT_URL}"
  skip:
FunctionEnd

Section "Lumigloss（必需）" SecMain
  SectionIn RO
  !insertmacro CloseLumigloss
  SetOutPath "$INSTDIR"
  ; 升级：先清掉旧版本的程序文件和内置模型（用户数据在 %APPDATA%\Lumigloss，不受影响）
  RMDir /r "$INSTDIR\resources"
  Delete "$INSTDIR\*.dll"
  File /r "${SRC}\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Lumigloss.lnk" "$INSTDIR\Lumigloss.exe" "" "$INSTDIR\Lumigloss.exe" 0

  WriteRegStr HKCU "Software\Lumigloss" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "Lumigloss 翻译"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "Lumigloss"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\Lumigloss.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
  Call CheckVCRuntime
SectionEnd

Section "桌面快捷方式" SecDesktop
  CreateShortcut "$DESKTOP\Lumigloss.lnk" "$INSTDIR\Lumigloss.exe" "" "$INSTDIR\Lumigloss.exe" 0
SectionEnd

Section "Uninstall"
  !insertmacro CloseLumigloss
  Delete "$SMPROGRAMS\Lumigloss.lnk"
  Delete "$DESKTOP\Lumigloss.lnk"
  ; 只删安装进来的东西（安装目录可能被改到别处，不整个删目录）
  RMDir /r "$INSTDIR\resources"
  Delete "$INSTDIR\Lumigloss.exe"
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\使用说明.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegValue HKCU "${RUNKEY}" "Lumigloss"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\Lumigloss"
  MessageBox MB_YESNO|MB_ICONQUESTION "是否同时删除 Lumigloss 的设置、日志和已下载的翻译模型？$\r$\n（位于 $APPDATA\Lumigloss，选「否」则保留，重新安装后可以直接使用）" /SD IDNO IDNO keep
    RMDir /r "$APPDATA\Lumigloss"
    RMDir /r "$LOCALAPPDATA\app.lumigloss.translator"
  keep:
SectionEnd
