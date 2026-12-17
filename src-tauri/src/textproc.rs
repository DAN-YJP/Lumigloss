//! 原文自动化处理（换行、注释符号、连字符）+ 语言判断 + 句子切分 + 中文译文后处理。
//!
//! 处理顺序固定为：去注释符号 → 去「-空格」 → 换行符替换为空格。
//! 先去注释符号，注释里被拆开的单词才能拼回去；先去「-空格」再换行，行尾断词（insignif-⏎icant）也能拼回去。

use std::sync::LazyLock as Lazy;
use regex::Regex;

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x2FDF | 0x3000..=0x303F | 0x3040..=0x30FF | 0x3100..=0x312F | 0x3190..=0x31FF |
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

static COMMENT_HEAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[ \t]*(?:/\*+|\*+/|\*+|//+|#+)[ \t]?").unwrap());
static COMMENT_TAIL: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]*\*+/[ \t]*$").unwrap());
// 字母 + 连字符 + （空白 或 换行）+ 小写字母。regex crate 不支持后顾，所以把前面的字母捕获下来再放回去
static HYPHEN_SPACE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"([A-Za-z])-(?:[ \t]+|[ \t]*\r?\n[ \t]*)([a-z])").unwrap());
static PARA_SPLIT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n[ \t]*\n+").unwrap());
static MULTI_SPACE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]{2,}").unwrap());

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub newline: bool,
    pub comments: bool,
    pub hyphen: bool,
    pub keep_paragraphs: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { newline: true, comments: false, hyphen: true, keep_paragraphs: true }
    }
}

/// 去掉每行开头的 /* * # // 和行尾的 */。
pub fn strip_comment_marks(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let l = COMMENT_TAIL.replace(line, "");
            COMMENT_HEAD.replace(&l, "").into_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 「insignif- icant」→「insignificant」，也处理行尾断词「insignif-⏎icant」。
/// 只在「字母-空白小写字母」时生效，「A - B」「2-3」「self-attention」不受影响。
pub fn remove_hyphen_space(text: &str) -> String {
    // 相邻匹配会共用字母（a- b- c），循环到不再变化为止
    let mut cur = text.to_string();
    loop {
        let next = HYPHEN_SPACE.replace_all(&cur, "$1$2").into_owned();
        if next == cur {
            return cur;
        }
        cur = next;
    }
}

fn join_lines<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut buf = String::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if buf.is_empty() {
            buf.push_str(line);
            continue;
        }
        let last = buf.chars().last().unwrap();
        let first = line.chars().next().unwrap();
        if !(is_cjk(last) && is_cjk(first)) {
            buf.push(' ');
        }
        buf.push_str(line);
    }
    buf
}

/// 换行符替换为空格。keep_paragraphs 时保留空行分隔的段落。
pub fn newline_to_space(text: &str, keep_paragraphs: bool) -> String {
    if keep_paragraphs {
        PARA_SPLIT
            .split(text)
            .map(|p| join_lines(p.split('\n')))
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        join_lines(text.split('\n'))
    }
}

pub fn process(text: &str, o: Options) -> String {
    let mut t = text.replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ");
    t = t.replace("\u{ad}\n", "").replace('\u{ad}', "");
    if o.comments {
        t = strip_comment_marks(&t);
    }
    if o.hyphen {
        t = remove_hyphen_space(&t);
    }
    if o.newline {
        t = newline_to_space(&t, o.keep_paragraphs);
    }
    MULTI_SPACE.replace_all(&t, " ").trim().to_string()
}

pub fn cjk_ratio(text: &str) -> f32 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    letters.iter().filter(|c| is_cjk(**c)).count() as f32 / letters.len() as f32
}

/// 极简语言判断，只区分翻译方向需要的几种情况。
pub fn detect_lang(text: &str) -> &'static str {
    let sample: String = text.chars().take(2000).collect();
    let letters: Vec<char> = sample.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return "en";
    }
    let n = letters.len() as f32;
    let count = |f: fn(u32) -> bool| letters.iter().filter(|c| f(**c as u32)).count() as f32;
    if count(|c| (0x3040..=0x30FF).contains(&c)) > 0.05 * n {
        return "ja";
    }
    if count(|c| (0xAC00..=0xD7AF).contains(&c)) > 0.2 * n {
        return "ko";
    }
    if cjk_ratio(&sample) > 0.3 {
        return "zh-hans";
    }
    if count(|c| (0x0400..=0x04FF).contains(&c)) > 0.3 * n {
        return "ru";
    }
    "en"
}

pub fn split_paragraphs(text: &str) -> Vec<String> {
    PARA_SPLIT.split(text).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

// ------------------------------------------------------------------ 句子切分
const ABBREV: &[&str] = &[
    "e.g", "i.e", "etc", "vs", "al", "fig", "figs", "eq", "eqs", "sec", "secs", "no", "nos", "tab", "ref", "refs",
    "dr", "mr", "mrs", "ms", "prof", "inc", "ltd", "co", "corp", "jr", "sr", "st", "approx", "cf", "resp",
    "ch", "vol", "pp", "p", "ed", "eds", "u.s", "u.k", "a.m", "p.m", "jan", "feb", "mar", "apr", "jun", "jul",
    "aug", "sep", "sept", "oct", "nov", "dec", "thm", "lem", "def", "prop", "alg", "appx", "max", "min",
];
static SENT_END: Lazy<Regex> = Lazy::new(|| Regex::new(r#"[.!?]+["')\]]*\s+|[。！？；]+[”’」』）]*"#).unwrap());
static LAST_WORD: Lazy<Regex> = Lazy::new(|| Regex::new(r"([A-Za-z][A-Za-z.]*)\.*$").unwrap());

/// 把段落切成句子，跳过 e.g. / et al. / Fig. 3 / 3.5 这类不该断开的位置。
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    for m in SENT_END.find_iter(text) {
        let end = m.end();
        let g = m.as_str();
        let seg_end = m.start() + g.trim_end().len();
        if g.starts_with(['.', '!', '?']) {
            let before = &text[start..(m.start() + 1).min(text.len())];
            let w = LAST_WORD
                .captures(before)
                .map(|c| c[1].trim_end_matches('.').to_lowercase())
                .unwrap_or_default();
            if ABBREV.contains(&w.as_str()) || (w.chars().count() == 1 && w.chars().all(|c| c.is_alphabetic())) {
                continue;
            }
            if let Some(nxt) = text[end..].chars().next() {
                // 句号后面接大写字母、数字、引号，或者直接接中文（英文句子后面跟着中文句子）才断句
                if !(nxt.is_uppercase() || nxt.is_ascii_digit() || "\"'([“‘".contains(nxt) || is_cjk(nxt)) {
                    continue;
                }
            }
        }
        let seg = text[start..seg_end].trim();
        if !seg.is_empty() {
            out.push(seg.to_string());
        }
        start = end;
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

// ------------------------------------------------------------------ 中文译文后处理
fn full_width(c: char) -> char {
    match c {
        ',' => '，',
        ';' => '；',
        ':' => '：',
        '?' => '？',
        '!' => '！',
        _ => c,
    }
}

static PAREN: Lazy<Regex> = Lazy::new(|| Regex::new(r"\(([^()\n]{1,60})\)").unwrap());
// 全角标点前后的多余空格（NMT 模型常输出「文档） 。」）
static SPACE_BEFORE_FW: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]+([。，、；：？！）」』”])").unwrap());
static SPACE_AFTER_FW: Lazy<Regex> = Lazy::new(|| Regex::new(r"([（「『“])[ \t]+").unwrap());

/// 把紧挨着中文的半角标点换成全角：「模型(LLM)容易,即」→「模型（LLM）容易，即」。
/// 公式、英文片段里的 O(n^2)、f(x)、95.1% 保持不变。
pub fn normalize_zh_punct(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if ",;:?!".contains(c) {
            // 向前找第一个非空白字符、向后找第一个非空白字符
            let prev = out.trim_end().chars().last();
            let mut j = i + 1;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            let next = chars.get(j).copied();
            if prev.is_some_and(is_cjk) || next.is_some_and(is_cjk) {
                let t = out.trim_end().len();
                out.truncate(t);
                out.push(full_width(c));
                i = j;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    // 括号：前一个字是中文或括号里有中文时换成全角
    let mut res = String::with_capacity(out.len());
    let mut last = 0;
    for cap in PAREN.captures_iter(&out) {
        let m = cap.get(0).unwrap();
        let inner = cap.get(1).unwrap().as_str();
        let before = out[..m.start()].chars().last();
        res.push_str(&out[last..m.start()]);
        if before.is_some_and(is_cjk) || inner.chars().any(is_cjk) {
            res.push('（');
            res.push_str(inner.trim());
            res.push('）');
        } else {
            res.push_str(m.as_str());
        }
        last = m.end();
    }
    res.push_str(&out[last..]);
    let res = SPACE_BEFORE_FW.replace_all(&res, "$1");
    SPACE_AFTER_FW.replace_all(&res, "$1").into_owned()
}

/// 专有名词纠错：小型 NMT 模型会把论文里的常见术语按字面翻译。
static TERM_FIXES: Lazy<Vec<(Regex, Vec<&'static str>, &'static str)>> = Lazy::new(|| {
    vec![
        (Regex::new(r"\bTransformers?\b").unwrap(), vec!["变形金刚", "变压器", "变形者"], "Transformer"),
        (Regex::new(r"\bBERT\b").unwrap(), vec!["伯特"], "BERT"),
    ]
});

pub fn fix_terms(src: &str, out: &str) -> String {
    let mut o = out.to_string();
    for (pat, wrong, right) in TERM_FIXES.iter() {
        if pat.is_match(src) {
            for w in wrong {
                o = o.replace(w, right);
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> String {
        process(s, Options::default())
    }

    #[test]
    fn hyphen_space_example_from_bob() {
        let o = Options { newline: false, ..Default::default() };
        assert_eq!(process("diminishing insignif- icant details", o), "diminishing insignificant details");
    }

    #[test]
    fn hyphen_at_line_break() {
        assert_eq!(p("applicabil-\nity to long contexts"), "applicability to long contexts");
    }

    #[test]
    fn hyphen_keeps_real_dashes() {
        let s = "a self-attention layer - not 2-3 layers - is used";
        assert_eq!(p(s), s);
    }

    #[test]
    fn newline_keeps_paragraphs() {
        let s = "line one\nline two\n\nsecond para\ncontinues";
        assert_eq!(p(s), "line one line two\n\nsecond para continues");
        let o = Options { keep_paragraphs: false, ..Default::default() };
        assert_eq!(process(s, o), "line one line two second para continues");
    }

    #[test]
    fn cjk_join() {
        assert_eq!(p("深度学习模型在多个\n下游任务上取得进展"), "深度学习模型在多个下游任务上取得进展");
    }

    #[test]
    fn comments() {
        let o = Options { comments: true, ..Default::default() };
        let s = "/**\n * Returns the number of\n * tokens. */\n# python comment\n// js comment";
        assert_eq!(process(s, o), "Returns the number of tokens. python comment js comment");
        assert_eq!(process("/* removing the mod-\n * ule helps */", o), "removing the module helps");
    }

    #[test]
    fn detect() {
        assert_eq!(detect_lang("Hello world, this is a test."), "en");
        assert_eq!(detect_lang("我们提出了一种新的方法"), "zh-hans");
        assert_eq!(detect_lang("これはテストです"), "ja");
        assert_eq!(detect_lang("이것은 테스트입니다"), "ko");
    }

    #[test]
    fn sentences() {
        let s = "We use BERT (Devlin et al., 2019) as the encoder. Results are in Fig. 3. Accuracy is 3.5% higher, i.e. better. Is it? Yes!";
        assert_eq!(
            split_sentences(s),
            vec!["We use BERT (Devlin et al., 2019) as the encoder.", "Results are in Fig. 3.",
                 "Accuracy is 3.5% higher, i.e. better.", "Is it?", "Yes!"]
        );
        assert_eq!(split_sentences("我们提出了新方法。实验表明有效！"), vec!["我们提出了新方法。", "实验表明有效！"]);
    }

    #[test]
    fn zh_punct() {
        assert_eq!(normalize_zh_punct("大型语言模型(LLM)容易产生幻觉,即生成内容。"), "大型语言模型（LLM）容易产生幻觉，即生成内容。");
        assert_eq!(normalize_zh_punct("复杂度O(n^2)，函数f(x)"), "复杂度O(n^2)，函数f(x)");
        assert_eq!(normalize_zh_punct("准确率 95.1%"), "准确率 95.1%");
        assert_eq!(normalize_zh_punct("长上下文(例如,文档) 。"), "长上下文（例如，文档）。");
    }

    #[test]
    fn terms() {
        assert_eq!(fix_terms("Transformers are popular.", "变形金刚很流行。"), "Transformer很流行。");
        assert_eq!(fix_terms("A robot movie.", "变形金刚"), "变形金刚");
    }
}

// ============================================================================ 短词术语表
/// 论文标题、表头里常见的单个词 / 短语（英 → 中）。QuickMT 是句子级模型，又主要在网页语料上训练，
/// 单独一个词常被翻成网站导航用语（Introduction → 联系方式、Results → 相关文章），所以短词先查这张表。
const TERMS: &[(&str, &str)] = &[
    ("abstract", "摘要"), ("introduction", "引言"), ("related work", "相关工作"), ("related works", "相关工作"),
    ("background", "背景"), ("preliminaries", "预备知识"), ("problem formulation", "问题定义"), ("problem statement", "问题描述"),
    ("method", "方法"), ("methods", "方法"), ("methodology", "研究方法"), ("approach", "方法"), ("our approach", "本文方法"),
    ("model", "模型"), ("models", "模型"), ("architecture", "架构"), ("framework", "框架"), ("overview", "概述"),
    ("experiments", "实验"), ("experiment", "实验"), ("experimental setup", "实验设置"), ("experimental results", "实验结果"),
    ("setup", "设置"), ("settings", "设置"), ("implementation details", "实现细节"), ("implementation", "实现"),
    ("results", "结果"), ("main results", "主要结果"), ("result", "结果"), ("evaluation", "评估"), ("analysis", "分析"),
    ("discussion", "讨论"), ("ablation study", "消融实验"), ("ablation studies", "消融实验"), ("ablations", "消融实验"),
    ("case study", "案例分析"), ("comparison", "对比"), ("conclusion", "结论"), ("conclusions", "结论"),
    ("limitations", "局限性"), ("future work", "未来工作"), ("contributions", "贡献"), ("references", "参考文献"),
    ("acknowledgments", "致谢"), ("acknowledgements", "致谢"), ("appendix", "附录"), ("datasets", "数据集"),
    ("dataset", "数据集"), ("data", "数据"), ("baselines", "基线"), ("baseline", "基线"), ("ours", "本文方法"),
    ("params", "参数量"), ("parameters", "参数量"), ("#params", "参数量"), ("hyperparameters", "超参数"),
    ("accuracy", "准确率"), ("acc", "准确率"), ("precision", "精确率"), ("recall", "召回率"), ("f1", "F1"),
    ("latency", "延迟"), ("throughput", "吞吐量"), ("speed", "速度"), ("speedup", "加速比"), ("time", "时间"),
    ("memory", "内存"), ("size", "大小"), ("score", "得分"), ("scores", "得分"), ("average", "平均"), ("avg", "平均"),
    ("avg.", "平均"), ("mean", "均值"), ("total", "合计"), ("overall", "总体"), ("cost", "成本"), ("price", "价格"),
    ("method name", "方法名称"), ("name", "名称"), ("type", "类型"), ("description", "说明"), ("notes", "备注"),
    ("note", "注"), ("year", "年份"), ("author", "作者"), ("authors", "作者"), ("task", "任务"), ("tasks", "任务"),
    ("metric", "指标"), ("metrics", "指标"), ("value", "值"), ("input", "输入"), ("output", "输出"),
    ("training", "训练"), ("train", "训练集"), ("test", "测试集"), ("validation", "验证集"), ("dev", "开发集"),
    ("loss", "损失"), ("error", "误差"), ("epochs", "轮数"), ("batch size", "批大小"), ("learning rate", "学习率"),
    ("optimizer", "优化器"), ("layers", "层数"), ("heads", "注意力头数"), ("steps", "步数"), ("tokens", "词元数"),
    ("language", "语言"), ("source", "来源"), ("target", "目标"), ("encoder", "编码器"), ("decoder", "解码器"),
    ("retrieval", "检索"), ("generation", "生成"), ("performance", "性能"), ("efficiency", "效率"),
    ("figure", "图"), ("table", "表"), ("yes", "是"), ("no", "否"), ("none", "无"), ("n/a", "无"),
    ("date", "日期"), ("status", "状态"), ("quantity", "数量"), ("unit", "单位"), ("category", "类别"),
];

/// 短词查表（只用于英 → 中）：保留前面的编号（「2.1 Results」）和后面括号里的单位（「Latency (ms)」）。
pub fn glossary(text: &str, src: &str, tgt: &str) -> Option<String> {
    if src != "en" || !tgt.starts_with("zh") {
        return None;
    }
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 40 {
        return None;
    }
    // 前缀编号：1 / 2.1 / A. / IV.
    let num_end = t.find(|c: char| c.is_alphabetic()).unwrap_or(0);
    let mut prefix = &t[..num_end];
    let mut rest = &t[num_end..];
    if !prefix.trim().is_empty() && !prefix.chars().all(|c| c.is_ascii_digit() || ".) ".contains(c)) {
        prefix = "";
        rest = t;
    }
    // 后缀单位：(ms) / [%]
    let (core, suffix) = match rest.find([' ', '(', '[']).filter(|&i| rest[i..].trim_start().starts_with(['(', '['])) {
        Some(i) => (&rest[..i], rest[i..].trim()),
        None => (rest, ""),
    };
    let key = core.trim().trim_end_matches([':', '：', '.']).to_lowercase();
    let lookup = |k: &str| TERMS.iter().find(|(e, _)| *e == k).map(|(_, z)| *z);
    let zh: String = match lookup(&key) {
        Some(z) => z.to_string(),
        None => {
            // 合并单元格里的几个短词（「Params nDCG@10」）：每个词都是术语或代码时逐词对照
            let toks: Vec<&str> = core.split_whitespace().collect();
            if !(2..=4).contains(&toks.len()) {
                return None;
            }
            let mapped: Vec<String> = toks.iter().map(|t| {
                let k = t.trim_end_matches([':', '：', '.']).to_lowercase();
                lookup(&k).map(String::from).or_else(|| looks_like_code(t).then(|| t.to_string()))
            }).collect::<Option<Vec<_>>>()?;
            if mapped.iter().zip(&toks).all(|(m, t)| m == t) {
                return None; // 全是代码，没有可查的词
            }
            mapped.join(" ")
        }
    };
    let zh = zh.as_str();
    let mut out = String::new();
    if !prefix.trim().is_empty() {
        out.push_str(prefix.trim_end());
        out.push(' ');
    }
    out.push_str(zh);
    if !suffix.is_empty() {
        out.push(' ');
        out.push_str(suffix);
    }
    if core.trim_end().ends_with(':') {
        out.push('：');
    }
    Some(out)
}

/// 看起来像代码 / 型号 / 指标名的单个词（BM25、MonoT5-base、nDCG@10、7B、GPT-4）：不翻译。
pub fn looks_like_code(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return false;
    }
    let has_digit = t.chars().any(|c| c.is_ascii_digit());
    let inner_upper = t.chars().skip(1).any(|c| c.is_uppercase()) && t.chars().any(|c| c.is_lowercase());
    let all_caps = t.chars().filter(|c| c.is_alphabetic()).count() >= 2 && t.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
    has_digit || inner_upper || all_caps || t.contains(['@', '_', '/'])
}

#[cfg(test)]
mod glossary_tests {
    use super::*;
    #[test]
    fn terms() {
        assert_eq!(glossary("Abstract", "en", "zh-hans").as_deref(), Some("摘要"));
        assert_eq!(glossary("1 Introduction", "en", "zh-hans").as_deref(), Some("1 引言"));
        assert_eq!(glossary("2.1 Main Results", "en", "zh-hans").as_deref(), Some("2.1 主要结果"));
        assert_eq!(glossary("Latency (ms)", "en", "zh-hans").as_deref(), Some("延迟 (ms)"));
        assert_eq!(glossary("Ours", "en", "zh-hans").as_deref(), Some("本文方法"));
        assert_eq!(glossary("Our method works well", "en", "zh-hans"), None);
        assert_eq!(glossary("Params nDCG@10", "en", "zh-hans").as_deref(), Some("参数量 nDCG@10"));
        assert_eq!(glossary("the model works", "en", "zh-hans"), None);
        assert_eq!(split_sentences("We train with hard negatives. 本文的主要贡献包括：提出一种方法。"), vec!["We train with hard negatives.", "本文的主要贡献包括：提出一种方法。"]);
        assert_eq!(glossary("Model", "zh-hans", "en"), None);
        assert!(looks_like_code("BM25") && looks_like_code("MonoT5-base") && looks_like_code("nDCG@10") && looks_like_code("7B") && looks_like_code("RAG"));
        assert!(!looks_like_code("Model") && !looks_like_code("Cross-encoder 7B") && !looks_like_code("hello"));
    }
}
