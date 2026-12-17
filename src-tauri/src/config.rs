//! 配置：~/Library/Application Support/Lumigloss/config.json（其它平台为对应的配置目录）。

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

pub const APP_NAME: &str = "Lumigloss";

pub fn data_dir() -> PathBuf {
    let d = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_NAME);
    let _ = std::fs::create_dir_all(&d);
    d
}

/// 用户下载的模型（PLaMo 等）放这里；随包附带的模型在 .app 的 Resources 里。
pub fn user_models_dir() -> PathBuf {
    let d = std::env::var("LUMIGLOSS_MODELS").map(PathBuf::from).unwrap_or_else(|_| data_dir().join("models"));
    let _ = std::fs::create_dir_all(&d);
    d
}

static RESOURCE_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_resource_dir(p: PathBuf) {
    let _ = RESOURCE_DIR.set(p);
}

/// 随包附带的资源目录（.app/Contents/Resources/resources）。
pub fn resource_dir() -> PathBuf {
    RESOURCE_DIR.get().cloned().unwrap_or_else(|| PathBuf::from("resources"))
}

/// 在「用户模型目录」和「随包资源目录」里找一个相对路径，返回存在的那个（都不存在时返回用户目录下的路径）。
pub fn find_model_file(rel: &str) -> PathBuf {
    let user = user_models_dir().join(rel);
    if user.exists() {
        return user;
    }
    let bundled = resource_dir().join("models").join(rel);
    if bundled.exists() {
        return bundled;
    }
    user
}

/// ONNX Runtime 动态库：打包后在 Lumigloss.app/Contents/Frameworks 里。
pub fn onnxruntime_path() -> PathBuf {
    if let Ok(p) = std::env::var("LUMIGLOSS_ORT_LIB") {
        return PathBuf::from(p);
    }
    let name = if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" };
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        for p in [dir.join("../Frameworks").join(name), dir.join(name)] {
            if p.exists() {
                return p;
            }
        }
    }
    resource_dir().join(name)
}

pub fn llama_server_path() -> PathBuf {
    if let Ok(p) = std::env::var("LUMIGLOSS_LLAMA_SERVER") {
        return PathBuf::from(p);
    }
    let name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    // 打包后作为 sidecar 放在主程序旁边（macOS：Lumigloss.app/Contents/MacOS/llama-server，已签名）
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let p = dir.join(name);
        if p.exists() {
            return p;
        }
    }
    resource_dir().join("engine").join(name)
}

pub fn defaults() -> Value {
    json!({
        "hotkeys": {
            "selection": "Alt+D",
            "ocr_translate": "Alt+S",
            "formula": "Alt+F",
            "screenshot_copy": "Alt+Shift+S",
            "show_window": ""
        },
        "textproc": { "newline": true, "comments": false, "hyphen": true, "keep_paragraphs": true },
        "lang": { "target": "auto", "primary": "zh-hans", "secondary": "en" },
        "services": {
            "enabled": ["quickmt"],
            "order": ["quickmt", "plamo-3-translate-0.8b"],
            "collapsed": {}
        },
        // 下载源：默认国内镜像 hf-mirror.com（见 models::mirror_order）
        "model": { "preload": true, "idle_unload_min": 0, "mirror": "hf-mirror" },
        // 文字识别引擎：vision = Apple Vision（系统内置），paddle = 百度飞桨 PP-OCRv5 mobile（内置模型），
        // ocria = OCRia-nano-1.5（可选下载）；ocria_license 记录用户同意的 OCRia-nano Model License 版本
        "ocr": { "engine": (if cfg!(target_os = "macos") { "vision" } else { "paddle" }), "ocria_license": "" },
        "ui": {
            "theme": "system", "font_size": 14, "position": "mouse", "width": 460,
            "auto_hide": true, "auto_copy": false,
            "bg": "", "bg_alpha": 0.92, "save_dir": ""
        },
        "formula": { "auto_copy": true },
        "general": { "autostart": false, "first_run": true }
    })
}

fn merge(base: &mut Value, over: &Value) {
    if let (Some(b), Some(o)) = (base.as_object_mut(), over.as_object()) {
        for (k, v) in o {
            match b.get_mut(k) {
                Some(bv) if bv.is_object() && v.is_object() => merge(bv, v),
                _ => {
                    b.insert(k.clone(), v.clone());
                }
            }
        }
    }
}

pub struct Config {
    data: Mutex<Value>,
}

impl Config {
    pub fn load() -> Self {
        let mut v = defaults();
        if let Ok(s) = std::fs::read_to_string(data_dir().join("config.json")) {
            if let Ok(user) = serde_json::from_str::<Value>(&s) {
                merge(&mut v, &user);
            }
        }
        Config { data: Mutex::new(v) }
    }

    pub fn snapshot(&self) -> Value {
        self.data.lock().unwrap().clone()
    }

    pub fn get(&self, section: &str, key: &str) -> Value {
        self.data.lock().unwrap()[section][key].clone()
    }

    pub fn get_bool(&self, section: &str, key: &str) -> bool {
        self.get(section, key).as_bool().unwrap_or(false)
    }

    pub fn get_i64(&self, section: &str, key: &str) -> i64 {
        self.get(section, key).as_i64().unwrap_or(0)
    }

    pub fn get_str(&self, section: &str, key: &str) -> String {
        self.get(section, key).as_str().unwrap_or("").to_string()
    }

    pub fn set(&self, section: &str, key: &str, value: Value) {
        {
            let mut d = self.data.lock().unwrap();
            if !d[section].is_object() {
                d[section] = json!({});
            }
            d[section][key] = value;
        }
        self.save();
    }

    pub fn save(&self) {
        let s = serde_json::to_string_pretty(&*self.data.lock().unwrap()).unwrap_or_default();
        let p = data_dir().join("config.json");
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }

    pub fn textproc(&self) -> crate::textproc::Options {
        let t = self.snapshot()["textproc"].clone();
        let b = |k: &str, d: bool| t[k].as_bool().unwrap_or(d);
        crate::textproc::Options {
            newline: b("newline", true),
            comments: b("comments", false),
            hyphen: b("hyphen", true),
            keep_paragraphs: b("keep_paragraphs", true),
        }
    }
}
