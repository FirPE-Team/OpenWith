use anyhow::{bail, Result};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, DIB_RGB_COLORS, HBRUSH, HGDIOBJ,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL, HICON};

/// 从 exe 路径提取 32×32 RGBA 图标。路径中的环境变量（%SystemRoot% 等）会自动展开。
pub fn extract_icon_rgba(exe_path: &str) -> Option<Vec<u8>> {
    let expanded = expand_env(exe_path);
    extract_inner(&expanded).ok()
}

/// 展开路径中的 %VAR% 环境变量
fn expand_env(path: &str) -> String {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let needed = unsafe { ExpandEnvironmentStringsW(windows::core::PCWSTR(wide.as_ptr()), None) };
    if needed == 0 {
        return path.to_owned();
    }
    let mut buf = vec![0u16; needed as usize];
    let written = unsafe {
        ExpandEnvironmentStringsW(
            windows::core::PCWSTR(wide.as_ptr()),
            Some(buf.as_mut_slice()),
        )
    };
    if written == 0 {
        return path.to_owned();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn extract_inner(exe_path: &str) -> Result<Vec<u8>> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut shfi = SHFILEINFOW::default();

    let ret = unsafe {
        SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    let hicon = shfi.hIcon;
    if ret == 0 || hicon.is_invalid() {
        bail!("SHGetFileInfoW failed: {}", exe_path);
    }

    let rgba = render_icon(hicon, 32);
    unsafe {
        let _ = DestroyIcon(hicon);
    }
    rgba
}

/// 用 DrawIconEx 把 HICON 渲染到 32bpp DIB，再转换为 RGBA 字节。
/// DrawIconEx 能正确处理带 alpha 的现代图标和使用 AND mask 的旧式图标。
fn render_icon(hicon: HICON, size: i32) -> Result<Vec<u8>> {
    let hdc = unsafe { CreateCompatibleDC(None) };
    if hdc.is_invalid() {
        bail!("CreateCompatibleDC failed");
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // 负值 = top-down，行顺序与屏幕一致
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [Default::default(); 1],
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let hbm = unsafe { CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) };

    let hbm = match hbm {
        Ok(h) => h,
        Err(e) => {
            unsafe {
                let _ = DeleteDC(hdc);
            }
            bail!("CreateDIBSection failed: {}", e);
        }
    };

    let old = unsafe { SelectObject(hdc, HGDIOBJ(hbm.0)) };

    // DrawIconEx 渲染图标（DIB 初始全零 = 黑色透明背景）
    let draw_ok =
        unsafe { DrawIconEx(hdc, 0, 0, hicon, size, size, 0, None::<HBRUSH>, DI_NORMAL).is_ok() };

    let rgba = if draw_ok && !bits_ptr.is_null() {
        let n = (size * size) as usize;
        let src = unsafe { std::slice::from_raw_parts(bits_ptr as *const u8, n * 4) };

        // Windows DIB 存储为 BGRA，转换为 RGBA
        let mut out = vec![0u8; n * 4];
        for i in 0..n {
            out[i * 4] = src[i * 4 + 2]; // R ← B
            out[i * 4 + 1] = src[i * 4 + 1]; // G
            out[i * 4 + 2] = src[i * 4]; // B ← R
            out[i * 4 + 3] = src[i * 4 + 3]; // A
        }

        // 旧式 AND-mask 图标没有 alpha 通道（所有 A=0），将全部像素设为不透明
        if out.chunks(4).all(|p| p[3] == 0) {
            for chunk in out.chunks_mut(4) {
                chunk[3] = 255;
            }
        }

        Ok(out)
    } else {
        Err(anyhow::anyhow!("DrawIconEx failed or bits_ptr is null"))
    };

    unsafe {
        SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        let _ = DeleteDC(hdc);
    }

    rgba
}
