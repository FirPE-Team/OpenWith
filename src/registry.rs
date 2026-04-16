use anyhow::{Context, Result};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CLASSES_ROOT, KEY_QUERY_VALUE,
};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows_registry::{CLASSES_ROOT, CURRENT_USER, LOCAL_MACHINE};

#[derive(Debug, Clone)]
pub struct AppInfo {
    /// 显示名称
    pub name: String,
    /// exe 完整路径（用于提取图标，可能含环境变量，调用时需展开）
    pub exe_path: String,
    /// 注册表中的命令模板（含 %1 / %SystemRoot% 等）
    pub command: String,
    /// ProgID（如有，用于设置默认程序）
    pub prog_id: Option<String>,
}

/// 查询指定扩展名（不含点，如 "txt"）的关联应用列表。
///
/// 查询顺序：
/// 1. 扩展名专属：HKCR\.ext\OpenWithList / OpenWithProgids / 用户 MRU
/// 2. 全局：HKCR\Applications\{exe}\SupportedTypes 中声明支持此扩展名的应用
/// 3. 兜底（前两步均为空）：所有注册的应用（无 NoOpenWith、有 shell\open\command）
pub fn get_apps_for_extension(ext: &str) -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = Vec::new();

    // Phase 1: 扩展名专属注册
    collect_open_with_list(ext, &mut apps);
    collect_open_with_progids(ext, &mut apps);
    collect_user_mru(ext, &mut apps);
    dedup_by_exe(&mut apps);

    // Phase 2: HKCR\Applications 中 SupportedTypes 包含此扩展名的应用
    let ext_dot = format!(".{}", ext);
    collect_applications_by_supported_type(&ext_dot, &mut apps);
    dedup_by_exe(&mut apps);

    // Phase 3: 仍为空则显示全部已注册应用（兜底，对应完全未知的扩展名）
    if apps.is_empty() {
        collect_all_applications(&mut apps);
        dedup_by_exe(&mut apps);
    }

    apps
}

// ─── Phase 1 helpers ────────────────────────────────────────────────────────

fn collect_open_with_list(ext: &str, apps: &mut Vec<AppInfo>) {
    let key = match CLASSES_ROOT.open(&format!(".{}\\OpenWithList", ext)) {
        Ok(k) => k,
        Err(_) => return,
    };
    let exe_names: Vec<String> = match key.keys() {
        Ok(iter) => iter.collect(),
        Err(_) => return,
    };
    for exe_name in exe_names {
        if let Some(info) = resolve_app_from_applications(&exe_name) {
            apps.push(info);
        }
    }
}

fn collect_open_with_progids(ext: &str, apps: &mut Vec<AppInfo>) {
    let key = match CLASSES_ROOT.open(&format!(".{}\\OpenWithProgids", ext)) {
        Ok(k) => k,
        Err(_) => return,
    };
    let prog_ids: Vec<String> = match key.keys() {
        Ok(iter) => iter.collect(),
        Err(_) => return,
    };
    for prog_id in prog_ids {
        if prog_id.is_empty() {
            continue;
        }
        if let Some(info) = resolve_app_from_progid(&prog_id) {
            apps.push(info);
        }
    }
}

fn collect_user_mru(ext: &str, apps: &mut Vec<AppInfo>) {
    let key_path = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{}\\OpenWithList",
        ext
    );
    let key = match CURRENT_USER.open(&key_path) {
        Ok(k) => k,
        Err(_) => return,
    };
    let mru_list = key.get_string("MRUList").unwrap_or_default();
    for ch in mru_list.chars() {
        if let Ok(exe_name) = key.get_string(&ch.to_string()) {
            if !exe_name.is_empty() {
                if let Some(info) = resolve_app_from_applications(&exe_name) {
                    apps.push(info);
                }
            }
        }
    }
}

// ─── Phase 2 helper ─────────────────────────────────────────────────────────

/// 枚举 HKCR\Applications，找出 SupportedTypes 中包含 ext_dot（如 ".xyz"）的应用。
///
/// SupportedTypes 的值以 REG_NONE 或 REG_SZ 存储，用 RegQueryValueExW 直接判断值是否存在，
/// 不依赖值类型，正确处理 REG_NONE。
fn collect_applications_by_supported_type(ext_dot: &str, apps: &mut Vec<AppInfo>) {
    let key = match CLASSES_ROOT.open("Applications") {
        Ok(k) => k,
        Err(_) => return,
    };
    let exe_names: Vec<String> = match key.keys() {
        Ok(iter) => iter.collect(),
        Err(_) => return,
    };

    for exe_name in exe_names {
        if should_exclude(&exe_name) {
            continue;
        }
        // 检查 SupportedTypes 中是否包含此扩展名
        let supported_path = format!("Applications\\{}\\SupportedTypes", exe_name);
        if supported_type_contains(&supported_path, ext_dot) {
            if let Some(info) = resolve_app_from_applications(&exe_name) {
                apps.push(info);
            }
        }
    }
}

/// 用 RegQueryValueExW 检查 HKCR\{key_path} 下是否存在值名为 value_name 的值。
/// 正确处理 REG_NONE（类型化 getter 无法读取 REG_NONE）。
fn supported_type_contains(key_path: &str, value_name: &str) -> bool {
    let wide_path: Vec<u16> = key_path.encode_utf16().chain(std::iter::once(0)).collect();
    let wide_val: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CLASSES_ROOT,
            windows::core::PCWSTR(wide_path.as_ptr()),
            None,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if open_err != ERROR_SUCCESS {
        return false;
    }

    let query_err = unsafe {
        RegQueryValueExW(
            hkey,
            windows::core::PCWSTR(wide_val.as_ptr()),
            None,
            None,
            None,
            None,
        )
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }

    // 同时用小写和大写检查（注册表值名不区分大小写，但 API 是区分大小写的）
    if query_err == ERROR_SUCCESS {
        return true;
    }

    // 部分应用以大写扩展名注册（如 ".TXT"）
    let upper = value_name.to_uppercase();
    if upper != value_name {
        let wide_upper: Vec<u16> = upper.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey2 = HKEY::default();
        if unsafe {
            RegOpenKeyExW(
                HKEY_CLASSES_ROOT,
                windows::core::PCWSTR(wide_path.as_ptr()),
                None,
                KEY_QUERY_VALUE,
                &mut hkey2,
            )
        } == ERROR_SUCCESS
        {
            let q = unsafe {
                RegQueryValueExW(
                    hkey2,
                    windows::core::PCWSTR(wide_upper.as_ptr()),
                    None,
                    None,
                    None,
                    None,
                )
            };
            unsafe {
                let _ = RegCloseKey(hkey2);
            }
            if q == ERROR_SUCCESS {
                return true;
            }
        }
    }

    false
}

// ─── Phase 3 helper ─────────────────────────────────────────────────────────

/// 枚举所有 HKCR\Applications 应用（兜底，用于完全未知的扩展名）。
fn collect_all_applications(apps: &mut Vec<AppInfo>) {
    let key = match CLASSES_ROOT.open("Applications") {
        Ok(k) => k,
        Err(_) => return,
    };
    let exe_names: Vec<String> = match key.keys() {
        Ok(iter) => iter.collect(),
        Err(_) => return,
    };
    for exe_name in exe_names {
        if should_exclude(&exe_name) {
            continue;
        }
        if let Some(info) = resolve_app_from_applications(&exe_name) {
            apps.push(info);
        }
    }
}

// ─── Shared helpers ──────────────────────────────────────────────────────────

/// 判断某个 Applications 子键是否应排除在外。
///
/// - `NoOpenWith`：明确标记不出现在打开方式中
/// - `IsHostApp`：shell 宿主程序（如 explorer.exe），不应出现
fn should_exclude(exe_name: &str) -> bool {
    CLASSES_ROOT
        .open(&format!("Applications\\{}\\NoOpenWith", exe_name))
        .is_ok()
        || CLASSES_ROOT
            .open(&format!("Applications\\{}\\IsHostApp", exe_name))
            .is_ok()
}

/// 从 HKCR\Applications\{exe} 解析应用信息
fn resolve_app_from_applications(exe_name: &str) -> Option<AppInfo> {
    let cmd_path = format!("Applications\\{}\\shell\\open\\command", exe_name);
    let cmd_key = CLASSES_ROOT.open(&cmd_path).ok()?;
    let command = cmd_key.get_string("").ok().filter(|s| !s.is_empty())?;

    let exe_path = extract_exe_from_command(&command);
    if exe_path.is_empty() {
        return None;
    }

    let name = CLASSES_ROOT
        .open(&format!("Applications\\{}\\shell\\open", exe_name))
        .ok()
        .and_then(|k| k.get_string("FriendlyAppName").ok())
        .unwrap_or_else(|| exe_stem(exe_name));

    Some(AppInfo {
        name,
        exe_path,
        command,
        prog_id: None,
    })
}

/// 从 ProgID 解析应用信息
fn resolve_app_from_progid(prog_id: &str) -> Option<AppInfo> {
    let cmd_path = format!("{}\\shell\\open\\command", prog_id);
    let cmd_key = CLASSES_ROOT.open(&cmd_path).ok()?;
    let command = cmd_key.get_string("").ok().filter(|s| !s.is_empty())?;

    let exe_path = extract_exe_from_command(&command);
    if exe_path.is_empty() {
        return None;
    }

    let name = CLASSES_ROOT
        .open(prog_id)
        .ok()
        .and_then(|k| k.get_string("").ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| exe_stem(&exe_path));

    Some(AppInfo {
        name,
        exe_path,
        command,
        prog_id: Some(prog_id.to_owned()),
    })
}

/// 按 exe_path 小写去重（保留先出现的）
fn dedup_by_exe(apps: &mut Vec<AppInfo>) {
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.exe_path.to_lowercase()));
}

/// 从命令行模板中提取 exe 路径
pub fn extract_exe_from_command(command: &str) -> String {
    let trimmed = command.trim();
    if trimmed.starts_with('"') {
        if let Some(end) = trimmed[1..].find('"') {
            return trimmed[1..end + 1].to_owned();
        }
    }
    trimmed.split_whitespace().next().unwrap_or("").to_owned()
}

fn exe_stem(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_owned()
}

/// 设置指定扩展名的默认程序为指定应用
pub fn set_default_app(ext: &str, app: &AppInfo) -> Result<()> {
    let prog_id = app.prog_id.clone().unwrap_or_else(|| {
        let exe_name = std::path::Path::new(&app.exe_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.exe");
        format!("Applications\\{}", exe_name)
    });

    let ext_key = LOCAL_MACHINE
        .create(&format!("Software\\Classes\\.{}", ext))
        .with_context(|| format!("Create HKLM\\Software\\Classes\\.{} failed", ext))?;
    ext_key
        .set_string("", &prog_id)
        .with_context(|| "Write default progid failed")?;

    let progid_key = LOCAL_MACHINE
        .create(&format!("Software\\Classes\\{}", prog_id))
        .with_context(|| format!("Create ProgID key failed: {}", prog_id))?;
    progid_key
        .set_string("", &app.name)
        .with_context(|| "Write display name failed")?;

    let cmd_key = LOCAL_MACHINE
        .create(&format!(
            "Software\\Classes\\{}\\shell\\open\\command",
            prog_id
        ))
        .with_context(|| "Create command key failed")?;
    cmd_key
        .set_string("", &app.command)
        .with_context(|| "Write command failed")?;

    notify_shell_change();
    Ok(())
}

fn notify_shell_change() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}
