//! Achar, abrir e trazer para a frente o programa de um app de música no Windows.
use crate::apps;
use std::{collections::HashMap, ffi::c_void, path::Path, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HWND, LPARAM, WPARAM},
        Storage::Packaging::Appx::GetPackageFamilyName,
        System::{Com::*, Diagnostics::ToolHelp::*, Registry::*, Threading::*},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, w},
};

struct Owned(HANDLE);
impl Drop for Owned { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
fn open(pid: u32) -> Option<Owned> { unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(Owned) } }

/// Caminho completo do programa.
pub fn path(pid: u32) -> Option<String> {
    let p = open(pid)?; let mut buf = [0u16; 1024]; let mut n = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut n).ok()?; }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}
fn family(pid: u32) -> Option<String> {
    let p = open(pid)?; let mut buf = [0u16; 256]; let mut n = buf.len() as u32;
    unsafe { (GetPackageFamilyName(p.0, &mut n, Some(PWSTR(buf.as_mut_ptr()))) == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])) }
}

/// Navegadores Gecko (Firefox, Zen...) registram o hash da pasta de instalação em TaskBarIDs.
fn gecko_dir(id: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut out = HashMap::new();
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(root, w!("SOFTWARE\\Mozilla\\Firefox\\TaskBarIDs"), Some(0), KEY_READ, &mut key) != ERROR_SUCCESS { continue; }
                let (mut idx, mut name, mut data) = (0u32, [0u16; 512], [0u8; 256]);
                loop {
                    let (mut nlen, mut dlen, mut kind) = (name.len() as u32, data.len() as u32, 0u32);
                    let r = RegEnumValueW(key, idx, Some(PWSTR(name.as_mut_ptr())), &mut nlen, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut dlen));
                    if r != ERROR_SUCCESS { break; }
                    if kind == REG_SZ.0 && dlen >= 2 {
                        let dir = String::from_utf16_lossy(&name[..nlen as usize]);
                        let wslice = std::slice::from_raw_parts(data.as_ptr() as *const u16, (dlen as usize) / 2);
                        let end = wslice.iter().position(|&c| c == 0).unwrap_or(wslice.len());
                        let val = String::from_utf16_lossy(&wslice[..end]).to_lowercase();
                        if !val.is_empty() && !dir.is_empty() { out.entry(val).or_insert_with(|| dir.to_lowercase()); }
                    }
                    idx += 1;
                }
                let _ = RegCloseKey(key);
            }
        }
        out
    });
    let base = id.split(';').next().unwrap_or(id).to_lowercase();
    map.get(&base).map(String::as_str)
}

/// O programa `exe` (nome do arquivo ou caminho completo) é o do app `id`?
fn same(id: &str, exe: &str) -> bool {
    let base = id.split(';').next().unwrap_or(id);
    if let Some(dir) = gecko_dir(base) && exe.to_lowercase().starts_with(dir) { return true; }
    let (id, exe) = (apps::stem(base).to_lowercase(), apps::stem(exe).to_lowercase());
    // Firefox e Zen se apresentam por um hash de 16 caracteres hexadecimais
    if id == "308046b0af4a39cb" || id == "e7cf176e110c211b" { return exe == "firefox"; }
    if id == "f0dc299d809b9700" { return exe == "zen"; }
    id == exe || id.rsplit('.').next() == Some(&*exe) || id.split('.').next() == Some(&*exe)
}
/// O processo é do app `id`?
pub fn belongs(id: &str, pid: u32) -> bool {
    match id.split_once('!') { Some((f, _)) => family(pid).is_some_and(|p| p.eq_ignore_ascii_case(f)), None => path(pid).is_some_and(|p| same(id, &p)) }
}
/// Os processos do app, do sistema todo.
pub fn find(id: &str) -> Vec<u32> {
    let mut out = vec![];
    let has_dir = !id.contains('!') && gecko_dir(id).is_some();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Owned) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap.0, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let ok = if id.contains('!') || has_dir { belongs(id, e.th32ProcessID) } else { same(id, &String::from_utf16_lossy(&e.szExeFile[..end])) };
            if ok { out.push(e.th32ProcessID); }
            more = Process32NextW(snap.0, &mut e).is_ok();
        }
    }
    out
}

/// Confere se alguma janela visível do navegador está com o YouTube Music à frente tocando esta faixa (não guarda nem imprime o título).
pub fn has_ytm_window(id: &str, title: &str) -> bool {
    let want = title.trim().to_lowercase();
    if want.is_empty() { return false; }
    let pids = find(id);
    if pids.is_empty() { return false; }
    struct Look<'a> { pids: &'a [u32], want: &'a str, hit: bool }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look); let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if look.pids.contains(&pid) && IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() {
                let mut buf = [0u16; 512];
                let n = GetWindowTextW(h, &mut buf);
                if n > 0 {
                    let low = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
                    if low.contains("youtube music") && low.contains(look.want) {
                        look.hit = true;
                        return false.into();
                    }
                }
            }
        }
        true.into()
    }
    let mut look = Look { pids: &pids, want: &want, hit: false };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut Look as *mut c_void as isize)); }
    look.hit
}

/// A janela principal: a de cima entre as visíveis e com título.
fn window(pids: &[u32]) -> Option<HWND> {
    struct Look<'a> { pids: &'a [u32], found: Option<HWND> }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look); let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if look.pids.contains(&pid) && IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).is_err() { look.found = Some(h); return false.into(); }
        }
        true.into()
    }
    let mut look = Look { pids, found: None };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut Look as *mut c_void as isize)); }
    look.found
}
/// Falso: o app não tem janela à mostra (fechado ou só na bandeja).
pub fn front(id: &str) -> bool {
    let Some(h) = window(&find(id)) else { return false };
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    }
    true
}
/// Aperta o "tocar" do teclado só para este app. Serve enquanto ele ainda não apareceu nos controles de mídia.
pub fn press_play(id: &str) {
    if let Some(h) = window(&find(id)) { unsafe { let _ = PostMessageW(Some(h), WM_APPCOMMAND, WPARAM(h.0 as usize), LPARAM(46 << 16)); } } // APPCOMMAND_MEDIA_PLAY
}

/// Abre um programa, um app da loja (`Editora.App_x!App`) ou um endereço `spotify:`.
pub fn start(target: &str, args: &str, quiet: bool) -> bool {
    let file = if target.contains('!') { format!("shell:AppsFolder\\{target}") } else if target.starts_with("spotify:") || Path::new(target).is_file() { target.to_string() } else { return false };
    let (file, args) = (HSTRING::from(file), HSTRING::from(args));
    // o Windows pede uma linha própria para isto
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, w!("open"), &file, &args, PCWSTR::null(), if quiet { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        if com.is_ok() { CoUninitialize(); }
    });
    true
}
