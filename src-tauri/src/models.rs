//! 模型清单与下载器。下载用系统自带的 curl（断点续传 + 国内镜像回退），不引入 TLS 依赖。

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config;

#[derive(Clone, Debug, Serialize)]
pub struct FileSpec {
    pub repo: &'static str,
    /// 固定的版本（提交号）：模型作者更新仓库后，仍下载经过测试、与推理代码匹配的那一版
    pub rev: &'static str,
    pub remote: &'static str,
    pub local: &'static str, // 相对 models 目录
    pub size: u64,
    /// 文件的 SHA-256（小写十六进制）。下载完成后逐个校验，不一致的文件直接丢弃，不会被加载
    pub sha256: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str, // ct2 / llama
    pub files: Vec<FileSpec>,
    pub note: &'static str,
    pub ram: &'static str,
    pub license: &'static str,
    pub badge: &'static str,
    pub colors: [&'static str; 2],
    pub speed: &'static str,
}

impl ModelSpec {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// QuickMT 一个方向的 6 个文件：(远端文件名, 本地路径, 大小, SHA-256)，数据来自 Hugging Face 上固定提交里的文件。
fn qmt(repo: &'static str, rev: &'static str, files: [(&'static str, &'static str, u64, &'static str); 6]) -> Vec<FileSpec> {
    files.into_iter().map(|(remote, local, size, sha256)| FileSpec { repo, rev, remote, local, size, sha256 }).collect()
}

pub fn all() -> Vec<ModelSpec> {
    let mut qfiles = qmt("value-productions/quickmt-en-zh-int8", "338a58f9b61e2cef4a8d30f45553097e71dce608", [
        ("model.bin", "quickmt-en-zh/model.bin", 210_879_388, "de55ed67712aed6ffe3ff23c3e7d1015663bde613ec4536e9a1d6d57e47dfe9e"),
        ("config.json", "quickmt-en-zh/config.json", 223, "66edc5d58ceb812a41b4b784497001f815c35400884f40984b19de29e1bc3d69"),
        ("source_vocabulary.json", "quickmt-en-zh/source_vocabulary.json", 542_122, "3c0b368639ef67a374f38e572fe5a0cb001fc0ec99f16787065258be59179a10"),
        ("target_vocabulary.json", "quickmt-en-zh/target_vocabulary.json", 590_619, "a3ef04026e4342b7ccc88dececdcdddbca0835b087ac2e7a9a54b08c01ff6d9f"),
        ("src.spm.model", "quickmt-en-zh/src.spm.model", 800_955, "c373f1d78753313b0dbc337058bf8450e1fdd6fe662a49e0941affce44ec14c5"),
        ("tgt.spm.model", "quickmt-en-zh/tgt.spm.model", 733_978, "23d03d562fc3f8fe57e497dac0ece4827c254675a80c103fc4bb4040638ceb67"),
    ]);
    qfiles.extend(qmt("value-productions/quickmt-zh-en-int8", "a5e09eaf2bf7dd123c788b4ba530525e0c887418", [
        ("model.bin", "quickmt-zh-en/model.bin", 208_401_549, "0d2febd770738a14bfad064ebccc38a690615ebec29adf877132a4e61371dbe0"),
        ("config.json", "quickmt-zh-en/config.json", 223, "66edc5d58ceb812a41b4b784497001f815c35400884f40984b19de29e1bc3d69"),
        ("source_vocabulary.json", "quickmt-zh-en/source_vocabulary.json", 554_957, "f535f57bbdb306027e9ebbe8d8a41a9f9d3b9465279c903b42de7e50186ad522"),
        ("target_vocabulary.json", "quickmt-zh-en/target_vocabulary.json", 532_214, "578cfc6b44f8e22a8556a19487adbc5b3935ecfaad310bc2dd79ad2b93c5b9f3"),
        ("src.spm.model", "quickmt-zh-en/src.spm.model", 720_056, "56159dc3a8607805f0e3f2cf4c91f37ee221e91fb824ebb362622d22185872cb"),
        ("tgt.spm.model", "quickmt-zh-en/tgt.spm.model", 792_100, "c23dc1aa66b7b98263da867137a7eb41d5e4573984fb100c0b295f3010381823"),
    ]));
    vec![
        ModelSpec {
            id: "quickmt",
            name: "QuickMT 中英互译",
            kind: "ct2",
            files: qfiles,
            note: "基础模型 · 专为中英互译训练的 2 亿参数翻译模型，一段话约 0.1–0.3 秒",
            ram: "约 250–380 MB",
            license: "CC BY 4.0",
            badge: "快",
            colors: ["#34C759", "#0FA36B"],
            speed: "极快",
        },
        ModelSpec {
            id: "plamo-3-translate-0.8b",
            name: "PLaMo 3 Translate 0.8B",
            kind: "llama",
            files: vec![FileSpec {
                repo: "pfnet/plamo-3-translate-0.8b-GGUF",
                rev: "437115d67f543bcf630eac1cdc0735f8cdee4b2e",
                remote: "plamo-3-translate-0.8b-Q4_0.gguf",
                local: "plamo-3-translate-0.8b-Q4_0.gguf",
                size: 547_543_232,
                sha256: "33deed2822f799de4d15bb03bea1ac40efa7d663d9239ee54cc7f65f5ab92917",
            }, FileSpec {
                // PLaMo Community License 第 4 条：向第三方提供模型时须附上许可证。随模型一起下载保存
                repo: "pfnet/plamo-3-translate-0.8b-GGUF",
                rev: "437115d67f543bcf630eac1cdc0735f8cdee4b2e",
                remote: "LICENSE/en",
                local: "plamo-3-translate-0.8b-LICENSE.txt",
                size: 14_585,
                sha256: "0a91796807d0f1641a0543f2ace9a973190d3acd71a6336251988af410d6c2f7",
            }],
            note: if cfg!(target_os = "macos") {
                "大模型翻译，长难句和术语更准确，支持 53 种语言；Apple 芯片上用 Metal GPU 加速"
            } else {
                "大模型翻译，长难句和术语更准确，支持 53 种语言；比基础模型慢，适合对译文要求更高时打开"
            },
            ram: "约 0.8 GB",
            license: "Built with PLaMo · PLaMo Community License（商业使用需向 PFN 登记）",
            badge: "P",
            colors: ["#A78BFA", "#6D4AE8"],
            speed: "较快",
        },
    ]
}

/// OCRia-nano-1.5 文字识别模型的 id。它不是翻译模型，不在 all() 里，只在「设置 → 模型 → 文字识别」里下载。
pub const OCRIA_ID: &str = "ocria-nano";
/// 用户同意的许可证版本：模型或许可证换版本时改这里，用户需要重新确认。
pub const OCRIA_LICENSE_VERSION: &str = "OCRia-nano-1.5@10a92129";
const OCRIA_REPO: &str = "llamaindex/OCRia-nano";
const OCRIA_REV: &str = "10a92129ae8185c0b46404e72b6130b127465824"; // 与 LiteParse 2.26 固定的版本一致

/// OCRia-nano 许可证原文的网页地址：用当前首选的下载源（默认国内镜像），国内网络也能打开。
pub fn ocria_license_url(mirror: &str) -> String {
    format!("{}/{OCRIA_REPO}/blob/{OCRIA_REV}/LICENSE", mirror_order(mirror)[0])
}

/// OCRia-nano-1.5（LlamaIndex，OCRia-nano Model License）：使用条款有限制，所以不随安装包分发，
/// 用户在设置里阅读并同意许可证后自行下载。只取文字识别部分（检测、路由、四个识别器）。
///   macOS：识别器用 int8 版（Apple 芯片上最快）
///   Windows / Linux：识别器用 u8 版（与 int8 版权重相同；没有 VNNI 指令的 x86 CPU 上 int8 版会掉准确率）
pub fn ocria() -> ModelSpec {
    let mac = cfg!(target_os = "macos");
    #[rustfmt::skip]
    let all: [(&'static str, &'static str, u64, &'static str, Option<bool>); 20] = [
        // (远端文件名, 本地路径, 大小, SHA-256, Some(true)=只在 macOS / Some(false)=只在其它平台)
        ("det.onnx", "ocria-nano/det.onnx", 1_841_589, "d25798f552d3a8f593d569ebfe4abc0b51b4f546e77dc310dbe49148b1efc3a0", None),
        ("det.meta.json", "ocria-nano/det.meta.json", 17, "ada6b3c5de0800eb43fa81dbec714d47cd2a712a22952ef23cf38c805b27350e", None),
        ("router.onnx", "ocria-nano/router.onnx", 159_029, "daccb2e3ce3891b7cb95037ada3861e05fd288d7678d2a1e662d9483e04dd361", None),
        ("rec_latin.onnx", "ocria-nano/rec_latin.onnx", 4_908_333, "98c4d195af6f9926c96ee0d7c87f5d0dea77f9b868ffb5cba79a616fc5483cc8", Some(true)),
        ("rec_latin.u8.onnx", "ocria-nano/rec_latin.u8.onnx", 4_908_333, "298378fdc553584de1567118baae62ee8c14bca676890b7ccf25460098bae1c9", Some(false)),
        ("rec_latin.charset.json", "ocria-nano/rec_latin.charset.json", 5_106, "28750343723775058ac5f5455bca5d23bd31a9f93d887ae70260e3ac029988d0", None),
        ("rec_latin.meta.json", "ocria-nano/rec_latin.meta.json", 36, "955ab1af09fed77c7da9449693e4a1aab79ca50c9fb258a4c431e9acec0e21dd", None),
        ("rec_cjk.onnx", "ocria-nano/rec_cjk.onnx", 5_533_963, "075fc393410aaa706f1230932e83550c20bcb86ef09f6d37711c705befa0997b", Some(true)),
        ("rec_cjk.u8.onnx", "ocria-nano/rec_cjk.u8.onnx", 5_533_963, "343cec3f210499869cd7a3648efc9e096b4dc193fc529f2ca5e1b508e7c46882", Some(false)),
        ("rec_cjk.charset.json", "ocria-nano/rec_cjk.charset.json", 43_274, "0e48eca81c1c0afa5a3e081fdf5fcbdc669e746e7e0a7f264e85ac76c496035b", None),
        ("rec_cjk.meta.json", "ocria-nano/rec_cjk.meta.json", 36, "955ab1af09fed77c7da9449693e4a1aab79ca50c9fb258a4c431e9acec0e21dd", None),
        ("rec_rtl.onnx", "ocria-nano/rec_rtl.onnx", 4_709_843, "ea55848a6f1c75c60a5a6cd4501394bc4679ec8b9fb409f0444ea9e5b0e92fee", Some(true)),
        ("rec_rtl.u8.onnx", "ocria-nano/rec_rtl.u8.onnx", 4_709_843, "76aacac59d1d47f671fbd050cf8205ec85960dc3aede5aa663db662a43715895", Some(false)),
        ("rec_rtl.charset.json", "ocria-nano/rec_rtl.charset.json", 1_876, "8ad9b8f6c1bdc17b42a2351948e84a73c487f5bed7f783bc5e8474efad126a80", None),
        ("rec_rtl.meta.json", "ocria-nano/rec_rtl.meta.json", 35, "1094046ecf470064c93cf757f569691e81f664fb62fbd1cbca0cc8421dd8c488", None),
        ("rec_world.onnx", "ocria-nano/rec_world.onnx", 11_030_166, "196a9a0da8a6503ce5ba6cab2eea6338c06b90ed1788393463cfbc677a341143", Some(true)),
        ("rec_world.u8.onnx", "ocria-nano/rec_world.u8.onnx", 11_030_166, "d0560379fced12ad3ac9a106f7ae8ea5f73367e270112a465a7982c6ec618912", Some(false)),
        ("rec_world.charset.json", "ocria-nano/rec_world.charset.json", 11_602, "ebfd39142cec3f267eda2b81b42966ac9b0f73841a52285770f4db40a016d689", None),
        ("rec_world.meta.json", "ocria-nano/rec_world.meta.json", 36, "955ab1af09fed77c7da9449693e4a1aab79ca50c9fb258a4c431e9acec0e21dd", None),
        // 许可证随模型一起下载，保存在模型目录里
        ("LICENSE", "ocria-nano/LICENSE", 18_676, "e371da791402bf9595ecf02adc455905ae453225a978024b9ebe5da9979b16cd", None),
    ];
    let files = all
        .into_iter()
        .filter(|f| f.4.is_none_or(|m| m == mac))
        .map(|(remote, local, size, sha256, _)| FileSpec { repo: OCRIA_REPO, rev: OCRIA_REV, remote, local, size, sha256 })
        .collect();
    ModelSpec {
        id: OCRIA_ID,
        name: "LlamaIndex OCRia-nano-1.5",
        kind: "ocr",
        files,
        note: "文字识别模型（可选）",
        ram: "约 50–100 MB",
        license: "OCRia-nano Model License（有商业使用限制）",
        badge: "O",
        colors: ["#5AC8FA", "#007AFF"],
        speed: "极快",
    }
}

pub fn get(id: &str) -> Option<ModelSpec> {
    if id == OCRIA_ID {
        return Some(ocria());
    }
    all().into_iter().find(|m| m.id == id)
}

pub fn file_path(f: &FileSpec) -> PathBuf {
    config::find_model_file(f.local)
}

fn file_ok(f: &FileSpec) -> bool {
    let p = file_path(f);
    match std::fs::metadata(&p) {
        Ok(m) => m.len() == f.size,
        Err(_) => false,
    }
}

pub fn is_installed(spec: &ModelSpec) -> bool {
    spec.files.iter().all(file_ok)
}

/// 只删除用户目录里下载的文件（随包附带的只读，不动）。
pub fn remove(spec: &ModelSpec) {
    for f in &spec.files {
        let p = config::user_models_dir().join(f.local);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("part"));
    }
}

pub fn is_bundled(spec: &ModelSpec) -> bool {
    spec.files.iter().all(|f| config::resource_dir().join("models").join(f.local).exists())
}

/// 计算文件的 SHA-256（小写十六进制）。
pub fn sha256_file(p: &std::path::Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// 下载源，第一个是默认首选：国内无法直接访问 Hugging Face，默认先用 hf-mirror.com 镜像。
/// 无论选哪个，失败时都会自动换另一个重试。
const MIRRORS: [(&str, &str); 2] = [("hf-mirror", "https://hf-mirror.com"), ("huggingface", "https://huggingface.co")];

/// 按设置排列下载源："hf-mirror" / "huggingface" 指定首选；"auto" 和其它值按默认顺序（国内镜像优先）。
pub fn mirror_order(pref: &str) -> Vec<&'static str> {
    let mut v: Vec<&str> = MIRRORS.iter().map(|m| m.1).collect();
    if let Some(i) = MIRRORS.iter().position(|m| m.0 == pref) {
        v.swap(0, i);
    }
    v
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub id: String,
    pub done: u64,
    pub total: u64,
    pub speed: f64,
    pub finished: bool,
    pub ok: bool,
    pub msg: String,
}

pub struct Download {
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Download {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
}

/// 在后台线程下载模型缺失的文件；on_progress 在下载线程里调用。
pub fn download(spec: ModelSpec, mirror: String, on_progress: impl Fn(Progress) + Send + 'static) -> Download {
    let cancel = Arc::new(AtomicBool::new(false));
    let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let (c2, ch2) = (cancel.clone(), child.clone());
    std::thread::spawn(move || {
        let todo: Vec<FileSpec> = spec.files.iter().filter(|f| !file_ok(f)).cloned().collect();
        let total: u64 = todo.iter().map(|f| f.size).sum::<u64>().max(1);
        let mut base = 0u64;
        let t0 = Instant::now();
        let id = spec.id.to_string();
        let report = |done: u64, finished: bool, ok: bool, msg: String| {
            let secs = t0.elapsed().as_secs_f64().max(0.001);
            on_progress(Progress { id: id.clone(), done, total, speed: done as f64 / secs, finished, ok, msg });
        };
        for f in todo {
            let dest = config::user_models_dir().join(f.local);
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let part = dest.with_extension("part");
            let mut ok = false;
            let mut last_err = String::from("未知错误");
            for base_url in mirror_order(&mirror) {
                if c2.load(Ordering::SeqCst) {
                    report(base, true, false, "已取消".into());
                    return;
                }
                // 之前中断留下的临时文件比目标还大（例如来自另一个版本）：续传必然失败（HTTP 416），删掉重下
                if std::fs::metadata(&part).map(|m| m.len() >= f.size).unwrap_or(false) {
                    let _ = std::fs::remove_file(&part);
                }
                let url = format!("{base_url}/{}/resolve/{}/{}", f.repo, f.rev, f.remote);
                let mut cmd = Command::new("curl"); // Windows 10 1803 起系统自带 curl.exe
                cmd.args(["-fsSL", "--retry", "2", "--connect-timeout", "10", "-C", "-", "-o"])
                    .arg(&part)
                    .arg(&url)
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                }
                let spawned = cmd.spawn();
                let Ok(c) = spawned else {
                    last_err = "无法运行 curl".into();
                    continue;
                };
                let curl_pid = c.id();
                crate::procs::register(curl_pid); // 退出 Lumigloss 时一并结束下载
                *ch2.lock().unwrap() = Some(c);
                // 轮询文件大小汇报进度
                let status = loop {
                    std::thread::sleep(Duration::from_millis(300));
                    let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                    report(base + have, false, true, String::new());
                    let mut g = ch2.lock().unwrap();
                    match g.as_mut().map(|c| c.try_wait()) {
                        Some(Ok(Some(s))) => {
                            let mut err = String::new();
                            if let Some(mut c) = g.take() {
                                use std::io::Read;
                                if let Some(mut e) = c.stderr.take() {
                                    let _ = e.read_to_string(&mut err);
                                }
                            }
                            break (s.success(), err);
                        }
                        Some(Ok(None)) => continue,
                        _ => break (false, "下载进程异常".into()),
                    }
                };
                crate::procs::unregister(curl_pid);
                if c2.load(Ordering::SeqCst) {
                    report(base, true, false, "已取消".into());
                    return;
                }
                let host = base_url.trim_start_matches("https://");
                if !status.0 {
                    last_err = format!("{host}：{}", status.1.trim().chars().take(160).collect::<String>());
                    if status.1.contains("416") {
                        let _ = std::fs::remove_file(&part);
                    }
                    continue;
                }
                let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                if got != f.size {
                    last_err = format!("{host}：文件大小不符（{got} ≠ {}）", f.size);
                    let _ = std::fs::remove_file(&part);
                    continue;
                }
                // 校验 SHA-256：镜像站或网络传输出错、文件被替换时都会在这里被发现
                match sha256_file(&part) {
                    Ok(h) if h == f.sha256 => {}
                    Ok(h) => {
                        log::warn!("sha256 mismatch for {} from {host}: {h}", f.remote);
                        last_err = format!("{host}：{} 校验失败（SHA-256 不一致），已丢弃", f.remote);
                        let _ = std::fs::remove_file(&part);
                        continue;
                    }
                    Err(e) => {
                        last_err = format!("无法校验 {}：{e}", f.remote);
                        let _ = std::fs::remove_file(&part);
                        continue;
                    }
                }
                if std::fs::rename(&part, &dest).is_ok() {
                    ok = true;
                    base += f.size;
                    break;
                }
            }
            if !ok {
                report(base, true, false, last_err);
                return;
            }
        }
        report(total, true, true, "完成".into());
    });
    Download { cancel, child }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_has_size_and_sha256() {
        for spec in all().into_iter().chain([ocria()]) {
            for f in &spec.files {
                assert!(f.size > 0, "{}: {} 没有大小", spec.id, f.remote);
                assert!(f.sha256.len() == 64 && f.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
                    "{}: {} 的 SHA-256 格式不对", spec.id, f.remote);
            }
        }
        // OCRia-nano 每个平台只下载一套识别器，并带上许可证
        let o = ocria();
        assert_eq!(o.files.len(), 16);
        assert!(o.files.iter().any(|f| f.remote == "LICENSE"));
    }

    #[test]
    fn mirror_defaults_to_china_mirror() {
        assert_eq!(mirror_order("auto")[0], "https://hf-mirror.com");
        assert_eq!(mirror_order("hf-mirror")[0], "https://hf-mirror.com");
        assert_eq!(mirror_order("")[0], "https://hf-mirror.com");
        assert_eq!(mirror_order("huggingface"), vec!["https://huggingface.co", "https://hf-mirror.com"]);
        assert!(ocria_license_url("auto").starts_with("https://hf-mirror.com/llamaindex/OCRia-nano/blob/"));
    }

    #[test]
    fn sha256_of_file() {
        let p = std::env::temp_dir().join(format!("lumigloss-sha-{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(p);
    }
}
