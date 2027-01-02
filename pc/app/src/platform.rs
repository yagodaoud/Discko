//! Cross-platform OS helpers for themes: native file dialogs, image clipboard, trash and config folder.
//! Zero extra third-party crates: uses Win32 COM/Shell on Windows, XDG Desktop Portal (`zbus`) on Linux, `osascript` on macOS.
use std::path::{Path, PathBuf};

use base::tr;

/// Same config folder as `cloud::disk::dirs().0`.
pub fn config_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = var("DISCKO_DATA") {
        return d;
    }
    let home = var("HOME").unwrap_or_else(std::env::temp_dir);
    if cfg!(windows) {
        let base = var("APPDATA").unwrap_or_else(std::env::temp_dir);
        base.join("Discko")
    } else {
        let xdg = var("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        xdg.join("discko")
    }
}

/// Same local cache/runtime folder as `cloud::disk::dirs().1` parent (used for Windows IPC handoff).
#[cfg(windows)]
pub fn local_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("LOCALAPPDATA")
        .or_else(|| var("APPDATA"))
        .unwrap_or_else(std::env::temp_dir)
        .join("Discko")
}

// MARK: - Image Clipboard (`Ctrl+V` paste photo, copy layout guide PNG)

/// Reads an image from the system clipboard (either bitmap image data or a copied image file path).
pub fn grab_clipboard_image() -> Result<Vec<u8>, String> {
    // 1. On Windows, check `CF_HDROP` first (copied image file from Explorer)
    #[cfg(windows)]
    if let Some(bytes) = windows_clipboard_file() {
        return Ok(bytes);
    }

    // 2. Try arboard image data (Windows CF_DIB, Linux X11 image/png, Linux Wayland data-control, macOS)
    let mut cb = arboard::Clipboard::new()
        .map_err(|_| tr("Não consegui ler a área de transferência. Arraste a foto ou use Arquivo.").to_string())?;

    // a file copied in the file manager (some of them don't offer its path as text)
    if let Some(bytes) = cb.get().file_list().ok().and_then(|l| l.first().and_then(|p| read_image_from_text_path(&p.to_string_lossy()))) {
        return Ok(bytes);
    }

    if let Ok(img) = cb.get_image() {
        let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
            .ok_or_else(|| tr("Não consegui abrir essa imagem.").to_string())?;
        return room::pack::encode_png(&rgba);
    }

    // 3. Fallback: copied file URL / path in clipboard text (e.g. file:///... on Linux/macOS)
    if let Ok(text) = cb.get_text() {
        if let Some(bytes) = read_image_from_text_path(&text) {
            return Ok(bytes);
        }
    }

    Err(tr("Copie uma imagem primeiro.").to_string())
}

/// Copies an RGBA image to the system clipboard (used for "Copiar molde").
pub fn copy_clipboard_image(img: &image::RgbaImage) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new()
        .map_err(|_| tr("Não consegui copiar a imagem. Salve o molde como PNG.").to_string())?;
    let data = arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    };
    cb.set_image(data)
        .map_err(|_| tr("Não consegui copiar a imagem. Salve o molde como PNG.").to_string())
}

/// Copies UTF-8 text to the system clipboard.
pub fn copy_clipboard_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_string()).map_err(|e| e.to_string())
}

/// Opens a folder in the OS file manager (Explorer, xdg-open, Finder).
pub fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
}

fn read_image_from_text_path(text: &str) -> Option<Vec<u8>> {
    let first = text.lines().next()?.trim();
    let p = if let Some(rest) = first.strip_prefix("file://") {
        let stripped = rest.strip_prefix("localhost").unwrap_or(rest);
        PathBuf::from(percent_decode(stripped))
    } else if first.starts_with('/') || (first.len() > 3 && first.as_bytes()[1] == b':') {
        PathBuf::from(first.trim_matches('"'))
    } else {
        return None;
    };
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff") {
        return None;
    }
    let meta = std::fs::metadata(&p).ok()?;
    if meta.is_file() && meta.len() > 0 && meta.len() <= 50 << 20 {
        std::fs::read(&p).ok()
    } else {
        None
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(windows)]
fn windows_clipboard_file() -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::{
        System::{DataExchange::*, Memory::*},
        UI::Shell::{DragQueryFileW, HDROP},
    };
    const CF_HDROP: u32 = 15;
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let res = (|| -> Option<Vec<u8>> {
            let h = GetClipboardData(CF_HDROP).ok()?;
            let hdrop = HDROP(h.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            if count == 0 {
                return None;
            }
            let len = DragQueryFileW(hdrop, 0, None);
            if len == 0 {
                return None;
            }
            let mut buf = vec![0u16; len as usize + 1];
            DragQueryFileW(hdrop, 0, Some(&mut buf));
            let path = PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize]));
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff") {
                return None;
            }
            let meta = std::fs::metadata(&path).ok()?;
            if meta.is_file() && meta.len() > 0 && meta.len() <= 50 << 20 {
                std::fs::read(&path).ok()
            } else {
                None
            }
        })();
        let _ = CloseClipboard();
        let _ = GlobalLock; // keeps System_Memory used
        res
    }
}

// MARK: - Native File Dialogs (run on a worker thread so egui never freezes)

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum DialogKind {
    PickImage,
    PickThemeFile,
    PickThemeFolder,
    SaveTheme(String),
    SavePng(String),
}

pub fn run_dialog(kind: DialogKind) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        windows_dialog(kind)
    }
    #[cfg(target_os = "linux")]
    {
        linux_dialog(kind)
    }
    #[cfg(target_os = "macos")]
    {
        macos_dialog(kind)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = kind;
        None
    }
}

/// Our window, if it is the one in front (it was just clicked). As the owner, it keeps the dialog above it.
#[cfg(windows)]
fn own_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let front = GetForegroundWindow();
        let mut process = 0;
        GetWindowThreadProcessId(front, Some(&mut process));
        (process == std::process::id()).then_some(front)
    }
}

#[cfg(windows)]
fn windows_dialog(kind: DialogKind) -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    };
    use windows::core::{HSTRING, PCWSTR};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let owner = own_window();
        match kind {
            DialogKind::SaveTheme(default_name) => {
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let n = HSTRING::from("Discko Theme (*.disckotheme)");
                let s = HSTRING::from("*.disckotheme");
                let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }];
                let _ = d.SetFileTypes(&filters);
                let def_ext = HSTRING::from("disckotheme");
                let _ = d.SetDefaultExtension(&def_ext);
                let fname = HSTRING::from(default_name);
                let _ = d.SetFileName(&fname);
                if d.Show(owner).is_ok() {
                    let item = d.GetResult().ok()?;
                    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                    let path = PathBuf::from(pw.to_string().ok()?);
                    CoTaskMemFree(Some(pw.0 as _));
                    return Some(path);
                }
                None
            }
            DialogKind::SavePng(default_name) => {
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let n = HSTRING::from("PNG (*.png)");
                let s = HSTRING::from("*.png");
                let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }];
                let _ = d.SetFileTypes(&filters);
                let def_ext = HSTRING::from("png");
                let _ = d.SetDefaultExtension(&def_ext);
                let fname = HSTRING::from(default_name);
                let _ = d.SetFileName(&fname);
                if d.Show(owner).is_ok() {
                    let item = d.GetResult().ok()?;
                    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                    let path = PathBuf::from(pw.to_string().ok()?);
                    CoTaskMemFree(Some(pw.0 as _));
                    return Some(path);
                }
                None
            }
            DialogKind::PickThemeFolder => {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let opts = d.GetOptions().unwrap_or_default();
                let _ = d.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
                if d.Show(owner).is_ok() {
                    let item = d.GetResult().ok()?;
                    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                    let path = PathBuf::from(pw.to_string().ok()?);
                    CoTaskMemFree(Some(pw.0 as _));
                    return Some(path);
                }
                None
            }
            DialogKind::PickImage | DialogKind::PickThemeFile => {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let (n, s) = if matches!(kind, DialogKind::PickImage) {
                    (HSTRING::from("Images (*.png;*.jpg;*.jpeg;*.webp)"), HSTRING::from("*.png;*.jpg;*.jpeg;*.webp"))
                } else {
                    (HSTRING::from("Discko Theme (*.disckotheme;*.zip)"), HSTRING::from("*.disckotheme;*.zip"))
                };
                let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }];
                let _ = d.SetFileTypes(&filters);
                let opts = d.GetOptions().unwrap_or_default();
                let _ = d.SetOptions(opts | FOS_FORCEFILESYSTEM);
                if d.Show(owner).is_ok() {
                    let item = d.GetResult().ok()?;
                    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                    let path = PathBuf::from(pw.to_string().ok()?);
                    CoTaskMemFree(Some(pw.0 as _));
                    return Some(path);
                }
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_dialog(kind: DialogKind) -> Option<PathBuf> {
    if let Some(p) = linux_portal_dialog(&kind) {
        return Some(p);
    }
    linux_cli_dialog(&kind)
}

#[cfg(target_os = "linux")]
fn linux_portal_dialog(kind: &DialogKind) -> Option<PathBuf> {
    use std::collections::HashMap;
    use zbus::{
        Array, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant, block_on,
        connection::Builder,
        export::futures_core::Stream,
        message::Type,
    };

    let res: zbus::Result<Option<PathBuf>> = block_on(async {
        let con = Builder::session().build().await?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
            & 0xffff_ffff;
        let token = format!("discko_{}_{nanos}", std::process::id());
        let unique = con
            .unique_name()
            .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let expected_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{token}");
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .member("Response")
            .path(expected_path.as_str())
            .build()?;
        let mut stream = MessageStream::for_match_rule(rule, &con, None).await?;

        let mut opts: HashMap<&str, Variant<'_>> = HashMap::new();
        opts.insert("handle_token", Variant::from(token.as_str()));
        let (method, title) = match kind {
            DialogKind::PickImage => ("OpenFile", tr("Escolher arquivo")),
            DialogKind::PickThemeFile => ("OpenFile", tr("Abrir tema")),
            DialogKind::PickThemeFolder => {
                opts.insert("directory", Variant::from(true));
                ("OpenFile", tr("Abrir pasta"))
            }
            DialogKind::SaveTheme(name) => {
                opts.insert("current_name", Variant::from(name.as_str()));
                ("SaveFile", tr("Exportar"))
            }
            DialogKind::SavePng(name) => {
                opts.insert("current_name", Variant::from(name.as_str()));
                ("SaveFile", tr("Salvar molde PNG"))
            }
        };

        let _handle: OwnedObjectPath = con
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.FileChooser"),
                method,
                &("", title, opts),
            )
            .await?
            .body()
            .deserialize()?;

        let msg = std::future::poll_fn(|cx| std::pin::Pin::new(&mut stream).poll_next(cx)).await;
        let Some(Ok(msg)) = msg else { return Ok(None) };
        let (code, results): (u32, HashMap<String, OwnedVariant>) = msg.body().deserialize()?;
        if code != 0 {
            return Ok(None);
        }
        let first_uri = results.get("uris").and_then(|v| {
            <&Array>::try_from(v)
                .ok()
                .and_then(|a| a.iter().find_map(|x| <&str>::try_from(x).ok()))
                .map(str::to_string)
        });
        let Some(uri) = first_uri else { return Ok(None) };
        let Some(path) = uri.strip_prefix("file://").map(percent_decode) else { return Ok(None) };
        Ok(Some(PathBuf::from(path)))
    });
    res.ok().flatten()
}

#[cfg(target_os = "linux")]
fn linux_cli_dialog(kind: &DialogKind) -> Option<PathBuf> {
    use std::process::Command;
    // Fallback to zenity or kdialog if xdg-desktop-portal is unavailable
    let out = match kind {
        DialogKind::PickImage => Command::new("zenity")
            .args(["--file-selection", "--file-filter=Images | *.png *.jpg *.jpeg *.webp"])
            .output()
            .ok(),
        DialogKind::PickThemeFile => Command::new("zenity")
            .args(["--file-selection", "--file-filter=Discko Theme | *.disckotheme *.zip"])
            .output()
            .ok(),
        DialogKind::PickThemeFolder => Command::new("zenity")
            .args(["--file-selection", "--directory"])
            .output()
            .ok(),
        DialogKind::SaveTheme(name) | DialogKind::SavePng(name) => Command::new("zenity")
            .args(["--file-selection", "--save", "--confirm-overwrite", &format!("--filename={name}")])
            .output()
            .ok(),
    }?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    let line = s.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

#[cfg(target_os = "macos")]
fn macos_dialog(kind: DialogKind) -> Option<PathBuf> {
    use std::process::Command;
    let script = match kind {
        DialogKind::PickImage => r#"POSIX path of (choose file of type {"public.image"})"#.to_string(),
        DialogKind::PickThemeFile => r#"POSIX path of (choose file of type {"disckotheme", "zip"})"#.to_string(),
        DialogKind::PickThemeFolder => r#"POSIX path of (choose folder)"#.to_string(),
        DialogKind::SaveTheme(n) | DialogKind::SavePng(n) => {
            let safe = n.replace('"', "");
            format!(r#"POSIX path of (choose file name default name "{safe}")"#)
        }
    };
    let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    let line = s.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

// MARK: - Move theme folder to OS Trash

pub fn trash_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::*;
        use windows::core::PCWSTR;
        // Double null-terminated path list required by SHFileOperationW
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        wide.push(0);
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(wide.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
            ..Default::default()
        };
        let code = unsafe { SHFileOperationW(&mut op) };
        if code == 0 {
            Ok(())
        } else {
            std::fs::remove_dir_all(path).map_err(|e| e.to_string())
        }
    }
    #[cfg(target_os = "linux")]
    {
        // FreeDesktop Trash spec (~/.local/share/Trash/{files,info})
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .ok_or_else(|| "no home dir".to_string())?
            .join("Trash");
        let files_dir = base.join("files");
        let info_dir = base.join("info");
        if std::fs::create_dir_all(&files_dir).is_ok() && std::fs::create_dir_all(&info_dir).is_ok() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("tema");
            let mut target_name = name.to_string();
            let mut n = 1usize;
            while files_dir.join(&target_name).exists() {
                target_name = format!("{name}.{n}");
                n += 1;
            }
            let now = {
                let mut t: libc::time_t = 0;
                let mut tm: libc::tm = unsafe { std::mem::zeroed() };
                unsafe {
                    libc::time(&mut t);
                    libc::localtime_r(&t, &mut tm);
                }
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    tm.tm_year + 1900,
                    tm.tm_mon + 1,
                    tm.tm_mday,
                    tm.tm_hour,
                    tm.tm_min,
                    tm.tm_sec
                )
            };
            let info = format!("[Trash Info]\nPath={}\nDeletionDate={now}\n", path.display());
            if std::fs::write(info_dir.join(format!("{target_name}.trashinfo")), info).is_ok()
                && std::fs::rename(path, files_dir.join(&target_name)).is_ok()
            {
                return Ok(());
            }
        }
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("tema");
            let mut dst = home.join(".Trash").join(name);
            let mut n = 1usize;
            while dst.exists() {
                dst = home.join(".Trash").join(format!("{name} {n}"));
                n += 1;
            }
            if std::fs::rename(path, &dst).is_ok() {
                return Ok(());
            }
        }
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
}
