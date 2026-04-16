use anyhow::{bail, Context, Result};
use windows::core::PWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
};

/// 展开命令模板中的环境变量，替换 %1/%L/%* 为文件路径，然后启动进程。
pub fn launch(command_template: &str, file_path: &str) -> Result<()> {
    // 1. 展开环境变量（%SystemRoot% 等）
    let expanded = expand_env_strings(command_template)
        .with_context(|| "Failed to expand environment variables")?;

    // 2. 替换 %1 / %L / %* 为带引号的文件路径
    let quoted_path = quote_path(file_path);
    let command = substitute_args(&expanded, &quoted_path);

    // 3. CreateProcessW 启动
    create_process_detached(&command)
        .with_context(|| format!("Process failed to start: {}", command))
}

/// 调用 Win32 ExpandEnvironmentStringsW
fn expand_env_strings(s: &str) -> Result<String> {
    let wide_in: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();

    // 先查询需要的缓冲区大小
    let needed =
        unsafe { ExpandEnvironmentStringsW(windows::core::PCWSTR(wide_in.as_ptr()), None) };
    if needed == 0 {
        bail!("ExpandEnvironmentStringsW return 0");
    }

    let mut buf: Vec<u16> = vec![0u16; needed as usize];
    let written = unsafe {
        ExpandEnvironmentStringsW(
            windows::core::PCWSTR(wide_in.as_ptr()),
            Some(buf.as_mut_slice()),
        )
    };
    if written == 0 {
        bail!("ExpandEnvironmentStringsW write failed");
    }

    // 去掉末尾 null
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(String::from_utf16_lossy(&buf[..len]))
}

/// 把文件路径加上双引号（内部的双引号转义为 `\"`）
fn quote_path(path: &str) -> String {
    format!("\"{}\"", path.replace('"', "\\\""))
}

/// 将命令模板中的 %1、%L、%* 替换为实际文件路径参数
fn substitute_args(command: &str, quoted_path: &str) -> String {
    // 先尝试替换带引号的 "%1" / "%L"
    let result = command
        .replace("\"%1\"", quoted_path)
        .replace("\"%L\"", quoted_path)
        .replace("\"%*\"", quoted_path);

    // 再替换不带引号的 %1 / %L / %*
    let result = result
        .replace("%1", quoted_path)
        .replace("%L", quoted_path)
        .replace("%*", quoted_path);

    // 如果命令中没有任何占位符，在末尾追加文件路径
    if result == command {
        format!("{} {}", command.trim_end(), quoted_path)
    } else {
        result
    }
}

/// 用 CreateProcessW 以分离方式启动进程（不继承控制台）
fn create_process_detached(command: &str) -> Result<()> {
    let mut wide_cmd: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();

    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            None,                                        // lpApplicationName（从命令行解析）
            Some(PWSTR(wide_cmd.as_mut_ptr())),          // lpCommandLine
            None,                                        // lpProcessAttributes
            None,                                        // lpThreadAttributes
            false,                                       // bInheritHandles
            CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS, // dwCreationFlags
            None,                                        // lpEnvironment
            None,                                        // lpCurrentDirectory
            &si,
            &mut pi,
        )
        .with_context(|| "CreateProcessW failed")?;

        // 关闭不需要的句柄
        if pi.hProcess != HANDLE::default() {
            let _ = windows::Win32::Foundation::CloseHandle(pi.hProcess);
        }
        if pi.hThread != HANDLE::default() {
            let _ = windows::Win32::Foundation::CloseHandle(pi.hThread);
        }
    }

    Ok(())
}
