//! 翻译引擎。每个模型是一个独立的「服务」，各自一个工作线程，结果互不阻塞。
//!
//! - QuickMT：CTranslate2 + SentencePiece，进程内运行，中英互译，极快。
//! - PLaMo：管理内置的 llama-server 进程（macOS 上用 Metal），流式输出。

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::{self, Config};
use crate::models::{self, ModelSpec};
use crate::textproc;

pub const UNSUPPORTED: &str = "unsupported";
pub const NOT_INSTALLED: &str = "not_installed";
pub const CANCELLED: &str = "cancelled";

static JOB_IDS: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Chunk { sid: String, job: u64, delta: String },
    Done { sid: String, job: u64, ok: bool, msg: String, ms: u64 },
    Status { sid: String, state: String },
}

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

pub fn resolve_target(src: &str, target: &str, primary: &str, secondary: &str) -> String {
    if target != "auto" {
        return target.to_string();
    }
    let same = src == primary || (src.starts_with("zh") && primary.starts_with("zh"));
    if same { secondary } else { primary }.to_string()
}

pub fn default_threads() -> usize {
    static N: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
        // 只用性能核 / 物理核：超线程、能效核参与矩阵运算反而拖慢整体
        let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let n = crate::platform::perf_cores().unwrap_or(logical.div_ceil(2)).min(logical);
        n.clamp(2, 8)
    });
    *N
}

/// 正在运行的「快速模型」任务数。慢模型（PLaMo）会等快模型先出结果，避免抢 CPU 拖慢第一条译文。
static FAST_BUSY: AtomicU64 = AtomicU64::new(0);

#[allow(dead_code)] // src 只在启用 quickmt 时使用
struct Job {
    id: u64,
    text: String,
    src: String,
    tgt: String,
}

enum Msg {
    Job(Job),
    Preload,
    Unload,
}


/// 各模型的具体实现。
trait Backend: Send {
    fn loaded(&self) -> bool;
    fn load(&mut self, threads: usize) -> anyhow::Result<()>;
    fn unload(&mut self);
    /// `alive()` 返回 false 时应尽快停止。
    fn run(&mut self, job: &Job, emit: &dyn Fn(String), alive: &dyn Fn() -> bool) -> anyhow::Result<()>;
}

pub struct Service {
    pub spec: ModelSpec,
    tx: Sender<Msg>,
    latest: Arc<AtomicU64>,
    loaded: Arc<Mutex<bool>>,
    busy: Arc<Mutex<bool>>,
    pub last_used: Arc<Mutex<Instant>>,
    supports: fn(&str, &str) -> bool,
}

impl Service {
    fn spawn(spec: ModelSpec, mut backend: Box<dyn Backend>, _cfg: Arc<Config>, emit: Emit) -> Self {
        let (tx, rx) = channel::<Msg>();
        let latest = Arc::new(AtomicU64::new(0));
        let loaded = Arc::new(Mutex::new(false));
        let busy = Arc::new(Mutex::new(false));
        let last_used = Arc::new(Mutex::new(Instant::now()));
        let supports = if spec.kind == "ct2" { quickmt_supports as fn(&str, &str) -> bool } else { any_supports };
        let (l2, ld2, b2, lu2, sid) = (latest.clone(), loaded.clone(), busy.clone(), last_used.clone(), spec.id.to_string());
        let kind = spec.kind;
        std::thread::Builder::new()
            .name(format!("svc-{sid}"))
            .spawn(move || {
                // 线程数总是自动（性能核 / 物理核心数），不再提供手动设置
                let threads = default_threads;
                let status = |s: &str| emit(Event::Status { sid: sid.clone(), state: s.into() });
                let ensure = |backend: &mut Box<dyn Backend>| -> anyhow::Result<()> {
                    if !backend.loaded() {
                        status("loading");
                        let r = backend.load(threads());
                        *ld2.lock().unwrap() = backend.loaded();
                        status(if r.is_ok() { "ready" } else { "error" });
                        r?;
                    }
                    Ok(())
                };
                for msg in rx {
                    match msg {
                        Msg::Preload => {
                            if let Err(e) = ensure(&mut backend) {
                                log::warn!("{sid} preload failed: {e}");
                            }
                        }
                        Msg::Unload => {
                            backend.unload();
                            *ld2.lock().unwrap() = false;
                            status("unloaded");
                        }
                        Msg::Job(job) => {
                            // 队列里积压的旧任务直接丢弃
                            if l2.load(Ordering::SeqCst) != job.id {
                                emit(Event::Done { sid: sid.clone(), job: job.id, ok: false, msg: CANCELLED.into(), ms: 0 });
                                continue;
                            }
                            *b2.lock().unwrap() = true;
                            let fast = kind == "ct2";
                            if fast {
                                FAST_BUSY.fetch_add(1, Ordering::SeqCst);
                            } else {
                                // 让快模型先跑完（最多等 3 秒）
                                let w = Instant::now();
                                while FAST_BUSY.load(Ordering::SeqCst) > 0 && w.elapsed() < Duration::from_secs(3) {
                                    std::thread::sleep(Duration::from_millis(10));
                                }
                            }
                            let t0 = Instant::now();
                            let alive = || l2.load(Ordering::SeqCst) == job.id;
                            let r = ensure(&mut backend).and_then(|_| {
                                let e = |delta: String| {
                                    if alive() {
                                        emit(Event::Chunk { sid: sid.clone(), job: job.id, delta })
                                    }
                                };
                                if let Some(t) = textproc::glossary(&job.text, &job.src, &job.tgt) {
                                    e(t);
                                    Ok(())
                                } else {
                                    backend.run(&job, &e, &alive)
                                }
                            });
                            let ms = t0.elapsed().as_millis() as u64;
                            let (ok, m) = match r {
                                _ if !alive() => (false, CANCELLED.to_string()),
                                Ok(()) => (true, String::new()),
                                Err(e) => (false, e.to_string()),
                            };
                            if fast {
                                FAST_BUSY.fetch_sub(1, Ordering::SeqCst);
                            }
                            emit(Event::Done { sid: sid.clone(), job: job.id, ok, msg: m, ms });
                            *b2.lock().unwrap() = false;
                            *lu2.lock().unwrap() = Instant::now();
                        }
                    }
                }
            })
            .expect("spawn service thread");
        Service { spec, tx, latest, loaded, busy, last_used, supports }
    }

    pub fn installed(&self) -> bool {
        if self.spec.kind == "ct2" {
            // 英译中在就算可用；中译英缺失时只在用到时提示
            return quickmt_dir_ok("en-zh");
        }
        models::is_installed(&self.spec)
    }

    pub fn loaded(&self) -> bool {
        *self.loaded.lock().unwrap()
    }

    pub fn busy(&self) -> bool {
        *self.busy.lock().unwrap()
    }

    /// 返回 (job_id, 立即失败的原因)。
    pub fn translate(&self, text: &str, src: &str, tgt: &str) -> (u64, Option<&'static str>) {
        let id = JOB_IDS.fetch_add(1, Ordering::SeqCst);
        self.latest.store(id, Ordering::SeqCst);
        if !(self.supports)(src, tgt) {
            return (id, Some(UNSUPPORTED));
        }
        if !self.installed() {
            return (id, Some(NOT_INSTALLED));
        }
        let _ = self.tx.send(Msg::Job(Job { id, text: text.into(), src: src.into(), tgt: tgt.into() }));
        (id, None)
    }

    pub fn cancel(&self) {
        self.latest.store(JOB_IDS.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
    }

    pub fn preload(&self) {
        if self.installed() {
            let _ = self.tx.send(Msg::Preload);
        }
    }

    pub fn unload(&self) {
        self.cancel();
        let _ = self.tx.send(Msg::Unload);
    }
}

fn any_supports(_: &str, _: &str) -> bool {
    true
}

// ============================================================================ QuickMT
pub fn quickmt_direction(src: &str, tgt: &str) -> Option<&'static str> {
    if src == "en" && tgt == "zh-hans" {
        Some("en-zh")
    } else if src.starts_with("zh") && tgt == "en" {
        Some("zh-en")
    } else {
        None
    }
}

fn quickmt_supports(src: &str, tgt: &str) -> bool {
    quickmt_direction(src, tgt).is_some()
}

fn quickmt_dir(d: &str) -> PathBuf {
    config::find_model_file(&format!("quickmt-{d}/model.bin")).parent().unwrap().to_path_buf()
}

fn quickmt_dir_ok(d: &str) -> bool {
    let dir = quickmt_dir(d);
    ["model.bin", "config.json", "source_vocabulary.json", "target_vocabulary.json", "src.spm.model", "tgt.spm.model"]
        .iter()
        .all(|f| dir.join(f).exists())
}

/// 把模型输出拼回段落；英译中时做标点和术语后处理。
pub fn assemble_quickmt(src_text: &str, owners: &[usize], n_paras: usize, outs: Vec<String>, d: &str) -> String {
    let mut by_para: Vec<Vec<String>> = vec![Vec::new(); n_paras];
    for (i, o) in owners.iter().zip(outs) {
        by_para[*i].push(o.trim().to_string());
    }
    let joiner = if d == "en-zh" { "" } else { " " };
    let text = by_para.iter().map(|p| p.join(joiner)).collect::<Vec<_>>().join("\n\n");
    if d == "en-zh" {
        textproc::fix_terms(src_text, &textproc::normalize_zh_punct(&text))
    } else {
        text
    }
}

pub fn sentences_of(text: &str) -> (Vec<String>, Vec<usize>, usize) {
    let mut paras = textproc::split_paragraphs(text);
    if paras.is_empty() {
        paras.push(text.to_string());
    }
    let (mut sents, mut owners) = (Vec::new(), Vec::new());
    for (i, p) in paras.iter().enumerate() {
        let ss = textproc::split_sentences(p);
        if ss.is_empty() {
            sents.push(p.clone());
            owners.push(i);
        }
        for s in ss {
            sents.push(s);
            owners.push(i);
        }
    }
    (sents, owners, paras.len())
}

#[cfg(all(feature = "quickmt", not(feature = "ct2dyn")))]
mod quickmt_impl {
    use super::*;
    use ct2rs::tokenizers::sentencepiece::Tokenizer;
    use ct2rs::{ComputeType, Config as CtConfig, Device, TranslationOptions, Translator};

    #[derive(Default)]
    pub struct QuickMt {
        models: HashMap<&'static str, Translator<Tokenizer>>,
        threads: usize,
    }

    impl QuickMt {
        fn load_dir(&mut self, d: &'static str) -> anyhow::Result<&Translator<Tokenizer>> {
            if !self.models.contains_key(d) {
                if !quickmt_dir_ok(d) {
                    anyhow::bail!("{}模型尚未下载，请在设置中下载", if d == "zh-en" { "中译英" } else { "英译中" });
                }
                let dir = quickmt_dir(d);
                let tok = Tokenizer::from_file(dir.join("src.spm.model"), dir.join("tgt.spm.model"))?;
                let cfg = CtConfig {
                    device: Device::CPU,
                    compute_type: ComputeType::INT8,
                    num_threads_per_replica: self.threads.max(1),
                    ..Default::default()
                };
                let t = Translator::with_tokenizer(&dir, tok, &cfg)?;
                self.models.insert(d, t);
            }
            Ok(&self.models[d])
        }
    }

    impl Backend for QuickMt {
        fn loaded(&self) -> bool {
            self.models.contains_key("en-zh")
        }
        fn load(&mut self, threads: usize) -> anyhow::Result<()> {
            self.threads = threads;
            self.load_dir("en-zh").map(|_| ())  // 中→英第一次用到时再加载
        }
        fn unload(&mut self) {
            self.models.clear();
        }
        fn run(&mut self, job: &Job, emit: &dyn Fn(String), alive: &dyn Fn() -> bool) -> anyhow::Result<()> {
            let d = quickmt_direction(&job.src, &job.tgt).ok_or_else(|| anyhow::anyhow!(UNSUPPORTED))?;
            let (sents, owners, n) = sentences_of(&job.text);
            let tr = self.load_dir(d)?;
            if !alive() {
                return Ok(());
            }
            let opts = TranslationOptions {
                beam_size: 3,
                max_input_length: 512,
                max_decoding_length: 400,
                max_batch_size: 16,
                ..Default::default()
            };
            let res = tr.translate_batch(&sents, &opts, None)?;
            let outs = res.into_iter().map(|(s, _)| s).collect();
            emit(assemble_quickmt(&job.text, &owners, n, outs, d));
            Ok(())
        }
    }
}

// ============================================================================ llama.cpp
/// QuickMT（Windows）：运行时加载 ct2shim → 官方 ctranslate2.dll（Intel MKL / oneDNN）。
/// 分词用 SentencePiece（静态编译进程序）。动态加载失败（缺少运行库等）时只影响翻译，程序照常启动。
#[cfg(feature = "ct2dyn")]
mod quickmt_impl {
    use super::*;
    use sentencepiece::SentencePieceProcessor;
    use std::path::Path;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};

    type NewFn = unsafe extern "C" fn(*const c_char, usize, *mut c_char, usize) -> *mut c_void;
    type FreeFn = unsafe extern "C" fn(*mut c_void);
    type FreeStrFn = unsafe extern "C" fn(*mut c_char);
    type TranslateFn = unsafe extern "C" fn(*mut c_void, *const c_char, usize, usize, usize, usize, *mut *mut c_char, *mut c_char, usize) -> c_int;

    struct Lib {
        _lib: libloading::Library,
        new: NewFn,
        free: FreeFn,
        free_str: FreeStrFn,
        translate: TranslateFn,
    }

    /// ct2shim 的位置：LUMIGLOSS_CT2_SHIM 环境变量，或程序所在目录。
    pub fn shim_path() -> PathBuf {
        if let Ok(p) = std::env::var("LUMIGLOSS_CT2_SHIM") {
            return PathBuf::from(p);
        }
        let name = if cfg!(windows) { "ct2shim.dll" } else { "libct2shim.so" };
        std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name))
    }

    fn lib() -> anyhow::Result<&'static Lib> {
        static LIB: std::sync::OnceLock<Result<Lib, String>> = std::sync::OnceLock::new();
        LIB.get_or_init(|| unsafe {
            let path = shim_path();
            // Windows：LOAD_WITH_ALTERED_SEARCH_PATH，让 ctranslate2.dll 等依赖从 ct2shim.dll 所在目录加载
            #[cfg(windows)]
            let l = libloading::os::windows::Library::load_with_flags(&path, 0x0000_0008).map(libloading::Library::from);
            #[cfg(not(windows))]
            let l = libloading::Library::new(&path);
            let l = l.map_err(|e| format!("无法加载翻译引擎 {}：{e}", path.display()))?;
            let sym = |name: &[u8]| -> Result<*const c_void, String> {
                l.get::<*const c_void>(name).map(|s| *s).map_err(|e| format!("翻译引擎缺少接口：{e}"))
            };
            let (n, f, fs, t) = (sym(b"ct2_new\0")?, sym(b"ct2_free\0")?, sym(b"ct2_free_str\0")?, sym(b"ct2_translate\0")?);
            Ok(Lib {
                new: std::mem::transmute::<*const c_void, NewFn>(n),
                free: std::mem::transmute::<*const c_void, FreeFn>(f),
                free_str: std::mem::transmute::<*const c_void, FreeStrFn>(fs),
                translate: std::mem::transmute::<*const c_void, TranslateFn>(t),
                _lib: l,
            })
        })
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
    }

    fn err_text(buf: &[u8]) -> String {
        CStr::from_bytes_until_nul(buf).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default()
    }

    struct Model {
        handle: *mut c_void,
        enc: SentencePieceProcessor,
        dec: SentencePieceProcessor,
    }

    // 句柄只在翻译线程里使用（Service 的工作线程），CTranslate2 的 Translator 本身也是线程安全的
    unsafe impl Send for Model {}

    impl Drop for Model {
        fn drop(&mut self) {
            if let Ok(l) = lib() {
                unsafe { (l.free)(self.handle) };
            }
        }
    }

    impl Model {
        fn load(dir: &Path, threads: usize) -> anyhow::Result<Self> {
            let l = lib()?;
            // 分词模型由 Rust 读进内存再交给 SentencePiece：它的 C++ 代码在 Windows 上按 ANSI 代码页打开文件，
            // 程序放在含中文的目录里会报「Not found」
            let spm = |name: &str| -> anyhow::Result<SentencePieceProcessor> {
                let bytes = std::fs::read(dir.join(name)).map_err(|e| anyhow::anyhow!("读取 {name} 失败：{e}"))?;
                SentencePieceProcessor::from_serialized_proto(&bytes).map_err(|e| anyhow::anyhow!("{name}：{e}"))
            };
            let (enc, dec) = (spm("src.spm.model")?, spm("tgt.spm.model")?);
            #[cfg(windows)]
            let cdir = CString::new(crate::platform::narrow_path(dir))?;
            #[cfg(not(windows))]
            let cdir = CString::new(dir.to_string_lossy().as_bytes())?;
            let mut err = [0u8; 512];
            let h = unsafe { (l.new)(cdir.as_ptr(), threads, err.as_mut_ptr() as *mut c_char, err.len()) };
            if h.is_null() {
                anyhow::bail!("加载模型失败：{}", err_text(&err));
            }
            Ok(Model { handle: h, enc, dec })
        }

        fn translate(&self, sents: &[String], beam: usize) -> anyhow::Result<Vec<String>> {
            let l = lib()?;
            let mut input = String::new();
            for (i, s) in sents.iter().enumerate() {
                if i > 0 {
                    input.push('\n');
                }
                let pieces = self.enc.encode(s)?;
                for p in pieces {
                    // 词元里不会有空格（被 SentencePiece 换成了 ▁）；保险起见去掉换行
                    input.push_str(&p.piece.replace(['\n', ' '], ""));
                    input.push(' ');
                }
                input.push_str("</s>");
            }
            let cin = CString::new(input)?;
            let mut out: *mut c_char = std::ptr::null_mut();
            let mut err = [0u8; 512];
            let rc = unsafe {
                (l.translate)(self.handle, cin.as_ptr(), beam, 512, 400, 16, &mut out, err.as_mut_ptr() as *mut c_char, err.len())
            };
            if rc != 0 || out.is_null() {
                anyhow::bail!("{}", err_text(&err));
            }
            let text = unsafe { CStr::from_ptr(out).to_string_lossy().into_owned() };
            unsafe { (l.free_str)(out) };
            let mut res = Vec::with_capacity(sents.len());
            for line in text.split('\n').take(sents.len()) {
                let toks: Vec<&str> = line.split(' ').filter(|t| !t.is_empty()).collect();
                res.push(self.dec.decode_pieces(&toks).unwrap_or_default());
            }
            res.resize(sents.len(), String::new());
            Ok(res)
        }
    }

    #[derive(Default)]
    pub struct QuickMt {
        models: HashMap<&'static str, Model>,
        threads: usize,
    }

    impl QuickMt {
        fn load_dir(&mut self, d: &'static str) -> anyhow::Result<&Model> {
            if !self.models.contains_key(d) {
                if !quickmt_dir_ok(d) {
                    anyhow::bail!("{}模型尚未下载，请在设置中下载", if d == "zh-en" { "中译英" } else { "英译中" });
                }
                let t0 = Instant::now();
                let m = Model::load(&quickmt_dir(d), self.threads.max(1))?;
                log::info!("QuickMT {d} loaded in {:?} ({} threads)", t0.elapsed(), self.threads);
                self.models.insert(d, m);
            }
            Ok(&self.models[d])
        }
    }

    impl Backend for QuickMt {
        fn loaded(&self) -> bool {
            self.models.contains_key("en-zh")
        }
        fn load(&mut self, threads: usize) -> anyhow::Result<()> {
            self.threads = threads;
            self.load_dir("en-zh").map(|_| ())
        }
        fn unload(&mut self) {
            self.models.clear();
        }
        fn run(&mut self, job: &Job, emit: &dyn Fn(String), alive: &dyn Fn() -> bool) -> anyhow::Result<()> {
            let d = quickmt_direction(&job.src, &job.tgt).ok_or_else(|| anyhow::anyhow!(UNSUPPORTED))?;
            let (sents, owners, n) = sentences_of(&job.text);
            let m = self.load_dir(d)?;
            if !alive() {
                return Ok(());
            }
            let t0 = Instant::now();
            let outs = m.translate(&sents, 3)?;
            log::info!("QuickMT {d}: {} sentences in {:?}", sents.len(), t0.elapsed());
            emit(assemble_quickmt(&job.text, &owners, n, outs, d));
            Ok(())
        }
    }
}

pub fn plamo_body(text: &str, tgt: &str) -> serde_json::Value {
    let prompt = format!(
        "<|plamo:tag|>dataset<|plamo:msg|>translation<|plamo:tag|>input<|plamo:msg|>{text}\
         <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>{tgt}<|plamo:msg|>"
    );
    let n_predict = ((text.chars().count() as f64) * 2.2).clamp(256.0, 3072.0) as u64;
    serde_json::json!({
        "prompt": prompt, "temperature": 0, "n_predict": n_predict,
        "stop": ["<|plamo:tag|>", "<|plamo:bos|>"], "stream": true, "cache_prompt": true
    })
}

/// 按段落切分；超长段落再按句子聚合，避免小模型漏译。
pub fn chunk_text(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in textproc::split_paragraphs(text) {
        if para.chars().count() <= limit {
            out.push(para);
            continue;
        }
        let mut buf = String::new();
        for s in textproc::split_sentences(&para) {
            if !buf.is_empty() && buf.chars().count() + s.chars().count() > limit {
                out.push(buf.trim().to_string());
                buf.clear();
            }
            if !buf.is_empty() && textproc::cjk_ratio(&s) < 0.5 {
                buf.push(' ');
            }
            buf.push_str(&s);
        }
        if !buf.trim().is_empty() {
            out.push(buf.trim().to_string());
        }
    }
    out
}

#[derive(Default)]
struct Llama {
    child: Option<Child>,
    port: u16,
    /// 每次启动随机生成的访问密钥：llama-server 只监听 127.0.0.1，但浏览器里的网页、本机其它程序
    /// 仍可能访问这个端口；没有密钥的请求会被拒绝（/health 除外）。
    api_key: String,
}

/// 生成 128 位随机访问密钥（十六进制）。
fn random_key() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // 系统随机数不可用时退回到标准库的随机哈希种子（同样来自系统随机源）
        use std::hash::{BuildHasher, Hasher};
        for c in b.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
            c.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Llama {
    fn running(&mut self) -> bool {
        matches!(self.child.as_mut().map(|c| c.try_wait()), Some(Ok(None)))
    }
}

impl Drop for Llama {
    fn drop(&mut self) {
        self.unload();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(18080)
}

impl Backend for Llama {
    fn loaded(&self) -> bool {
        self.child.is_some()
    }
    fn load(&mut self, threads: usize) -> anyhow::Result<()> {
        if self.running() {
            return Ok(());
        }
        self.unload();
        let exe = config::llama_server_path();
        if !exe.exists() {
            anyhow::bail!("找不到推理引擎：{}", exe.display());
        }
        let spec = models::get("plamo-3-translate-0.8b").unwrap();
        let model = models::file_path(&spec.files[0]);
        if !model.exists() {
            anyhow::bail!("模型尚未下载，请在「设置 → 模型」中下载");
        }
        self.port = free_port();
        self.api_key = random_key();
        let log = std::fs::File::create(config::data_dir().join("engine.log"))?;
        let mut cmd = Command::new(&exe);
        cmd.args(["-m"]).arg(&model).args([
            "--host", "127.0.0.1", "--port", &self.port.to_string(), "-c", "4096", "-t", &threads.to_string(),
            "--parallel", "1", "--no-webui",
        ]);
        // 访问密钥通过环境变量传给 llama-server（不出现在命令行参数里，其它用户用 ps 看不到）
        cmd.env("LLAMA_API_KEY", &self.api_key);
        // macOS：全部层放到 Metal GPU；其它平台用 CPU
        cmd.args(["-ngl", if cfg!(target_os = "macos") { "99" } else { "0" }]);
        cmd.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：不弹出控制台窗口
        }
        let child = cmd.spawn()?;
        let pid = child.id();
        crate::procs::register(pid);
        crate::procs::watchdog(pid); // Lumigloss 被强制杀死时也能结束 llama-server
        crate::procs::write_pidfile(&config::data_dir().join("llama-server.pid"), pid);
        self.child = Some(child);
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(90) {
            if !self.running() {
                self.unload();
                anyhow::bail!("推理引擎启动失败，详见 engine.log");
            }
            let ok = http::request(self.port, &self.api_key, "GET", "/health", None, Duration::from_secs(2))
                .ok()
                .filter(|(status, _)| *status == 200)
                .and_then(|(_, mut body)| {
                    let mut s = String::new();
                    std::io::Read::read_to_string(&mut body, &mut s).ok()?;
                    serde_json::from_str::<serde_json::Value>(&s).ok()
                })
                .is_some_and(|v| v["status"] == "ok");
            if ok {
                log::info!("llama-server ready on {} in {:?}", self.port, t0.elapsed());
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        self.unload();
        anyhow::bail!("推理引擎启动超时")
    }
    fn unload(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
            crate::procs::unregister(c.id());
            let _ = std::fs::remove_file(config::data_dir().join("llama-server.pid"));
        }
    }
    fn run(&mut self, job: &Job, emit: &dyn Fn(String), alive: &dyn Fn() -> bool) -> anyhow::Result<()> {
        let mut parts = chunk_text(&job.text, 1200);
        if parts.is_empty() {
            parts.push(job.text.clone());
        }
        for (i, part) in parts.iter().enumerate() {
            if !alive() {
                return Ok(());
            }
            if i > 0 {
                emit("\n\n".into());
            }
            let body = plamo_body(part, &job.tgt).to_string();
            let (status, resp) = http::request(self.port, &self.api_key, "POST", "/completion", Some(&body), Duration::from_secs(180))
                .map_err(|e| anyhow::anyhow!("推理引擎请求失败：{e}"))?;
            if status != 200 {
                anyhow::bail!("推理引擎返回 {status}");
            }
            let reader = BufReader::new(resp);
            let mut started = false;
            for line in reader.lines() {
                if !alive() {
                    return Ok(()); // 丢弃响应即断开连接，llama-server 会停止生成
                }
                let line = line?;
                let Some(data) = line.trim().strip_prefix("data:") else { continue };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(data.trim()) else { continue };
                let mut delta = v["content"].as_str().unwrap_or("").to_string();
                if !started {
                    delta = delta.trim_start().to_string();
                    started = !delta.is_empty();
                }
                if !delta.is_empty() {
                    emit(delta);
                }
                if v["stop"].as_bool().unwrap_or(false) {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// 极简 HTTP/1.1 客户端：只用来和本机的 llama-server 通信（明文、短连接、支持 chunked 流式响应）。
mod http {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    pub struct Body {
        reader: BufReader<TcpStream>,
        chunked: bool,
        remaining: usize,
        done: bool,
    }

    pub fn request(port: u16, api_key: &str, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> std::io::Result<(u16, Body)> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        s.set_read_timeout(Some(timeout))?;
        s.set_nodelay(true)?;
        let b = body.unwrap_or("");
        write!(
            s,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAuthorization: Bearer {api_key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}",
            b.len()
        )?;
        let mut r = BufReader::new(s);
        let mut line = String::new();
        r.read_line(&mut line)?;
        let status = line.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
        let mut chunked = false;
        loop {
            line.clear();
            if r.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
                break;
            }
            let l = line.to_ascii_lowercase();
            if l.starts_with("transfer-encoding:") && l.contains("chunked") {
                chunked = true;
            }
        }
        Ok((status, Body { reader: r, chunked, remaining: 0, done: false }))
    }

    impl Read for Body {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.chunked {
                return self.reader.read(buf);
            }
            if self.done {
                return Ok(0);
            }
            if self.remaining == 0 {
                let mut line = String::new();
                loop {
                    line.clear();
                    if self.reader.read_line(&mut line)? == 0 {
                        self.done = true;
                        return Ok(0);
                    }
                    if !line.trim().is_empty() {
                        break; // 跳过上一个分块末尾的 CRLF
                    }
                }
                let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
                if size == 0 {
                    self.done = true;
                    return Ok(0);
                }
                self.remaining = size;
            }
            let n = buf.len().min(self.remaining);
            let got = self.reader.read(&mut buf[..n])?;
            if got == 0 {
                self.done = true;
            }
            self.remaining -= got;
            Ok(got)
        }
    }
}

// ============================================================================ 管理器
pub struct Engine {
    pub cfg: Arc<Config>,
    pub services: HashMap<&'static str, Service>,
}

impl Engine {
    pub fn new(cfg: Arc<Config>, emit: Emit) -> Self {
        let mut services = HashMap::new();
        for spec in models::all() {
            let backend: Box<dyn Backend> = match spec.kind {
                #[cfg(any(feature = "quickmt", feature = "ct2dyn"))]
                "ct2" => Box::new(quickmt_impl::QuickMt::default()),
                #[cfg(not(any(feature = "quickmt", feature = "ct2dyn")))]
                "ct2" => Box::new(Disabled),
                _ => Box::new(Llama::default()),
            };
            let id = spec.id;
            services.insert(id, Service::spawn(spec, backend, cfg.clone(), emit.clone()));
        }
        Engine { cfg, services }
    }

    pub fn order(&self) -> Vec<String> {
        let mut order: Vec<String> = self.cfg.get("services", "order").as_array().cloned().unwrap_or_default()
            .into_iter().filter_map(|v| v.as_str().map(String::from)).filter(|s| self.services.contains_key(s.as_str())).collect();
        for m in models::all() {
            if !order.iter().any(|o| o == m.id) {
                order.push(m.id.to_string());
            }
        }
        order
    }

    pub fn enabled(&self) -> Vec<&Service> {
        let en: Vec<String> = self.cfg.get("services", "enabled").as_array().cloned().unwrap_or_default()
            .into_iter().filter_map(|v| v.as_str().map(String::from)).collect();
        let mut out: Vec<&Service> = self.order().iter()
            .filter(|id| en.contains(id))
            .filter_map(|id| self.services.get(id.as_str()))
            .collect();
        if out.is_empty() {
            out.push(&self.services["quickmt"]);
        }
        out
    }

    pub fn preload(&self) {
        for s in self.enabled() {
            s.preload();
        }
    }

    pub fn cancel_all(&self) {
        for s in self.services.values() {
            s.cancel();
        }
    }

    pub fn unload_disabled(&self) {
        let on: Vec<&str> = self.enabled().iter().map(|s| s.spec.id).collect();
        for (id, s) in &self.services {
            if !on.contains(id) && s.loaded() {
                s.unload();
            }
        }
    }

    pub fn idle_check(&self) {
        let mins = self.cfg.get_i64("model", "idle_unload_min");
        if mins <= 0 {
            return;
        }
        for s in self.services.values() {
            if s.loaded() && !s.busy() && s.last_used.lock().unwrap().elapsed() > Duration::from_secs(mins as u64 * 60) {
                s.unload();
            }
        }
    }

    pub fn shutdown(&self) {
        for s in self.services.values() {
            s.unload();
        }
    }
}

#[cfg(not(any(feature = "quickmt", feature = "ct2dyn")))]
struct Disabled;

#[cfg(not(any(feature = "quickmt", feature = "ct2dyn")))]
impl Backend for Disabled {
    fn loaded(&self) -> bool {
        false
    }
    fn load(&mut self, _: usize) -> anyhow::Result<()> {
        anyhow::bail!("此版本未包含 QuickMT")
    }
    fn unload(&mut self) {}
    fn run(&mut self, _: &Job, _: &dyn Fn(String), _: &dyn Fn() -> bool) -> anyhow::Result<()> {
        anyhow::bail!("此版本未包含 QuickMT")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction() {
        assert_eq!(quickmt_direction("en", "zh-hans"), Some("en-zh"));
        assert_eq!(quickmt_direction("zh-hant", "en"), Some("zh-en"));
        assert_eq!(quickmt_direction("ja", "zh-hans"), None);
    }

    #[test]
    fn target() {
        assert_eq!(resolve_target("en", "auto", "zh-hans", "en"), "zh-hans");
        assert_eq!(resolve_target("zh-hans", "auto", "zh-hans", "en"), "en");
        assert_eq!(resolve_target("en", "ja", "zh-hans", "en"), "ja");
    }

    #[test]
    fn chunks() {
        let long = ["This is a sentence."; 200].join(" ");
        let parts = chunk_text(&format!("short para\n\n{long}"), 1200);
        assert_eq!(parts[0], "short para");
        assert!(parts.iter().all(|p| p.chars().count() <= 1300));
    }
}
