# 外部接口 / 数据源调用台账（outer_tools_usage.md）

> 遵循 `third_party_api_call.md`。每次接入外部数据/服务前先查本表，调用成功后回写经验。
> 区分【能力态】(接口本身支持什么) 与【运行态】(某时某地网络实测结果)，二者分开记，勿混用。

本项目 YouGerm 发音体系涉及 4 个外部源，均在**制包脚本一次性联网**阶段使用；运行期(玩家机器)发音走本地音频+系统语音，不联网。

---

## 源 A：Piper 便携版二进制（GitHub Releases）

- 用途：本地把德语词渲染成音频（预渲染包 / 导入即渲染）。
- 资源：`piper_windows_amd64.zip`，Release tag `2023.11.14-2`。
- 【成功实践 2026-10-21】：以下命令一次跑通（均落 `tools/_dl`）：
  `aria2c -i <input> -c -x12 -s12 --file-allocation=none --max-concurrent-downloads=2 --lowest-speed-limit=5K --max-tries=0 --retry-wait=15`
  要点：①同一文件多 revision URI **顶格**并列（备用 URI 不能缩进，否则被当 unknown option）；②大模型文件 TLS/302 握手可能 0KB 卡 2-3 分钟，随后会突然拉满，**别误判为失败**；③三源均已下完并校验：piper zip 22,477,236B=服务端 Content-Length，onnx 113,895,201B。解压/摆放后 piper 渲染 1397/1397 成功 0 失败。
- 【运行态 2026-10-21】：脚本内置单线程 ureq 下载在 ~2.7MB 处频繁卡断；改用 aria2 `-x16 -s16 -c --max-tries=0` 经 gh-proxy 续传，已成功下到 **~22MB**（带 `.aria2` 控制文件，未完成可续）。→ 结论：**用 aria2 断点续传，别用脚本单线程**。

## 源 B：德语神经模型 Thorsten(high)（HuggingFace rhasspy/piper-voices）

- 用途：Piper 推理的声学模型 + 配置。
- 【能力态·已确认真实路径 2026-10-21】：说话人目录是**小写 `thorsten`**（不是大写 Thorsten）；文件名小写连字符：
  - `de/de_DE/thorsten/high/de_DE-thorsten-high.onnx`（实测 113,895,201 B ≈ 108.6 MiB）
  - `de/de_DE/thorsten/high/de_DE-thorsten-high.onnx.json`（4875 B）
  - resolve 基址：`https://hf-mirror.com/rhasspy/piper-voices/resolve/{v1.0.0|main}/de/de_DE/thorsten/high/<file>`
  - 目录列举可用 `api/models/rhasspy/piper-voices/tree/main/de/de_DE/thorsten/high`（返回 path+size，权威）。
- 【根因教训·§1】：gen_voice_pack.rs 初版把路径/文件名写成大写 `Thorsten` → 一路 404，被我误当成"revision 不存在/上游无数据"。**先读目录再写 URL**，勿凭记忆猜大小写。脚本常量已修正。
- 【运行态 2026-10-21】：探测阶段对 hf-mirror 连发 HEAD/GET 触发 **429**（我违规操作，见 lessons）；gh-proxy 对 piper zip 尾部 ~22MB 慢。→ 一律 aria2 `-c --max-tries=0` 续传。
- 【教训·§92】：`api/models` 不带 folder 的 siblings 列表对 3305 文件大仓库会**截断**，查不到 ≠ 不存在；用 `tree/<rev>/<folder>` 精确列目录才可信。

## 源 C：德语真人录音（Wikimedia de.wiktionary.org）

- 用途：native 档真人发音包（可选，覆盖率约 60~80%）。
- 接口：`https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=<词>`（官方接口，返回该词 ogg 链接）。
- 【能力态】：接口本身可用，返回该词 ogg 链接；de.wiktionary 有真人录音（社区长期维护，覆盖率约 60~80%）。**此结论不因下述运行态而否定。**
- 【运行态 2026-10-21 全量实测】：按用户"直接跑全量 native"指令，`gen_voice_pack.exe native`（scope=merged 1397，短超时 10s/30s + 连续失败熔断 BREAK_AFTER=12）实跑一次。结果：**命中 0 · 失败 12 → 触发熔断干净中止**，全部同为 `os error 10060`（TLS 握手连接超时）。即**本机当前网络到不了 `de.wiktionary.org`**（HEAD 与 GET 一致），无稳定镜像。
- 【运行态 2026-10-21 aria2 单次受控复测】：用户称本机现可连，用 aria2 单词真实调用复核：
  - `Test-NetConnection de.wiktionary.org:443` → **TcpTestSucceeded=True**（解析到 103.102.166.224，TCP 层可达）。
  - 但 aria2 GET 在 **TLS 握手阶段被重置**：`SSL/TLS handshake failure: 远程主机强迫关闭了一个现有的连接 (WSAECONNRESET 2746)`（长超时 connect=45/timeout=90/tries=2 仍同）。
  - **定性**：非"源已死"、非"慢握手"、非单纯超时——是 **TCP 可达但 TLS 握手被网络层重置**（典型 DPI/SNI 干扰或本地 TLS 引擎受限），aria2 自身无法绕过。与浏览器能开不矛盾（浏览器可能走了代理/VPN）。
  - **处置**：停止盲目批量（会对 1397 词全量 TLS 重置）；已回报用户，待其提供可用代理或换网方式后再跑。
- 【处置】：属运行态阻塞，非能力态否定 → **不据此改口"源已死"**。Piper AI 默认档(源 A+B)已 100% 覆盖，native 档留空运行期自动降级到 piper，功能零影响。后续重试须待网络可直连该站时单独跑 `gen_voice_pack.exe native`（脚本已具断点续传：已存在即 skip + 熔断护栏），且重试前按 §4 先征同意。
- 脚本策略：逐词查、120ms 限速、连续网络失败熔断快速止损；真人包缺口由 Piper 包补位，native 制包失败不阻断整体（优雅降级）。

### 源 C 补充：改用 Kaikki de-extract + aria2 批量 ogg（2026-10-21）
- 【方案】不再逐词查 API（上游明确不建议“逐词下载给 Wikimedia 服务器施压”）。改：Kaikki **de-extract.jsonl.gz(294MB)** 本地解析→ `word→sounds[].ogg_url`(lang_code==de 过滤)→对命中词 aria2 拉 Commons。实测 **命中 1330/1397(95.2%)**，未命中多为专名/品牌/复合词（正常，落 Piper）。
- 【能力态】`ogg_url` = `https://commons.wikimedia.org/wiki/Special:FilePath/De-<词>.ogg`，重定向到 upload.wikimedia 真文件；德语音频文件名约定 `De-*.ogg`，变音符需 percent-encode。
- 【运行态教训1·UA】upload.wikimedia 反爬会 **403 假冒浏览器 UA**（如 `Mozilla/5.0 不完整串`）；改回纯描述性 UA `YouGerm-VoicePack-Builder/1.0 (…contact…)` 后 403 消失。
- 【运行态教训2·429】一次 1330 高并发冲击使**代理出口 IP 被 Wikimedia 限流 429**。必须：降并发(≤~2)+每请求 `--delay` 1~2s 拖尾、或分段间歇跑；遇 429 立即退避。也可让用户**换一个 Clash 节点(新出口 IP)** 恢复额度。小文件批量拉 Wikimedia 本质上受限流约束，与“要完整”天然矛盾——Piper 仍是 100% 兑底。
- 【工具】aria2 `--all-proxy=http://127.0.0.1:7897` 走系统代理解决本机直连 TLS reset；-i 输入文件 + -c 断点续传。
- 【运行态教训3·aria2 无 --delay】aria2c **没有全局 `--delay` 选项**（只有上传侧 ftp delay）；误加 `--delay=1` 会使 aria2c **遇 unknown option 立即退出**，表现为后台分离启动“0 文件、空日志”（并非 429）。限速只能靠 `--max-concurrent-downloads` 降到 1~2 + 靠文件间自然往返延迟；如需真正节流需在输入文件逐条设 per-entry 选项或外层 sleep 分批。
- 【运行态教训4·换节点仍 429（数据中心 IP 配额极低）2026-10-21】用户换 Clash 节点后：①首个单文件(De-geschlossen) 200 OK(17KB/4MiB/s)；②随即批量 `-x2 -s2 --max-concurrent-downloads=2` 冲出~30 请求，upload.wikimedia 大面积 **403/429**，仅 4 文件落盘；③停批后单连接单并发(`-x1 -s1 -c1`)探测 4 词 → **全部 429 + 1 个 EOF**。=> 定性：**共享/数据中心代理出口 IP 被 Wikimedia 秒级限流**，几十个请求即耗尽配额，非并发参数可解；需**住宅/优质节点 IP** 或**长冷却+极慢涓流(1并发、分多轮、每轮几十个)**。Piper 100% 兑底不变，native 留空自动降级、零功能影响。
- 【当前落盘】`voice_data/voices/native/` 已有 4 个真实 ogg（adjective_19/100/105/1000007），无 `.aria2` 残留（音频已按新约定迁至项目内 `voice_data`）；其余 1326 待网络条件改善后涓流补齐（`-c` 已存在即 skip，可安全重跑）。

## 源 D：sherpa-onnx Supertonic 3 运行库（GitHub Releases）+ 模型（HF）

- 用途：Supertonic 3 **运行期合成**引擎（10 音色）——子进程调 `sherpa-onnx-offline-tts.exe`，与 piper.exe 同范式；由 `app/src-tauri/src/supertonic.rs` 封装。
- 资源：`k2-fsa/sherpa-onnx` Release `v1.13.8` → `sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2`（20,494,724 B ≈ 19.5MB）。
  - 只需 4 件：`bin/sherpa-onnx-offline-tts.exe`(2,376,192B)、`bin/onnxruntime.dll`(17,136,128B)、`bin/onnxruntime_providers_shared.dll`(10,752B)、**`lib/sherpa-onnx-c-api.dll`**(4,197,376B)——c-api 在 `lib/` 不在 `bin/`，两个目录都要翻。
  - 选型：取 `-shared-*-Release`（含可执行+DLL）；`-no-tts-` 变体不含 TTS、`-lib` 变体只有库，均不可用。
- 【能力态·CLI 参数已实测确认 2026-10-21】（`--help` 实查，与 Rust 封装一致）：
  `--supertonic-duration-predictor` / `--supertonic-text-encoder` / `--supertonic-vector-estimator` / `--supertonic-vocoder` / `--supertonic-tts-json` / `--supertonic-unicode-indexer` / **`--supertonic-voice-style`**（= voice.bin；注释原文“use sid 0..NumSpeakers()-1 to select”），配 `--sid` `--lang` `--speed` `--output-filename` `--num-threads`；文本走尾位裸参。
  注：`--speed` 对 Supertonic 是 **Larger=faster**（与 VITS `--vits-length-scale` 的“大=慢”正好相反），写降级/慢速逻辑时勿混用。
- 【能力态】模型 `csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11`（hf-mirror 已下，8 件/141MB）：`tts.json` num_speakers=10 → 有效 sid 0..9。
- 【运行态 2026-10-21 实测跑通】GitHub **直连被墙**（`Test-NetConnection github.com:443`=False，本机代理 7897 未开）；镜像探得 `gh-proxy.com` / `ghproxy.net` / `hf-mirror.com` 可达，`mirror.ghproxy.com` / `gitclone.com` / `cdn.jsdelivr.net` 不可用。下法：aria2 前缀包装 → `https://gh-proxy.com/https://github.com/k2-fsa/sherpa-onnx/releases/download/<tag>/<asset>`，19.5MB / 均速 148KiB/s 完成。
- 【运行态 实测产出】冷启动单次合成（含 141MB 模型加载）**1.4s**，exit=0，产物 123,846 B RIFF wav。变音符/特殊字符 8/8 正常出音（fünf / große / überhaupt / Käse / Phönix / Ärztin / Daß / spießt）——**无 Kokoro 那类 phonemizer 丢音缺陷**。同词 sid0..9 产物 **10/10 MD5 互异**（尺寸 106KB–123KB），10 音色属实。
- 【教训·包名与计划不符】计划写的 `sherpa-onnx-v1.13.8-win-x86_64.tar.bz2` 并非真实 asset 名（实际为 `win-x64-shared-MD-Release`）→ 以 GitHub release API 枚举为准，不臆测文件名。
- 【教训·PowerShell 传参弄坏变音符】PS 以 GBK 码页传参，`Mädchen`/`fünf` 到 exe 已变形→静默出 FAIL；非 ASCII 参数的 CLI 实测一律走 Python subprocess（utf-8），别用 PowerShell 直传。见 `outer_tools/verify_supertonic_runtime.py`。
- 【当前落盘（项目内，不写 C 盘）】`voice_data/supertonic/bin/` = 上述 4 件运行库；`voice_data/supertonic/data/` = 7 模型件 + README.md；运行期合成缓存 `voice_data/voices/supertonic/<key>@<sid>.wav`。

---

## 通用纪律（本轮强化）
- 【运行态 2026-10-21】de.wiktionary.org 全量 native 实测已跑：命中 0、连续 12 次 os error 10060 触发熔断干净中止（详见源 C）。属运行态阻塞，待可直连时再单独重试。
1. 首次即真实调用，争取一次成功；失败→看错误码定位(参数/权限/限流)→优化→**征求用户同意再重试**。
2. 遇 429/限流**立即退避**（指数 4→8→16→40s），不硬刚、不反复手动探测。
3. 多次调用前先沟通(次数/风险)，执行时限速 + 加随机抖动。
4. **任何下载优先用 aria2**（用户长期指令）：只要涉及下载资源，先评估 aria2（多线程/断点续传/`--all-proxy`/限速）可行性，优先用；仅当 aria2 不适合（极少量小请求、需流式/鉴权、单条即够）才考虑其他方案。产物落 `tools/_dl/` 复用。
5. 拿到的数据/文件落地保存，一次调用多次使用。
