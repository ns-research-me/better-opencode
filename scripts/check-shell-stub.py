#!/usr/bin/env python3
"""Type-check + unit-test the Tauri shell without GUI libraries.

src-tauri is excluded from the workspace because building it needs
webkit2gtk/gtk (Linux) or MSVC/WebView2 (Windows). That left the
9.7k-line shell uncompiled between Windows CI runs — round 420
found three real compile errors that way (partial moves in
custom_provider_dto, a SamplingParams initializer missing the new
`verbosity` field, a shell test initializer missing new fields).

This script copies src-tauri/src/main.rs into .tmp-build/stubcheck,
strips #[tauri::command] and the generate_handler!/generate_context!
macros, and prepends a stub `tauri` / `tauri_plugin_dialog` /
`tauri_plugin_notification` surface whose signatures mirror the
locked registry sources (tauri 2.13.1, plugin-dialog 2.9.0,
plugin-notification 2.8.1). It then runs `cargo check --all-targets`
and `cargo test` against the real boc-core. It does NOT prove the
real Tauri build: bundling, capabilities, WebView2 and the actual
plugin behaviour are only proven by the Windows CI build.

Usage: python3 scripts/check-shell-stub.py [--check-only]
"""
import pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
STUB = r'''
// ---- round-420 stub Tauri surface (signatures mirrored from tauri 2.13.1 /
// plugin-dialog 2.9.0 / plugin-notification 2.8.1 registry sources) ----
#[derive(Debug)]
pub struct StubError(String);
impl std::fmt::Display for StubError { fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"{}",self.0)} }
impl std::error::Error for StubError {}
pub mod tauri {
    use super::StubError;
    use std::marker::PhantomData;
    #[derive(Clone)] pub struct Image<'a>(PhantomData<&'a ()>);
    #[derive(Clone)] pub struct AppHandle;
    pub struct App;
    impl App { pub fn handle(&self)->&AppHandle{static H:AppHandle=AppHandle;&H} }
    pub struct WebviewWindow;
    impl WebviewWindow {
        pub fn show(&self)->Result<(),StubError>{Ok(())}
        pub fn hide(&self)->Result<(),StubError>{Ok(())}
        pub fn unminimize(&self)->Result<(),StubError>{Ok(())}
        pub fn set_focus(&self)->Result<(),StubError>{Ok(())}
        pub fn is_visible(&self)->Result<bool,StubError>{Ok(false)}
    }
    pub trait Manager<R=()> {
        fn get_webview_window(&self,label:&str)->Option<WebviewWindow>;
    }
    impl Manager for AppHandle { fn get_webview_window(&self,_:&str)->Option<WebviewWindow>{None} }
    pub trait Emitter<R=()> {
        fn emit<S: serde::Serialize+Clone>(&self,event:&str,payload:S)->Result<(),StubError>;
    }
    impl Emitter for AppHandle {
        fn emit<S: serde::Serialize+Clone>(&self,_:&str,_:S)->Result<(),StubError>{Ok(())}
    }
    impl AppHandle {
        pub fn default_window_icon(&self)->Option<&Image<'_>>{None}
        pub fn exit(&self,_:i32){}
    }
    pub struct State<'r,T:Send+Sync>(&'r T);
    impl<'r,T:Send+Sync> std::ops::Deref for State<'r,T>{type Target=T;fn deref(&self)->&T{self.0}}
    pub struct CloseRequestApi;
    impl CloseRequestApi{pub fn prevent_close(&self){}}
    pub enum WindowEvent{CloseRequested{api:CloseRequestApi},Other}
    pub struct Window;
    impl Window{pub fn hide(&self)->Result<(),StubError>{Ok(())}}
    pub struct Builder;
    impl Builder{
        pub fn default()->Self{Builder}
        pub fn plugin<P>(self,_:P)->Self{self}
        pub fn manage<T:Send+Sync+'static>(self,_:T)->Self{self}
        pub fn setup<F:FnOnce(&mut App)->Result<(),Box<dyn std::error::Error>>>(self,_:F)->Self{self}
        pub fn on_window_event<F:Fn(&Window,&WindowEvent)+Send+Sync+'static>(self,_:F)->Self{self}
        pub fn invoke_handler(self,_:())->Self{self}
        pub fn run(self,_:())->Result<(),StubError>{Ok(())}
    }
    pub mod menu{
        use super::{AppHandle,StubError};
        pub struct MenuId(pub String);
        pub struct MenuEvent{pub id:MenuId}
        impl MenuEvent{pub fn id(&self)->&MenuId{&self.id}}
        pub struct Menu;
        pub struct MenuBuilder;
        impl MenuBuilder{
            pub fn new(_:&AppHandle)->Self{MenuBuilder}
            pub fn text<I:Into<MenuId>,S:AsRef<str>>(self,_:I,_:S)->Self{self}
            pub fn separator(self)->Self{self}
            pub fn build(self)->Result<Menu,StubError>{Ok(Menu)}
        }
        impl From<&str> for MenuId{fn from(s:&str)->Self{MenuId(s.to_string())}}
    }
    pub mod tray{
        use super::{menu::{Menu,MenuEvent},AppHandle,Image,StubError};
        #[derive(PartialEq)] pub enum MouseButton{Left,Right,Middle}
        #[derive(PartialEq)] pub enum MouseButtonState{Up,Down}
        pub struct TrayIconId(pub String);
        impl From<&str> for TrayIconId{fn from(s:&str)->Self{TrayIconId(s.to_string())}}
        pub enum TrayIconEvent{Click{id:TrayIconId,position:(f64,f64),rect:(),button:MouseButton,button_state:MouseButtonState}}
        pub struct TrayIcon{app:AppHandle}
        impl TrayIcon{pub fn app_handle(&self)->&AppHandle{&self.app}}
        pub struct TrayIconBuilder;
        impl TrayIconBuilder{
            pub fn with_id<I:Into<TrayIconId>>(_:I)->Self{TrayIconBuilder}
            pub fn tooltip<S:AsRef<str>>(self,_:S)->Self{self}
            pub fn menu(self,_:&Menu)->Self{self}
            pub fn show_menu_on_left_click(self,_:bool)->Self{self}
            pub fn on_menu_event<F:Fn(&AppHandle,MenuEvent)+Sync+Send+'static>(self,_:F)->Self{self}
            pub fn on_tray_icon_event<F:Fn(&TrayIcon,TrayIconEvent)+Sync+Send+'static>(self,_:F)->Self{self}
            pub fn icon(self,_:Image<'_>)->Self{self}
            pub fn build<M>(self,_:&M)->Result<TrayIcon,StubError>{Ok(TrayIcon{app:AppHandle})}
        }
    }
}
pub mod tauri_plugin_dialog{
    use super::tauri::AppHandle;
    use std::path::Path;
    pub struct Plugin; pub fn init()->Plugin{Plugin}
    pub struct FilePath;
    impl FilePath{pub fn as_path(&self)->Option<&Path>{None}}
    pub struct FileDialogBuilder;
    impl FileDialogBuilder{
        pub fn set_title(self,_:impl Into<String>)->Self{self}
        pub fn set_file_name(self,_:impl Into<String>)->Self{self}
        pub fn add_filter(self,_:impl Into<String>,_:&[&str])->Self{self}
        pub fn set_directory<P:AsRef<Path>>(self,_:P)->Self{self}
        pub fn blocking_save_file(self)->Option<FilePath>{None}
        pub fn blocking_pick_folder(self)->Option<FilePath>{None}
    }
    pub struct Dialog;
    impl Dialog{pub fn file(&self)->FileDialogBuilder{FileDialogBuilder}}
    pub trait DialogExt{fn dialog(&self)->Dialog;}
    impl DialogExt for AppHandle{fn dialog(&self)->Dialog{Dialog}}
}
pub mod tauri_plugin_notification{
    use super::{tauri::AppHandle,StubError};
    pub struct Plugin; pub fn init()->Plugin{Plugin}
    pub struct NotificationBuilder;
    impl NotificationBuilder{
        pub fn title(self,_:impl Into<String>)->Self{self}
        pub fn body(self,_:impl Into<String>)->Self{self}
        pub fn show(self)->Result<(),StubError>{Ok(())}
    }
    pub struct Notification;
    impl Notification{pub fn builder(&self)->NotificationBuilder{NotificationBuilder}}
    pub trait NotificationExt{fn notification(&self)->Notification;}
    impl NotificationExt for AppHandle{fn notification(&self)->Notification{Notification}}
}
// ---- end stub ----
'''

def main() -> int:
    src = (ROOT / "src-tauri/src/main.rs").read_text()
    src = src.replace("#[tauri::command]\n", "")
    src = re.sub(r"tauri::generate_handler!\[.*?\]\)", "())", src, flags=re.S)
    src = src.replace("tauri::generate_context!()", "()")
    marker = '#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]'
    assert marker in src, "windows_subsystem attribute not found"
    src = src.replace(marker, marker + "\n" + STUB, 1)
    crate = ROOT / ".tmp-build/stubcheck"
    (crate / "src").mkdir(parents=True, exist_ok=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "stubcheck"\nversion = "0.0.0"\nedition = "2021"\n'
        "[workspace]\n[[bin]]\nname = \"stubcheck\"\npath = \"src/main.rs\"\n"
        "[dependencies]\n"
        'boc-core = { path = "../../crates/core" }\n'
        'serde = { version = "1", features = ["derive"] }\n'
        'serde_json = "1"\n'
        'tokio = { version = "1", features = ["full"] }\n'
        'dirs = "7"\n'
        'reqwest = { version = "0.12", default-features = false, '
        'features = ["json", "stream", "rustls-tls"] }\n'
    )
    (crate / "src/main.rs").write_text(src)
    env = dict(**__import__("os").environ)
    env["CARGO_TARGET_DIR"] = str(ROOT / ".tmp-build/stub-target")
    env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    cmds = [["cargo", "check", "--all-targets"]]
    if "--check-only" not in sys.argv:
        cmds.append(["cargo", "test"])
    for cmd in cmds:
        print("+", " ".join(cmd), f"(in {crate})", flush=True)
        rc = subprocess.run(cmd, cwd=crate, env=env).returncode
        if rc != 0:
            return rc
    print("shell stub check: OK (real Tauri build still proven only by Windows CI)")
    return 0

if __name__ == "__main__":
    sys.exit(main())
