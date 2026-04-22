# OpenWith

用 Rust 编写的 Windows 第三方"打开方式"对话框，替代系统自带的选择界面。

## 功能特性

- 🎯 **智能应用查询** - 从 Windows 注册表自动查询文件关联的应用程序
- 🎨 **现代化界面** - 使用 iced 框架构建的简洁美观的 UI
- ⚡ **高性能** - 使用 Rust 编写，体积小、启动快
- ⌨️ **快捷操作** - 支持 ESC 键退出、窗口失焦自动关闭
- 📁 **手动选择** - 支持浏览并选择任意可执行文件

## 使用方法

### 命令行调用

```cmd
OpenWith.exe "C:\path\to\file.txt"
```

### 系统集成

可以将此程序注册为 Windows 系统的"打开方式"程序，在右键菜单中显示。

> 将以下注册表内容复制到注册表编辑器中，即可将 OpenWith 注册为系统默认的"打开方式"程序。
> 注意：请确保 OpenWith.exe 已复制到系统目录（`C:\Windows\System32`）。

```reg
Windows Registry Editor Version 5.00

[HKEY_LOCAL_MACHINE\Software\Classes\Undecided\shell\open\command]
"DelegateExecute"=-

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\Open\command]
"DelegateExecute"=-

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\openas\command]
"DelegateExecute"=-

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\OpenWithSetDefaultOn\command]
"DelegateExecute"=-

[HKEY_LOCAL_MACHINE\Software\Classes\Applications\OpenWith.dll]
"NoOpenWith"=""

[HKEY_LOCAL_MACHINE\Software\Classes\Undecided\shell\open\command]
@="X:\\Windows\\System32\\OpenWith.exe \"%1\""

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\Open\command]
@="X:\\Windows\\System32\\OpenWith.exe \"%1\""

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\openas\command]
@="X:\\Windows\\System32\\OpenWith.exe \"%1\""

[HKEY_LOCAL_MACHINE\Software\Classes\Unknown\shell\OpenWithSetDefaultOn\command]
@="X:\\Windows\\System32\\OpenWith.exe \"%1\""
```

由于本程序未接管`文件属性`-`打开方式`关联，可在注册表中删除以下键值：

```reg
[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\OpenWith]
"OpenWithLauncher"=-
```

## 构建说明

### 环境要求

- Rust 2024 edition
- Windows 10 或更高版本
- MSVC 工具链

### 构建步骤

1. 克隆仓库

```bash
git clone <repository-url>
cd OpenWith
```

2. 构建 Release 版本

```bash
cargo build --release
```

3. 生成的可执行文件位于 `target/release/OpenWith.exe`

### 构建脚本

项目提供了 `build.bat` 脚本，可以直接运行：

```cmd
build.bat
```

## 项目结构

```
OpenWith/
├── src/
│   ├── main.rs       # 程序入口，参数解析和窗口初始化
│   ├── app.rs        # iced 应用状态管理和 UI 渲染
│   ├── registry.rs   # 注册表查询，获取应用列表
│   ├── icon.rs       # 图标提取，Win32 HICON 转 RGBA
│   └── launch.rs    # 进程启动，环境变量展开和命令行处理
├── resources/
│   ├── icon.ico      # 应用程序图标
│   ├── resource.rc   # Windows 资源文件
│   └── OpenWith.exe.manifest
├── Cargo.toml
└── build.rs
```

## 技术栈

- **GUI 框架**: [iced](https://github.com/iced-rs/iced) - 跨平台的 GUI 库
- **Windows API**: [windows](https://github.com/microsoft/windows-rs) - Microsoft 官方 Windows API 绑定
- **文件对话框**: [native-dialog](https://github.com/bjg/native-dialog-rs) - 原生文件选择对话框
- **资源嵌入**: [embed-resource](https://github.com/nabijaczleweli/embed-resource) - 嵌入 Windows 资源

## 注册表操作

### 设置默认程序

点击"始终"按钮会将选中的应用设置为文件类型的默认打开程序：

```
HKLM\Software\Classes\.{extension}           → 默认值 = ProgID
HKLM\Software\Classes\{ProgID}              → 默认值 = 应用显示名
HKLM\Software\Classes\{ProgID}\shell\open\command → 默认值 = 命令行
```

### 查询应用列表

程序从以下注册表位置查询关联应用：

1. `HKCR\.{ext}\OpenWithList` - 系统默认应用列表
2. `HKCR\.{ext}\OpenWithProgids` - ProgID 列表
3. `HKCU\...\Explorer\FileExts\.{ext}\OpenWithList` - 用户最近使用

## 许可证

MIT License

## 贡献

欢迎提交 Issue 和 Pull Request！
