//! Browser extensions (WebView2): unpacked extension folders loaded into ULTRA's main profile, e.g. a
//! password manager. WebView2 keeps them installed; `ext.json` remembers each one's folder and the
//! popup page its toolbar button would open (ULTRA opens that in a tab: WebView2 has no toolbar).

use super::{App, UserEvent};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2BrowserExtension, ICoreWebView2Profile7, ICoreWebView2_13};
use webview2_com::{take_pwstr, BrowserExtensionRemoveCompletedHandler, ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};
use windows_core::{Interface, BOOL, HSTRING, PWSTR};
use wry::{WebView, WebViewExtWindows};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Ext {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// The popup page (relative to the extension), "" if it has none.
    pub popup: String,
}

fn profile(v: &WebView) -> Option<ICoreWebView2Profile7> {
    unsafe { v.webview().cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast::<ICoreWebView2Profile7>().ok() }
}

/// What the extension's toolbar button opens: manifest v3 `action`, or v2 `browser_action`.
pub fn popup_of(folder: &Path) -> String {
    let m: Value = std::fs::read_to_string(folder.join("manifest.json")).ok().and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    let p = m["action"]["default_popup"].as_str().or(m["browser_action"]["default_popup"].as_str()).unwrap_or("");
    p.trim_start_matches('/').chars().filter(|c| !c.is_control()).take(300).collect()
}

fn info(e: &ICoreWebView2BrowserExtension) -> (String, String, bool) {
    unsafe {
        let (mut id, mut name, mut on) = (PWSTR::null(), PWSTR::null(), BOOL(0));
        let _ = e.Id(&mut id);
        let _ = e.Name(&mut name);
        let _ = e.IsEnabled(&mut on);
        (take_pwstr(id), take_pwstr(name), on.as_bool())
    }
}

fn path(data: &Path) -> std::path::PathBuf {
    data.join("ext.json")
}

pub fn load(data: &Path) -> Vec<Ext> {
    std::fs::read_to_string(path(data)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(data: &Path, list: &[Ext]) {
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(path(data), s);
    }
}

impl App {
    pub(super) fn ext_cmd(&mut self, cmd: &str, arg: &Value) {
        match cmd {
            "extlist" => self.ext_list(),
            "extadd" => {
                use tao::platform::windows::WindowExtWindows;
                if let Some(dir) = crate::slideshow::pick_folder(self.window.hwnd() as isize) {
                    self.ext_add(&dir);
                }
            }
            // Test builds: add a folder without the picker.
            "extaddpath" if crate::edition::TEST_SWITCHES => self.ext_add(arg.as_str().unwrap_or("")),
            "extremove" => {
                let id = arg.as_str().unwrap_or("").to_string();
                let Some(p) = profile(&self.ui) else { return };
                let proxy = self.proxy.clone();
                let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
                    let Some(list) = list else { return Ok(()) };
                    let mut n = 0u32;
                    unsafe {
                        let _ = list.Count(&mut n);
                        for k in 0..n {
                            let Ok(e) = list.GetValueAtIndex(k) else { continue };
                            if info(&e).0 == id {
                                let (proxy, id) = (proxy.clone(), id.clone());
                                let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                                    let _ = proxy.send_event(UserEvent::Ext(match r {
                                        Ok(()) => json!({ "removed": id }),
                                        Err(e) => json!({ "error": e.message().to_string() }),
                                    }));
                                    Ok(())
                                }));
                                let _ = e.Remove(&done);
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = p.GetBrowserExtensions(&h);
                }
            }
            "extopen" => {
                let id = arg.as_str().unwrap_or("");
                let list = load(&self.data_dir);
                match list.iter().find(|e| e.id == id || e.name.eq_ignore_ascii_case(id)) {
                    Some(e) if !e.popup.is_empty() => {
                        let url = format!("chrome-extension://{}/{}", e.id, e.popup);
                        self.new_tab(url, e.name.clone(), true);
                    }
                    Some(e) => self.toast(&format!("{} has no page to open", e.name)),
                    None => self.toast("no extension by that name"),
                }
            }
            _ => {}
        }
    }

    fn ext_add(&mut self, dir: &str) {
        let folder = Path::new(dir);
        if !folder.join("manifest.json").is_file() {
            return self.toast("that folder isn't an unpacked extension (no manifest.json in it)");
        }
        let Some(p) = profile(&self.ui) else { return self.toast("extensions need a newer WebView2") };
        let (proxy, dir2, popup) = (self.proxy.clone(), dir.to_string(), popup_of(folder));
        let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| {
            let v = match (r, e) {
                (Ok(()), Some(e)) => {
                    let (id, name, _) = info(&e);
                    json!({ "added": { "id": id, "name": name, "folder": dir2, "popup": popup } })
                }
                (Err(e), _) => json!({ "error": e.message().to_string() }),
                _ => json!({ "error": "it didn't load" }),
            };
            let _ = proxy.send_event(UserEvent::Ext(v));
            Ok(())
        }));
        unsafe {
            if let Err(e) = p.AddBrowserExtension(&HSTRING::from(dir), &h) {
                self.toast(&format!("couldn't add it: {}", e.message()));
            }
        }
    }

    /// What WebView2 has installed, with the folders and popups ULTRA remembers, to the settings.
    fn ext_list(&mut self) {
        let Some(p) = profile(&self.ui) else { return };
        let proxy = self.proxy.clone();
        let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            if let Some(list) = list {
                let mut n = 0u32;
                unsafe {
                    let _ = list.Count(&mut n);
                    for k in 0..n {
                        if let Ok(e) = list.GetValueAtIndex(k) {
                            let (id, name, on) = info(&e);
                            out.push(json!({ "id": id, "name": name, "on": on }));
                        }
                    }
                }
            }
            let _ = proxy.send_event(UserEvent::Ext(json!({ "list": out })));
            Ok(())
        }));
        unsafe {
            let _ = p.GetBrowserExtensions(&h);
        }
    }

    pub(super) fn ext_event(&mut self, v: Value) {
        let mut list = load(&self.data_dir);
        if let Some(a) = v.get("added") {
            let e: Ext = serde_json::from_value(a.clone()).unwrap_or_default();
            self.toast(&format!("added {}", e.name));
            list.retain(|x| x.id != e.id);
            list.push(e);
            save(&self.data_dir, &list);
            return self.ext_list();
        }
        if let Some(id) = v["removed"].as_str() {
            list.retain(|x| x.id != id);
            save(&self.data_dir, &list);
            return self.ext_list();
        }
        if let Some(e) = v["error"].as_str() {
            return self.toast(&format!("extension: {e}"));
        }
        if let Some(installed) = v["list"].as_array() {
            // Only the ones added here (WebView2 has a few built-in Microsoft ones).
            let shown: Vec<Value> = installed
                .iter()
                .filter(|x| list.iter().any(|e| Some(e.id.as_str()) == x["id"].as_str()))
                .map(|x| {
                    let id = x["id"].as_str().unwrap_or("");
                    let popup = list.iter().find(|e| e.id == id).map(|e| !e.popup.is_empty()).unwrap_or(false);
                    json!({ "id": id, "name": x["name"], "on": x["on"], "open": popup })
                })
                .collect();
            let _ = self.ui.evaluate_script(&format!("window.ultra && ultra.exts && ultra.exts({})", json!(shown)));
        }
    }
}
