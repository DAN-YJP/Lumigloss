// CTranslate2 的极简 C 接口，供 Rust 通过 FFI 调用。
// Windows 上链接官方发布的 ctranslate2.dll（PyPI 轮子里的那份，带 Intel MKL + oneDNN，
// 比源码编译的 ruy 后端在 x86 上快 5 倍以上）。只用到「整批翻译」这一个功能。
//
// 输入输出都是简单文本：句子之间用 '\n' 分隔，句内的 SentencePiece 词元用 ' ' 分隔
// （词元里的空格已被 SentencePiece 换成 ▁，不会冲突）。
#include <cstring>
#include <string>
#include <vector>

#include "ctranslate2/translator.h"

#if defined(_WIN32)
#define SHIM_API extern "C" __declspec(dllexport)
#else
#define SHIM_API extern "C" __attribute__((visibility("default")))
#endif

namespace {
void set_err(char* err, size_t n, const char* msg) {
  if (err && n) {
    std::strncpy(err, msg, n - 1);
    err[n - 1] = 0;
  }
}

// 不用 iostream：少依赖 msvcp140.dll 里的导出函数，兼容更旧的 VC++ 运行库
std::vector<std::vector<std::string>> split_batch(const char* input) {
  std::vector<std::vector<std::string>> batch(1);
  std::string tok;
  for (const char* p = input;; ++p) {
    const char c = *p;
    if (c == ' ' || c == '\n' || c == 0) {
      if (!tok.empty()) batch.back().push_back(std::move(tok));
      tok.clear();
      if (c == '\n') batch.emplace_back();
      if (c == 0) break;
    } else {
      tok += c;
    }
  }
  return batch;
}
}  // namespace

SHIM_API void* ct2_new(const char* model_dir, size_t threads, char* err, size_t errlen) {
  try {
    ctranslate2::ReplicaPoolConfig cfg;
    cfg.num_threads_per_replica = threads;
    return new ctranslate2::Translator(model_dir, ctranslate2::Device::CPU, ctranslate2::ComputeType::INT8,
                                       std::vector<int>{0}, false, cfg);
  } catch (const std::exception& e) {
    set_err(err, errlen, e.what());
  } catch (...) {
    set_err(err, errlen, "unknown error");
  }
  return nullptr;
}

SHIM_API void ct2_free(void* h) { delete static_cast<ctranslate2::Translator*>(h); }

SHIM_API void ct2_free_str(char* s) { delete[] s; }

// 成功返回 0，*out 为结果（调用方用 ct2_free_str 释放）；失败返回 -1，错误信息写入 err。
SHIM_API int ct2_translate(void* h, const char* input, size_t beam, size_t max_input, size_t max_decode,
                           size_t max_batch, char** out, char* err, size_t errlen) {
  try {
    auto* tr = static_cast<ctranslate2::Translator*>(h);
    auto batch = split_batch(input);
    ctranslate2::TranslationOptions o;
    o.beam_size = beam;
    o.max_input_length = max_input;
    o.max_decoding_length = max_decode;
    auto res = tr->translate_batch(batch, o, max_batch);
    std::string s;
    for (size_t i = 0; i < res.size(); ++i) {
      if (i) s += '\n';
      const auto& hyp = res[i].output();
      for (size_t j = 0; j < hyp.size(); ++j) {
        if (j) s += ' ';
        s += hyp[j];
      }
    }
    char* buf = new char[s.size() + 1];
    std::memcpy(buf, s.c_str(), s.size() + 1);
    *out = buf;
    return 0;
  } catch (const std::exception& e) {
    set_err(err, errlen, e.what());
  } catch (...) {
    set_err(err, errlen, "unknown error");
  }
  return -1;
}
