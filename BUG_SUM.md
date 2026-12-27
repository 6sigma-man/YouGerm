# 🐛 YouGerm BUG_SUM（逐模块复盘）

> 每完成一个模块，追加其经验/失败与修复办法/注意事项。简单高效，最新在上。

---

## 阶段48 · 动词编辑「未找到该单词」（2026-12-04）
1. **报错文案比想象中更能带路**：「未找到该单词」= `error.WORD_NOT_FOUND`，而全项目只有两处抛这个码——`wm_fetch_row`（编辑表单读字段）与 `snapshot_overlay_row`。用户说的是**点编辑**时报错，所以锁定前者。
2. **真正的坑是「错误的类型被统一错误码吞掉」**：`wm_fetch_row` 用 `r.get::<Option<String>>(i)` 读 `WM_TABLES` 白名单的每一列。四张表里只有 `verbs.separable` 是 **INTEGER**，rusqlite 的 `FromSql` 对 `Integer→String` 直接返回 `InvalidColumnType`，而函数末尾 `out.map_err(|_| "WORD_NOT_FOUND")` 把**所有**错误都改写成「没找到」——于是任何一个动词点编辑都报这个错（`sich erinnern` base id=55、`aufsteigen` overlay id=1000567 都复现）。**通用教训**：`map_err(|_| 固定业务码)` 会把类型不匹配/连接错误伪装成业务错误，排查时先去查「这个错误码的所有抛出点」，再看被吞掉的原始错误。
3. **修法按存储类型归一，且要与前端输入口径一致**：先读 `rusqlite::types::Value`，再 `Null→None`、`Text→原文`、`Integer/Real→to_string()`。前端 `isSeparableCol` 的下拉值恰好是 `"1"/"0"`（新增默认 `"0"`），所以归一成文本两边同源；写回时 SQLite 列亲和性自动转回 INTEGER，不需要改前端。
4. **验证要看真实列声明**：`PRAGMA table_info` 扫四表白名单，只有 `verbs.separable` 是非文本列；修完拿真实库两词复验（separable 0/1 均读出），再补一条整行列回归测试（含「不存在的 id 仍返 WORD_NOT_FOUND」，防止把错误码语义改坏）。

验证：`cargo test --lib` **101 passed / 0 failed / 9 ignored**（新增 1 条）、`cargo clippy --all-targets -- -D warnings` 0 warning、`npm run build` ✓。未动前端/词库。

---

## 阶段47 · 已删词复活 / 烘焙词双份（2026-12-04）
1. **烘焙底包按原 id 复制 overlay 行，是这次 bug 的总根源**：1.2.0 发布时把 overlay 287 词烘进 base.db 且**保留了原 id（≥1e6）**，而用户本机 overlay 里这些行还在。于是同一 id 在 base 与 main 各有一份：合并视图里 206 名词 / 38 动词 / 31 形容词 / 8 其他**每词显示两遍**（实测 3388 vs 应有 3181，Großstadt 命中两条）。用户删「Kortmann」走的是 overlay 路径：物理删行 + 写墓碑 `base_rowid=-1000092`；而四条 CTE 的 base 分支只按 `e.base_rowid = b.id`（正 id）过滤，`-id` 墓碑挡不住 base 里的烘焙副本 → 已删词原地复活、还能搜到。restore 的去重检查也因此误判 `DUPLICATE_WORD`。
2. **修法要落在单一真源 CTE，不要在前端/命令层打补丁**：五条 CTE（words / plural / verbs / adjectives / special）base 分支各加两个条件——① `NOT EXISTS(word_edits e4 WHERE e4.base_rowid = -b.id AND tombstone=1)` 让负墓碑同时遮挡烘焙副本；② `NOT EXISTS(main.<表> twin WHERE twin.id = b.id AND b.id >= 1000000)` 让副本与原件只显示一份。**②必须限定 `b.id >= 1000000`**：verbs/adjectives/special 三表在测试脚手架里 id 从 1 起（只有 words 抬了起点），不限定会误把 base 低 id 行当作重复副本过滤掉（实测 `word_table_counts_cover_merged_views` 从 98 掉到 97 而炸）。
3. **墓碑语义的「可彻底删除」假设也要跟着改**：旧规则 `base_rowid<0 ⇒ 纯增量词 ⇒ purgeable` 在烘焙世界里不成立——这类墓碑删掉后，base 里的同 id 副本就没有遮挡了。`list_deleted_words_core` 的 `purgeable` 与 `purge_deleted_word_core` 都得查一次 `base.<表> WHERE id=-base_rowid`，有副本就置不可删 / 返回 `PURGE_NOT_ALLOWED`。
4. **验证必须拿真实生产库跑 SQL，而不是只靠单测**：单测用的是 1206 底包（id 全 <1e6），永远复现不出这个 bug。修完直接拿 `release/resources/base.db`(1490) ATTACH 当前 overlay 跑修复后 CTE：Kortmann 命中 0、Großstadt 由 2→1、合并名词 3388→3181。新增两条回归测试在可写 base 副本里手动造 `id=1000777` 的烘焙行来锁定语义。

验证：`cargo test --lib` **100 passed / 0 failed / 9 ignored**（新增 2 条）、`cargo clippy --all-targets -- -D warnings` 0 warning、`npm run build` ✓、真实库 CTE 复验通过。未动前端/词库。

---

## 发布 1.2.1 · 纯前端补丁出包与免安装目录重建（2026-10-31）
1. **纯前端补丁发布，词库范围没变也要先 live 查一遍再决定要不要重烘焙**：本次只改前端（热键+错题本），base 1206/overlay 287 与 1.2.0 烘焙时一字不差 → 直接复用 `base_baked_1490.db`，不重跑烘焙 SQL（重跑也是幂等同结果，但多一道风险）。但不能凭“上次烘焙过”就默认为词库没变，必须实查 overlay/base 确认无新导入再复用。分家流程不变：临时替底包→build→finally 还原 1206。
2. **免安装目录用“改名”省 1.17GB 重拷**：voice_data 与 base.db(1490) 不变时，把 `YouGerm_1.2.0_Portable/` 直接 `Rename-Item`→`1.2.1_Portable/`，只换内部 exe+README，秒完成且零额外磁盘。代价：①内部 exe 名不会自动改（需手动删旧拷新）；②目录改名后原有桌面快捷目标失效，必须重建（目标+起始位置同步改）。
3. **>20MB 文件 DeleteFile 工具失效（旧坑复现）**：删 840MB 旧 zip 时 DeleteFile 报 `too large for file editing tools (limit 20MB)`，只能用 `Remove-Item`；删前先 `Get-ChildItem *.zip` 列清、用全名精确删，避免误伤同名新版。

---

## 阶段46 · 复习/听力/对战 快捷键与错题本一致性（2026-10-31）
1. **选项组件自带 `1/2/3` 键帽≠快捷键已接**：`GenderOptions/MeaningOptions/PluralOptions` 在按钮上渲染了 `<kbd>{{i+1}}</kbd>`，但这只是视觉承诺；真正的响应靠页面自己调 `useHotkeys((): HotkeyMap => …)` 注册 window 监听。只有 Learning/Test 接了，Review/Listen/Battle 复用同一组组件却未接 → “键帽看得见、按了没反应”。教训：一个共享组件带了快捷键提示，就要把“哪些宿主页面实际注册了快捷键”当作清单对齐；新接入一个选框类页面时默认要补 `useHotkeys`。
2. **接了参数却不使用是隐藏断链**：`BattleView.record(correct, _wrongAnswer)` 把错选文本递进来了，函数体却 `_` 前缀丢弃，导致文件头注释“答错入错题本”与实际不符。同理 `ReviewView.record(correct)` 根本没接收错选文本、所以没法写错因。修时先看“签名里已存在但未用的参数”，那里往往就是断点。做法：`_wrongAnswer`→`wrongText` 并实际 `invoke("record_mode_answer", {mode:"learn", wrongText})`。
3. **跨模式错题本共享要只记错、不记对**：把复习/对战答错并入 learn 错题本时，只在 `!correct` 时调 `record_mode_answer`；答对不能传空串“毕业”，否则会误清学习页遗留的错标记、并把仅复习过的词标成 learn 已练（污染选围台账）。`record_mode_answer` 只影响 `listen_progress`（错题/已练），不影响 learned/unlearned 计数（走 `mark_word_learned`），故副作用面可控。

---

## 发布 1.2.0 · 构建打包与词库合并烘焙（2026-10-31）
1. **SQLite 不能在 ATTACH 的其他库里建索引，失败还会“静默降级”**：烘焙脚本想用 `CREATE UNIQUE INDEX _bx ON base.words(german_word)` + `INSERT OR IGNORE` 做去重，报 `Parse error near line 16: near ".": syntax error` —— 四条 UNIQUE 一条都没建成，而 `INSERT OR IGNORE` 退化成**只按主键 id 去重**；overlay 的 id 恒 ≥ 1,000,000、base 的 id ≤ 999,999，于是 287 行**一条不落地全插进去**，3 个重名词被重复收录。做法：跨库去重改在源侧表达 `INSERT INTO base.words SELECT * FROM main.words m WHERE NOT EXISTS (SELECT 1 FROM base.words x WHERE x.german_word = m.german_word)`。教训：只要脚本里有一条 Parse error，它后面的所有“保险”都可能已经失效，必须拿结果数字回验（本次 906/149 → 903/1490 才看出差异）。
2. **烘焙产物与 dev 底包必须分家（否则本机词数翻倍）**：`ALL_WORDS_CTE` 屏蔽 base 行只看 `word_edits.base_rowid`，而被烘焙进 base 的 overlay 行 id ≥ 1,000,000、不会命中任何 edit → 若仓库 `resources/base.db` 长期停在 1490，本机合并视图会把这 284 个词**各数两次**（≈1774），且导入器的幂等去重会误判“已存在”而跳过后续同名导入。做法：烘焙快照另存 `app/release/base_baked_1490.db`；构建期间临时替换 `src-tauri/resources/base.db`，`try/finally` 无条件还原 1206；只把 1490 写进 `app/release/resources/base.db`（绿色版 exe 同级底包）。边界：dev 运行期 base.db 探测优先 `Resource` 目录，CWD 在 `src-tauri` 时命中 `resources/base.db`，所以污染仓库底包会立即反映到开发实例。
3. **版本号三处同步**：`tauri.conf.json` 决定产物文件名，`src-tauri/Cargo.toml` 决定 exe 的 FileVersion 与 `app v1.2.0` 编译行，`app/package.json` 不直接进产物但极易被漏掉。本次三处一起改，并在构建输出里核对到 `Compiling app v1.2.0` 才算确认。
4. **红线要拿实时数据问，不能拿档案数字问**：`release/VOICE_PACK_README.zh-CN.md` 写的是 2026-10-21 的底账（overlay 191 / 合并 1397），实测已是 287 / 1493 —— 词库这十天有导入。构建前重新只读查报后再请用户裁定，才没把收录范围问错。
5. **安装/绿色版没声音的根因是“引擎与预渲音频都不在包里 + 定位靠项目根标记”**：发音默认 de/zh=系统语音、en=supertonic；离线引擎与模型全在 `voice_data/`，而 `locate_kokoro/locate_vits` 只认 `voice_data_dir()`=`project_root()/voice_data`，`project_root()` 靠从 CWD 上溯找 `AGENT_TASK.md`。安装目录既无标记也无 voice_data → Kokoro/VITS 直接不可用（连 exe 同级回落都没有，只有 Supertonic 有）。所以本次“不随语音包”的安装版天然只能系统语音；要带离线音又不改代码（方案一），就得把 exe+voice_data+**一个 `AGENT_TASK.md` 占位标记**放同一目录且**双击启动**（保证工作目录=exe 目录）。想免标记直接识别同级 voice_data 需改 `locate_*`（方案二）。

---

## 阶段45 · 结算特效改版（五个主题特效 + 测试模式两段串联）
1. **拍数锚点必须拿“总共几拍”反查上界**：旧版三档共用一条 `FX_TIMELINE`，新版改成每特效自己的 bpm（128/132/120/150/96）后，拍子总数不再相同。128BPM 下 10 秒只有 21 拍，而我给 carnival 写了 `[2,8,16,28,40]` → 二段峰值落在 13.1s、退场落在 18.8s，**舞台 10 秒就卸载，这两个阶段永远看不见**。不报错、不预警、build 也绿。做法：写 marks 前先算 `floor(FX_DURATION_MS / def.beat)`，取完拍数再乘回来断言一次；跨特效共用的只有“10 秒”这个时长，不能共用拍号。
2. **注释里不能出现 `*/`**：CSS 注释写了 `fx/*Scene`（想表达目录通配）→ `*/` 提前终止注释，后面整段样式表解析乱掉。同类陷阱：HTML 注释里的 `--`、正则里的 `*/`。build 不报错，只是样式莫名丢了。做法：注释里表达路径集合就用中文描述（“与各场景组件”）。
3. **“入场”不是“等待入场”，得用 rect 量化**：JetScene/CarScene 的 `[data-phase="1"]` 目标位移写的仍是屏外值（`-140vw` / `-160vw`）+ 1.7s/1.2s 缓动，而 phase1 到 phase2 中间隔着 2.5s/1.6s → 实拍采到 `rect.right < 0` 一直持续到 t≈3.5s（飞机）/2.4s（跑车），前几秒只剩空旷的天空 / 空赛道。做法：phase1 的目标位直接取“半身入屏”（按元素自身宽度 `translate(-104%, …)`）并缩短该段 transition，phase2 再走位；验收用 `getBoundingClientRect().right > 0` 而不是目测（百分比位移是相对自身宽度，屏外与否只能算出来）。
4. **全屏 overlay 必须自带不透明底色**：`.yg-fx` 只有一层半透径向渐变的 veil，自己没 `background-color` → 实拍图里底下页面的标题与按钮明显“穿透”在庆典画面上。生产环境底下换成结果页一样透。做法：`.yg-fx` 给底色并按特效各取一色（庆典深红、火箭紫夜、飞机深蓝、跑车紫、邮轮墨蓝），veil 继续负责明暗层次。验收：`getComputedStyle(el).backgroundColor` 非透明 + `document.elementFromPoint(x,y).closest('.yg-fx')` 为 true。
5. **换档位口径要连着换“判据来源”**：错题数→正确率。判档用 `Math.round(result.accuracy * 100)`而不是自己 `correct/question` 重算：前者含“未答计错”且与后端同源，否则会出现“页面显示 95% 却落到 94 档”。同时错题行仍用 `questionCount - correctCount`（阶段43 定的口径）——两个数字同源不同用，不要图省事合并。
6. **两段串联不能只改 props 不重建舞台**：粒子引擎、音频总线与前瞻调度器都带模块级状态（`live` 源列表、调度 `cursor`、总线包络），同一帧换 `fx` 会让上段残留的排期与粒子泄进下段。做法：`stageOn` 先置 false 卸载 → 300ms 后置 true + `:key="curFx"` 重挂；`playFxSound()` 内部仍先 `stopFxSound()` 做双保险。另：**第一段（跑车）不放数据行**（`fxLine` 只在 `fxIndex > 0` 时生成），否则正确率在动画开头就被剧透。
7. **场景层靠“分发壳 + 只吃两个输入的子组件”才控得住复杂度**：五个场景共 1400+ 行 SVG/CSS，如果全写在 FxStage 里就是又一个 800 行巨组件。沿用 ThemeDecor 先例：`FxScene.vue` 只做 `REGISTRY: Record<FxId, Component>`（编译期穷尽，新增特效不会漏注册），子组件只接受 `phase(0–5)` 与 `beat`，**不认识 palette/burst/特效名**；特效间的差异靠 `[data-phase]` 选择器 + 各自 scoped keyframes，style.css 只留跨特效共用的四条。
8. **装饰性“随机”-like 数据要固定化，子组件不能多一个 default script 块**：CarScene 的城市剪影楼高如果每次重渲随机，动画中一刷新就是“楼在跳”→ 改为 `const SKYLINE = [52,78,…]` 常量数组（也顺手避开模板引用未定义变量）。另：`<script lang="ts">export default {}</script>` 与 `<script setup>` 共存会报错，想补选项就用 `defineOptions`。
9. **内嵌浏览器实拍的两个硬约束与可用绕法**：① 视口锁定 340×439 CSS px（`window.resizeTo` 完全无效），宽屏下的 `clamp()` 字号与 `min(72vw,520px)` 主体宽度测不到；② 工具单次往返 1–6s，“t=1.5s 抓一帧”根本赶不上，且截图会中途报 `NATIVE_BROWSER_VIEWPORT_UNAVAILABLE`。可用做法：**在同一个 evaluate_script 调用里先装 80ms 采样器再点击播放**（t0 对齐误差 <10ms），用 rect / computed style / 粒子 lit 计数拿数值证据，截图只当补充；`document.getAnimations().pause()` 冻结帧靠不住（transition 会回退到起始值，拍出来不真实）。另：自动化里“零 console 报错”要先验证采集通道真的能看到主世界日志（注入上下文里的 log 看不到）。
10. **i18n 三语不能只比键数**：旧 6 键→新 10 键，588→592；除键数外还比**键集合差集**（MISS/EXTRA 均空，用临时 node 脚本验完即删）。两个细节：德语全大写标题里 ß 要写 SS（`GROßES` 不规范 → `GROSSER KARNEVAL`）；`settings.fxHint` 描述的是“用户会看到什么”，档位链路改了不同步改它就会变成误导性文案。
11. **全量重写会弄掉旧复盘里补过的守卫**：阶段43 补丁复盘第 14 条已经修过“音频图每次都建”（`buildGraph()` 要幂等），但阶段45 重写 `bgm.ts` 时新文件只保住了调度器与总线结构，幂等判断跟着丢了 → `playFxSound()` 每播一次就往 `destination` 多接一条 compressor + 总线链，旧链只拉零不 `disconnect`。这类 bug 不响、不报错、听不出也看不出，只有数节点。**重写一个带生命周期的模块后，必须对着旧复盘逐条核“当时修了什么”**，而不是只保接口可用。现补 `if (master) return true;`。
12. **写进档案的数字必须实测；工具输出偶发错乱时结论要交叉复验**：本轮交付时往 PROJECT_MAP 写了几个行数（799→542、436→610、94→132），实测是 648 / 635 / 151；另有一次基于被截断、串行的文件输出报出一个“TestConfigView 缺 v-for”的假问题（grep 核实：全站 `{{ i + 1 }}` 只出现在三个 `(opt, i)` 写法正确的选项组件里）。教训：长文件读到的内容若与 `Get-Content .Count` / grep 不一致，以实测为准；档案里写具体数字前先量一次，宁可不写也不要写“看起来对”的数字。

验证：`npx vue-tsc --noEmit` 退出码 0；`npm run build` ✓（FxStage chunk js 39.54 kB / gzip 12.84 kB + css 22.88 kB / gzip 4.70 kB）；i18n 三语 592/592/592 零差异；grep 确认 `tierOf/FX_TIERS/FX_TIMELINE/danceCycleMs/playFxBgm/stopFxBgm/FxTier` 与旧 `king*/solo*/charge*` 文案键均零引用；浏览器实拍五特效（phase 0→5 全部推进、约 10.5s 自动卸载、标题文案到位、粒子采样非零、控制台 0 error / 0 warning）。未动 Rust/词库；2026-10-31 复查补了 `buildGraph()` 幂等守卫后重跑：`vue-tsc` 退出码 0 + `npm run build` ✓ + `cargo test --lib` **98 passed / 0 failed / 9 ignored**（后端未改，仅确认无回归）。

## 阶段44 · 单词管理：纠正发音覆盖层 + 模块左右切换
1. **“上传后发音就变了”的难点不在写入,在“它能不能抢到播放权”**：德语日常链路只有一条（`speakGermanFile → synthesize_word`）,而 de 默认引擎是 `system`——旧入口里有一句 `if (!audioKey || engine === "system") { speakSystem(...) }` 的**同步早退**,根本不进后端。把覆盖层判定只加在 Rust 侧会完全失效。做法：该早退收缩为 `if (!audioKey)`,有 key 就先探覆盖层→再按偏好合成→否则系统语音；后端命令入口也先探一次作双保险。教训：**改“默认行为”前要先 grep 有没有提前 return 的快路径**,否则新逻辑只在非默认分支里生效。
2. **新增一层目录存储,必须先查“谁在遍历这层目录”**：`clear_word_audio_in` 把 `voices/` 一级当 `lang`、二级当 `engine` 扫删——不显式跳过 `override` 的话,配置页的“覆盖重渲染”会把用户上传的音频当缓存删掉（不报错,只是“发音莫名又变回去了”）。任何新增旁路目录都要回头核一遍全部“扫盘”型函数（清理/统计/渲染/打标）。
3. **判定要放在它所属的语义入口,不要塞进公共实现**：最初把覆盖层优先写在 `synthesize_word_impl` 里,而批量渲染（voices.rs 后台循环）也调该实现→用户音频被当引擎缓存写进 `voices/<lang>/<engine>/<key>@…`,“恢复默认发音”后残留一份纠正音副本。改为只放在 `synthesize_word` 命令入口,impl 保持纯净化（顺带避开 clippy `too_many_arguments`：本来加个 `allow_override: bool` 也能过,但那是把语义错伪装成绿）。另注意“指定单词渲染”对已纠正的 de 词会直返用户音频、不再落引擎缓存（无脏数据,但也不新增缓存）。
4. **打标用“整页扫一次 + HashMap 回查”,不要逐词 `is_file`**：`search_words` 只需一次 `read_dir(override/de)` 建 `key→ext` 映射,再按 `voice_prefix_for_table(table)_id` 回查。关键在前缀映射与落盘同源：前端也得同一张表（`words→noun / verbs→verb / …`,gender/plural 同词表故共用 `noun_`）,否则“标了已纠正的词”与“播放拿到纠正音的词”不是同一批。
5. **会话缓存与磁盘写操作必须成对失效**：新增 `invalidateAudioCache(key)` 同时清合成缓存 `stCache`（按 `:key@` 子串剔条）与覆盖层 `ovrCache`,`set/delete_word_audio_override` 与 `clearWordAudio` 内部自动调——否则上传完同会话试听还是旧 data URL（典型的“我明明传上去了怎么没变”）。`ovrCache` **连 null 结果也存**：不存则日常每点一个词都多一次 IPC 探测。
6. **上传通道直接抄已有先例,不因为“没插件”就拉依赖**：项目只装了 `plugin-opener`,没有 dialog/fs。沿用主题自定义背景图的写法：隐藏 `<input type=file accept=".aac,.m4a,.mp3,.wav" class="hidden">` + `FileReader.readAsDataURL` 拆 base64 → 命令侧 `b64_decode` 落盘（顺手把 theme_bg.rs 的本地 `b64_decode` 上提为 `voices::b64_decode` 共用）。全页共用一个隐藏 input + `voiceTarget` 记目标词,避免每行一个实例。
7. **“上下平铺改左右切换”不是只换包裹层**：除了沿用 SettingsView 的 `TABS/TAB_META/activeTab + v-show`（用 `v-show` 而非 `v-if`,否则切标签丢检索结果）,还要清理旧折叠状态：`addOpen/trashOpen/toggleAdd/toggleTrash` 全删,`askDelete` 里的 `if (trashOpen)` 改成 `if (activeTab === "trash")`,回收站“展开即拉列表”改成 `watch(activeTab)` 首次切入才拉,并补一个显式“刷新”钮（原来靠折叠开关注发请求,现在没这个边了）。非管理员 `visibleTabs` 只留检索。
8. **错误码与三语文案是一体的**：后端只抛 `SCREAMING_SNAKE_CASE`（`INVALID_AUDIO_FORMAT/AUDIO_TOO_LARGE/AUDIO_EMPTY/INVALID_LANG/VOICE_DIR_MISSING/VOICE_WRITE_FAILED/AUDIO_DECODE_FAILED`）,前端 `errors.ts` 靠 `error.<CODE>` 映射;漏一个键不报错,只会弹“操作失败”——用户与开发者都看不出原因。校验脚本不能只比叶子键数,还要比**键集合差集**（本次三语 588/588/588 且 MISS/EXTRA 为空）。前端另外先拦一道格式/8MB,才能不靠 IPC 就给出可读提示。
9. **未实测项要写进交付而不是混进已完成**：AAC 实为 ADTS,`audio/aac` 在 WebView2 能否解码本轮只做了静态验收（m4a→`audio/mp4` 标得稳）,已记入 PROJECT_MAP “待实机抽听”；失败也不会断音（`audio.onerror → degrade → 系统语音`）,但“能降级”不等于“已验证”。

验证：`cargo test --lib` **98 passed / 0 failed / 9 ignored**（新增 4 个覆盖层单测：base64 往返、写/探/列/删 round-trip 含穿越与非法 lang 拒绝、覆盖层优于合成缓存且扛得住 `clear_word_audio_in`、`mime_of` 覆盖上传格式）、`cargo clippy --all-targets -- -D warnings` 0 warning、`npx vue-tsc --noEmit` 无输出、`npm run build` ✓、i18n 三语 588/588/588 零差异。

## 阶段43 补丁 · 特效卡顿审查 + 160 BPM 太鼓 Boss 战 BGM 重做
1. **“动画卡”先看四个固定犯人头**：① Canvas2D `shadowBlur`（每次带阴影的 draw 都要重算一张高斯图，常驻发射的火星类必然掉帧）；② 逐粒子 `save/translate/rotate/restore`（几百次/帧的状态栏抖动）；③ CSS 合成陷阱：给一直在动的元素挂 `filter: drop-shadow`、在 `@keyframes` 里**动画 `filter`**、全屏 `mix-blend-mode: screen`（逼浏览器每帧回读背景）；④ 高分屏 canvas 填充率（dpr 2 意味着 4 倍像素）。本项目全部踩过，全部改掉：光晕用预渲染径向渐变贴图 `drawImage`、顶点在 JS 里旋转、去掉 filter/blend 改用真渐变层 + `will-change: transform`、dpr 夹 1.5 并加总像素预算。**先减每帧固定成本，再谈降粒子数**。同理，**一次性把 10 秒音频全部排期也是在主线程卡帧**（数百至上千 AudioNode 同帧创建，且与 canvas 初始化挤在同一帧）→ 标准做法是 **lookahead 调度器**（`setInterval` 25ms，向音频时钟前多排 150ms），时序精度反而更好。
2. **帧时要用 rAF 采样量，不能靠目测**：加一个临时采样器（推 `now - last` 入列，算 avg/p95/p99/max + 统计 >25ms 次数）并配**空白对照轮**（同窗口不放特效）。本次采到基线 avg=8.8ms、三档 8.5–8.7ms → 证明特效已几乎不增加帧时。⚠ **自动化环境里两个数据陷阱**：CDP 截图自己会产生 >25ms 的长帧（计时与截图必须分轮），标签页 `document.hidden` 会暂停 rAF（测出 1000ms+ 的假帧）；小视口测不出全屏填充率，结论不能外推。
3. **音画同轨光有“共用常量”不够，还要共用节拍网格**：上一轮复盘说“时间轴单一真源”是不够的——旧锚点 1200/4000/7000ms 与旧 BPM（92/128/150）的拍子网格本来就无交点（1200ms 在 92BPM 上是 1.84 拍），再同源也只是“同一组错的数字”。正确做法：**由 BPM 反推网格，锚点取 `FX_BAR_MS * n`**，视觉强拍必然落在小节头鼓上；舞蹈周期取整拍（`FX_BEAT_MS * danceBeats`）同理。⚠ **共网格还不够，零点也得共**：舞台用 `window.setTimeout` 从挂载那刻起算，而音频为了不把首步排到过去要留 pre-roll（`t0 = currentTime + 0.08`）→ 所有画面锚点系统性比对应鼓点**早 80ms**（正好在“踩不准”的敏感区）。做法：把 `FX_PRE_ROLL_MS` 也放进单一真源，舞台 `at(ms)` 统一 `+ FX_PRE_ROLL_MS`。
4. **“不够燃”不是音量问题，是编曲密度与律动问题**：初版三档各自 BPM、和声全用同一套三和弦上行，听感像音阶练习。重做按用户 brief 逐项落地：160 BPM 统一速度（**档位不是换配器，而是换整首曲子**，见第 9 条）、太鼓「咚/喀」代替通用 kick、弦乐 8/16 分 **ostinato**（紧张感主要来源，双锯齿 + 快起快收 + 一撮弓噪）、铜管起音频率上滑（bwah）做冲锋主题、失真贝斯走**共享 waveshaper 总线**、定音鼓/大锣/riser/sub drop 做段落过渡；和声走向与收尾均按档位各自成套（solo：D 小调 i–VII–VI–VII 停属和弦 V → 循环回主不突兀，用户要“可循环”；king：收 D 大调；charge：收 bII 不解决）。层次递进＝小节 0 铺垫→1–2 加入全组→3–4 铜管主题→5–6 全奏与三记齐奏。
5. **多层叠加的峰值一定顶爆 destination**：镲 0.11 + 太鼓 0.62 + 底鼓 0.5 + 贝斯两层… 同帧相加轻松过 1.0，而压限器（-11dB/8:1）不能保证输出≤1。总线尾端再加一道 `gain 0.62` 安全垫；“黑暗粗粝”靠 waveshaper 谐波（`tanh(x*3.4)*0.8`），**不能靠数字削波**（那就是爆音）。同理，踩镲/颤弓铺满 16 分会和军弦互掘，高潮只给拍点。
6. **调度器要能“落后重对齐”**：`setInterval` 在窗口被后台节流/主线程长冻结后会攒一堆过期步，直接排下去就是“几十个乐器在同一帧开火”。做法：`nextTime < now - 0.05` 时按 `ceil(偏差/S16)` 整步丢弃追赶（`step` 与 `nextTime` 同步前推）——**只丢步、不重定网格**，拍子不会漂。
7. **半透幕布不代表底层页面已经不花钱**：LearningView 接入时只挂了舞台、底下整页照旧渲染 → `bg-white` 头部从幕布后透出白块，带 `backdrop-filter` 的磁贴还在参与合成。改成模板分叉（舞台与页面为并列根节点，页面 `v-show="!finished"`）：`display:none` 才真不进渲染树（`visibility:hidden` 不够硬）。注：Vue3 多根节点仅当外层有 `<Transition>` 包路由才会警告，本项目 `App.vue` 直接 `<router-view />`，安全。
8. **自适应画质比写死参数靠谱**：帧时 EMA（`0.85/0.15`）驱动 `quality`（>34ms→0.45、>25ms→0.7、<19ms→1），所有发射数量走 `q(n)`，氛围层间隔同步变长。这样强机不浪费、弱机（或集显满屏）自动降载，不靠猜一个固定上限。
9. **“档位差异”只做到配器层是不够的，听感仍是同一首曲子**：上一版三档共用一套 `ROOT/CHORD/OST` 与一个 `playStep()`（靠几个 `if (tier === …)` 换太鼓型与密度），用户直接反馈“要 3 个动画对应 3 个不同音效”。靠 `if` 打补丁收不拢——三档本质上就是三首不同的曲子。正确的做法是**四个维度同时分岔**：① 调性进行（小调开五度进行→D 大调Picardy 解决 / 自然小调→停属和弦 / 弗利几亚 bII→不解决），② 鼓组律动型（half-time 帝王步 / 四踩+backbeat / 16 分战鼓），③ 主奏音色与主题动机（铜管号角 / 拨弦独声线条 / 失真贝斯低吼 riff），④ 开场第一声与炸点 `hit()` 的组成。代码上也从“一套逻辑 + 分支”改为 `SCORE_FN: Record<FxTier, (s,t)=>void>` 路由到三个独立编排函数（共用同一节拍网格与乐器原语）——**数据结构分束、函数分束，才不会再听回“同一首曲子”**。共享的应该只有“网格、音色库、总线与安全垫”。
10. **拼接渲染的多条 i18n 文案要当“一整句”读一遍**：FxStage 把 `fx.soloTitle` 与 `fx.soloSub` 同屏上下排，但两个 key 分开写、分开审，于是“千军独秀”配上了“万军中挺立”——数字意象互相矛盾（千军 vs 万军）。旧文案还被写进了 `bgm.ts` 的设计注释里，改文案不动注释就会反复回流。验收手段不能只算“三语键数一致、无缺失翻译”（那种检查只守得住键位），必须把同一画面内的 `title + sub + line` 拼成完整文本目测（或一个临时探针页把三档文案一次性列出），且改文案时全局 grep 旧串确认注释/文档一起同步。
11. **主音量包络会静默吃掉最后的音符**：总线写成“最后 0.7s 淡出”，而三档的终止式（加冕和弦/大锣/重击）排在 9.375s 与 9.75s → 指数插值 `10^(-4·Δ/fade)` 算下来 9.75s 处只剩 **−50dB**，听感上“三记齐奏”只响了一记半，10 秒的情绪收尾塌掉。这类 bug **不报错、不响、编译也看不出来**，只能拿“最后一个事件落在哪一拍 × 当时增益多少”反推。做法：终止式整体前置、砸在 tail 锚点（9000ms）上，只留最后 0.4s 淡出（三记齐奏不必等距，强-弱-点缀一样成立）。
12. **全屏覆盖层不会接管 window 级监听**：特效期间页面整片 `v-show=false`，但 `useHotkeys` 是 `window` 上的 keydown，仍然生效 → 10 秒里 Esc 会换范围（背地里 `loadCounts()` 跑两次）、空格会盖着燃曲念单词、← 会回看并重启朗读定时器。同理，进舞台前已排期的 0.8s 自动朗读定时器会正当头落在燃曲上。做法：在 map 工厂开头按状态短路（`if (finished.value) return {}`，而不是在每条 handler 里写 if），并把“进舞台前清待发音效/定时器”写进触发分支。
13. **同名指标两处算法不同就是逻辑冲突**：特效行“错题 N 道”用裁定口径（题量−答对，含未答），而结果页按钮“查看错题 (n)”用 `!correct && answered`（不含未答）→ 中途收卷会出现“错题 15 道”→下一屏“查看错题 (0)”。更阴的是它下面的**列表**用 `!r.correct`（含未答），即按钮计数连自己展开的列表都对不上。教训：凡“错题/已学/未学”这类跨页同名词，只允许一条公式（最好抽成共享函数），学习端也改成 `questions.length - 答对数` 而不是自己数 `!correct`（后者靠按钮 disabled 撑住“末题必先作答”这个不变量，一旦加跳过就是档位漂移）。
14. **一次性的音频图配可重复的播放入口=节点堆积**：`playFxBgm()` 每次都 `buildGraph()` 新建 compressor+安全垫+三条子母线并接到 destination，`stopFxBgm()` 只把增益拉零、从不 `disconnect()`，而模块级 `bus/drumBus/stringBus/brassBus` 会被下次播放覆盖 → 旧链只剩“图上连接”一条引用路径。做法：图只建一次（`if (bus) return true`），每次播放只复位 `bus.gain` 包络（`cancelScheduledValues` + 重排 ramp 足以从静音拉回）。

---

## 阶段43 · 结算庆祝特效（学完/测完 10 秒动画 + 燃曲）
1. **音画同轨不能各写一套时间常量**：最初想给 BGM 单独写“1.2s 落鼓”、给动画单独写 CSS 百分比。两边一旦有人改数字就错开。做法：`FX_TIMELINE` 作为唯一真源，`bgm.ts` 的段落起点 `SECTIONS` 与 `FxStage` 的 `at()` 锚点全部取自它，BPM 也放进 `FX_TIERS` 由 `danceCycleMs()` 反推舞蹈 `animation-duration`——**一个时间轴驱动三层（粒子/舞蹈/落鼓）**，改数字只会整体平移不会错位。
2. **Web Audio 排期源必须登记并统一收尾**：10 秒里几十次 `osc.start(t)`/`bufferSource.start()`，如果只靠 `stop(t+dur)`，用户点“跳过”后它们仍会在后台响完；反复进出结果页就是噪音墙。做法：每个源创建后 `keep(node)` 入 `live`，`stopFxBgm()` 先把总线 `setTargetAtTime(0)` 淡出、90ms 后统一 `stop()`（已结束的源 `stop()` 会抛，try/catch 吞掉）。**组件 `onBeforeUnmount` 必调**。
3. **特效开关与声音开关要分层**：`fxOn` 只决定放不放动画，燃曲另走阶段32 的 `soundOn`。“动画开 + 声音关 = 静音动画”是两个正交偏好，在 bgm 里再判一次 `soundOn.value`，而不是在舞台入口判。
4. **“先放特效再露结果”的初值必须在 setup 定**：若 `showResult` 先 `true`、`onMounted` 里改成 `false`，会先闪一帧完整结果页（用户能瞥见分数，动画白放）。另外必须防重播：`router.back` 重回 `/test/result` 会重新 mount，用 `sessionStorage` 记 `${feature}:${startedAt}` 作为本次测试的 runKey，放过就不再放；学习模式同理用 `fxPlayed` 幂等标志（prev/next 回看末题不重复触发）。
5. **学习模式根本没有“学完”这个状态**：`next()` 在末题是个静默 no-op（`if (idx < len-1)` 不成立就什么都不发生），所以根本没有地方能接“学完”。新增特效必须自己补 else 分支 + `finished` 态，并决定播完去哪（本组已清空，留在末题无意义 → 退回选块屏 + `loadCounts()`）。特效关闭时保持原行为，不顺手改旧交互。
6. **粒子引擎的 `resize` 监听要在 `destroy()` 里摘**：第一版把 `addEventListener` 写在工厂函数尾部（与 `return` 同层），`destroy()` 只 `cancelAnimationFrame`——舞台反复挂载会堆监听器。注册与反注册必须成对出现在同一个生命周期边界内。
7. **给子组件传字面量联合类型用静态 attribute**：`<ThemeCharacter :size="'home'">` 被 vue-tsc 推成 `string`，报“Type 'string' is not assignable to '"speaker" | "home" | "bubble"'”；写 `size="home"` 即可。模板里的枚举 prop 默认先试静态写法。
8. **keyframes 放全局、组件只写 animation-name**：Vue scoped 只重写**声明在同一块 scoped style 里**的 `@keyframes` 名。本项目已有 `yg-tile-in`/`yg-pulse` 放在 `style.css` 尾部的先例，`yg-fx-*` 跟着放全局，避开作用域改写的心智负担（也让主题层能复用）。
9. **零素材传统的边界**：三档 10 秒编曲用 330 行合成代码换来 0 音频资源、FxStage chunk 15.1 kB（gzip 6 kB）。换成真音频文件“特别燃”的质感确实更好，但要进 `bundle.resources`/许可审查/包体，所以先合成；日后若要换真曲，只需替 `bgm.ts` 的 `playFxBgm` 内部实现（接口不变，舞台无感）。
10. **视觉功能必须实拍验收，不能只看 build 绿**：`vue-tsc` 能保证类型，保证不了“幕布不白屏、角色不丢、标题不超屏”。做法：临时加一个无守卫的 `/fx-preview` 路由直挂组件（绕开 Tauri `invoke` 与登录），用浏览器逐档实拍早/晚帧，并采样 canvas 不透明像素（242→24964）证明粒子在动；验完删临时路由与临时视图。另：`prefers-reduced-motion` 命中时直接不播（无障碍兼退路）。

验证：`vue-tsc --noEmit` 无输出、`npm run build` ✓（FxStage chunk 15.1 kB / gzip 6.0 kB）；i18n 三语叶子键 563/563/563 零差异；浏览器实拍 king/solo/charge 三档各早、晚两帧，控制台零 error/warning，10 秒自动卸载与“跳过”均生效（未动 Rust，`cargo test` 本轮不适用）。

## 阶段42 · 复数识别（第 6 功能，仿阴阳识别）
1. **题型不能靠 item 字段猜**：ReviewView/BattleView 原本用 `item.gender ? 'article' : 'meaning'` 推断题型。复数识别与 gender 同源 words 表，`ContentItem` 同样带 gender，于是复数题被当成冠词题渲染 GenderOptions、答案也对不上。题型只能有单一来源 `featureStore.meta(feature).quizType`；新增题型前先 grep 全仓 `gender ?`/`quizType ===` 一类推断。
2. **答案藏在 number 组 = 必须按题型隐藏**：`ContentCard.sectionVisible` 原本只在 article 时隐藏 number 组（防 der/die/das 泄露）。复数题的正确项就是 `plural_format`，不一起隐藏等于把答案摆在卡面上。正确判据是「`quizType === 'meaning'` 才显示 number 组」，即除含义题外一律隐藏。
3. **新增 feature 会静默打断音频**：`utils/tts.ts` 的 `audioKeyOf` 用 `<表名>_<id>` 拼 key，且只把 gender 映射成 noun。plural 不映射就会拼出 `plural_<id>`，永远 miss → 全部降级成系统语音（不报错，只是音色变了，最难发现）。凡新增复用 words 表的 feature，映射表必须同步。
4. **无复数词会让选项退化成 `-`**：若把过滤放在 assemble 里，`plural_format='-'` 的 236 个词仍会被随机取到，正确项与干扰项都可能是 `-`，三张卡长得一样。必须在 SQL 源头（CTE 外层 WHERE）过滤，让该 feature 的词量统计本来就只含可出题词。
5. **“形似干扰”不够，必须同源**：最初实现从全库随机取 60 个词的复数、按相似度取 top2，结果两个错误项都是**别的单词**（Kontakte 旁边站着 Kontinent、Autos）——用户一眼就能靠“哪个像这个词的亲戚”排除，等于送分（用户实机反馈后推翻重做）。正确做法：干扰项只能由**目标词自身**派生——先 `plural_stem` 剥出词干（Kontakte→Kontakt、Bücher→Büch），再用 `join_tail` 换词尾（Kontakten/Kontakter/Kontakts、Büchen/Büchs），并额外造一份去变音变体（Buch→Bucher）当高频错法。
6. **自造变形要防“拼写事故”**：直接 `stem + tail` 会拼出 Leutee、Bahamass、Kontaktn 这类明显不是复数的乱码，反而让用户一秒排除。拼接必须过滤：末字母与词尾首字母相同不拼；单 `n` 只接以 e 结尾的词干；`nen` 只接 -in 名词；`s` 不接咝音（s/ß/x/z）结尾。已复数的词（Bahamas/Leute）不剥词尾，只在原形后续尾（Bahamasen / Bahamase）。
7. **变体还要避开库里真实词条**：自造形偶尔会撞上别人的拼写（如 Buchs），一旦落进选项就变成“另一个单词”，又回到被一眼排除的老路。做法：assemble 时取整张 words 合并表的词条拼写（主形 + 解析后的复数形），撞形的变体排到最后；必要时仍作兜底（宁可略生硬也不能少一张卡）。真实 460 词探针：每题都能凑齐 2 个不同干扰（parse_fail=0 / bad_options=0）。
8. **前后端解析口径必须逐字一致**：同一个 `plural_format` 前后端各解析一次（Rust `parse_plural_word` / TS `parseNounForm`）。漏掉末尾 `[音标]` 或 `der/die` 双写，就会出现“用户选的卡与系统判定的答案不同形”这种极难复现的错。改任一侧都要同步看另一侧。
9. **新 feature 不要顺手开放全部模块**：复数题是形态选择，塞进听力/听写/闪卡/消消乐（听音/拼写/词义配对）只会错位。除首页隐藏外必须加路由守卫，否则手敲 `/f/plural/listen` 能直达；导入入口同理——同一张 words 表不设两个导入目标（plural 下回落到 noun）。
10. **行为表无 CHECK 约束是设计红利**：`learned_words`/`test_details`/`srs_plan`/`mistake_book`/`battle_progress` 的 feature 列是裸 TEXT，加 feature 不需要迁移。反过来说，任何“给 feature 加枚举约束”的念头都会把以后的扩展变成一次数据迁移，不要加。
11. **新功能要先跑真实全量数据再收工**：单测只能证明算法自洽，“每题都能凑齐三项”这类结论必须用生产库验证。做法：在 commands 里加一个 `#[ignore]` 探针测试，直连 `resources/base.db` 对 460 个有复数词逐条跑 `plural_distractors`，统计“凑不齐 2 个不同选项”的词数并打印抽样选项；验完即删，不留在仓库。

验证：`cargo test` **93/93**（含 5 个复数单测；补丁后新增排重单测，共 6 个 / 全量 94）、`cargo clippy --all-targets` 0 warning、`vue-tsc --noEmit` 无输出、`npm run build` ✓；真实库探针 460 词：parse_fail=0 / bad_options=0，抽样 Ängste→Ängsts+Ängsten、Bahamas→Bahamase+Bahamasen。

## 阶段42 补丁 · 全项目逻辑审查（新增 feature 后的系统性自查）
1. **「词表→feature」白名单是新功能最容易漏的坑**：`wm_features_of("words")` 只写了 `["gender","noun"]`，漏了 plural。它看着无害（只是个 `&'static [&str]`），实际是 `migrate_word_progress` 拼 `feature IN (...)` 的唯一真源，管着六张行为表——管理员一编辑 base 名词，该词的复数识别进度就永久挂在被合并视图屏蔽的旧 id 上，静默丢数据。这跟阶段41 审计修的是同一个根，只是这次是新 feature 自己漏登记。**凡是「按 feature 收窄」的集合（迁移、清理、统计），加功能时必须逐处盘点**，grep `feature IN` / `wm_features_of` 这类函数名比 grep 字面量可靠。
2. **前端映射表同样是白名单**：`WordMapView.TABLE_OF` 没有 plural 键，`hitTables.value[TABLE_OF["plural"]]` 变成 `hitTables[undefined]` → 搜索态复数页签永远置灰、命中点阵永不点亮；`moduleTotal` 借 `PIE_SEGMENTS.find(table)` 反查，也直接返回 0（徽标 0，墙上却挂着 460 个节点）。**两处都不报错，只是安静地显示空态**——这类「Record 查不到键」的 bug 前端没有任何编译期保护，新增枚举值后要专门回头扫一遍所有 `Record<string, ...>`。
3. **子集功能不能复用超集计数**：plural 的词集是 words 的真子集（696→460）。若只把 `TABLE_OF.plural` 指到 words 就收工，徽标会显示 696 而地图渲染 460 个节点，仍然对不上。正确做法是后端补一个 `WordTableCounts.plural = count(Feature::Plural)`，并且**不计入 total**，否则同源词被双计、饼图百分比失真。
4. **「排除其它单词」的集合要看全表而不是看本题库**：干扰项变体池的排重集合原本只收 `v_all_plural`（460 个有复数词的主形）。于是「撞上 236 个无复数名词」和「撞上别的词的复数形」都不算撞——而这两种情况在用户眼里都是「站了个别的单词」。排重必须覆盖整张物理词表，且每词的**主形与复数形都要入集**。
5. **`to_lowercase` 判后缀 + 按字节切片是隐患**：`plural_stem` 用 `correct.to_lowercase().ends_with(t)` 判断，再 `&correct[..correct.len() - t.len()]` 切片。`to_lowercase` 对非 ASCII 可能改变字节长度（`ẞ` → `ß` 是 2→3 字节），一旦长度变了，切片就不保证落在字符边界，轻则截错重则 panic。用 `to_ascii_lowercase()` 判 ASCII 后缀才是安全的（这里要匹配的后缀本来就全是 ASCII）。
6. **结果页题型要跟着「这次测的是什么」而不是「当前选的是什么」**：`ResultView` 用 `featureStore.meta()`（全局 currentFeature）推 quizType，而 TestView 早已用 `store.feature`。三态题型（article/plural/meaning）上线后，测完 A 功能直接访问 B 功能 `/test/result` 会把冠词题的答案按复数词形渲染。**一个概念只能有一个权威来源，跨页传递的状态优先取「产生它的那次会话」而非「当前界面」**。
7. **审查手法：先列「新增 feature 会碰到哪些分支」再逐个销账**。本次穷尽性核对通过：`cte/view/feature_key/build_item/table_of_feature/run_import/learned_sub/tested_sub`、六张行为表的 PK/UNIQUE 与 `reset_mode_progress` 的参数化、`word_map_search_items`（只遍历四张物理表，同源 words 查一次即覆盖 plural）、i18n 三语叶子键数、router 与 HomeView 的双保险、`audioKeyOf`、`testStore.correctText`。把「通过项」也写下来，下次审查只需检查清单是否变长。

验证：`cargo test` **94/94**（新增 plural 干扰排重单测、迁移单测补 plural 断言、counts 补 plural 断言）、`cargo clippy --all-targets` 0 warning、`npm run build`（vue-tsc + vite）✓。

## 阶段41 补丁 · 五功能数据审计与修复（真实库）
1. **审计口径陷阱**：判断「词是否还在」不能只看 `word_id ∈ base∪overlay`——被 `word_edits` 覆盖的 base 行仍物理存在，但合并视图已屏蔽它。必须按 CTE（base 剔除被覆盖行 + overlay 副本）判断，否则漏报。本次 6/6/1/7 条不可见引用全藏在这里，裸表口径显示「0 孤儿」。
2. **根因 1：编辑覆盖未迁移进度**：`update_word_core` 首次编辑 base 行会复制副本并调用 `migrate_word_progress`（迁移 learned/srs/srs_graduated/mistake/listen/test_details）。10/27 02:55 那次编辑发生在旧二进制上，6 张行为表的旧 id 一条都没迁走 → 同一词在 `learned_words` 里新旧 id 各一行，旧行对合并视图不可见：已学数虚高、SRS 记录永远不到期、历史答题指向不存在的词。
3. **修复 1（用户裁定：保留 die，只合并进度）**：按 394→1000208 / 398→1000209 / 399→1000207 改指。有唯一键的表必须先 `DELETE` 同键冲突行（保留副本上的近期记录）再 `UPDATE`，否则撞 PK 整段回滚；`test_details` 无唯一约束，直接 `UPDATE` 保住历史。结果 learned 1636→1633、listen 1383→1380、全局 `COUNT(DISTINCT word_id)` 856→853，5 功能不可见引用全部归零。
4. **根因 2：题数 ≠ 明细数**：`submit_test_core` 的 `qc` 直接取前端 `questionCount`，与 `details.len()` 无校验；前端未答完也会提交，于是留下「10 题 2 明细」，`accuracy` 以设定题数为分母被低估。11 条全部落在 10/19–10/24，属历史遗留，与阶段41 无关。
5. **修复 2（用户裁定：删除）**：连同明细删掉这 11 条（records 47→36、details 1647→1618）。之后题数/明细数/正确数三者完全对齐（1618/1618/1585 求和），且明细无悬空。
6. **迁移演练结论**：审计时真实库仍是阶段40 schema（4 张词表带 UNIQUE、`import_history` 无 dedupe），说明新版尚未启动过。在真实库副本上跑完 `migrate_drop_word_unique`+`ensure_import_history_columns`：4 张词表全列 hash、15 张行为表 hash、`sqlite_sequence`、5 功能可见词数（903/186/128/273）全部一致，重复插入成功（1000210）→ 下次启动无损。
7. **改数据的三道闸**：先导出备份（本次 `overlay_export_1793080230.db`）→ 在副本上演练并跑完整校验 → 再对真实库执行。注意写 `%APPDATA%` 超出沙盒工作区，命令会被拒绝，需要提权运行。
8. **遗留（用户已知）**：3 条副本保留 `die`，但词卡单数行仍是 `der Kontakt`；要彻底消除矛盾，得在编辑校验里禁止「改冠词却保留单数格式」，或让单/复数格式随冠词联动。

验证：修复后 5 功能不可见引用全 0、`learned` gender 629 / noun 650、records 36 条题数不符 0、明细悬空 0、唯一键重复 0；修复前的副本演练与真实库结果逐项一致。

## 阶段41 · 导入前可选单词去重（关闭 = 强制新增重复词）
1. **“不查重直接写”在唯一约束下等于整批失败**：`words` 有 `UNIQUE(german_word, gender)`、其余三表 `UNIQUE(german_word)`，关掉去重后同一拼写 INSERT 直接撞键，而事务是「全有或全无」，结果是整次导入 ROLLBACK + `写入失败: UNIQUE constraint failed`——用户看到的不是“重复词”，而是“导入失败”。所以要不要支持“强制重复”必须在数据层先表态，不能只在前端加个开关。
2. **SQLite 不能 DROP 约束，只能重建表**：`ALTER TABLE ... DROP CONSTRAINT` 不存在。做法是从 `sqlite_master.sql` 取出原建表语句 → 用括号配对剥掉 `UNIQUE(...)` 子句（连前面的逗号一起删，否则残留 `, )` 是语法错）→ 把表名换成 `<t>__nu` 建新表 → `INSERT ... SELECT *` 搬行 → DROP 旧表 → RENAME。全程单事务，失败即 ROLLBACK。
3. **重建必须显式带走原 id**：`test_details` / `mistake_book` / `learned_words` / `srs_plan` 的 `word_id` 全指向词表 id，若让 AUTOINCREMENT 重新发号，用户进度/错题全成孤儿数据。必须 `INSERT INTO 新表 SELECT * FROM 旧表`（含 id 列）而不是逐列隐式插入。同理：DROP 会删掉 `sqlite_sequence` 行，但带 id 回插会自动重建并把 seq 抬到 max(id)，之后 `ensure_overlay_*_seq` 再抬到 999999 就安全了。
4. **`sqlite_master.sql` 不带结尾分号**：直接拼接 `{ddl}\nINSERT ...` 会得到 `) INSERT` → `near "INSERT": syntax error`。拼接前必须 `trim_end_matches(';')` 再补一个分号（真实库里 `words` 的建表语句还把 `word_class` 挤在 `created_at` 同一行——列顺序与当前 DDL 不一致很正常，重建只能依赖 `SELECT *` 而非写死列名）。
5. **迁移必须幂等且有“已完成”判据**：用建表语句里是否还含 `UNIQUE` 当开关（而不是再加一个版本号），否则每次启动都重建一遍词表；不能借用 `SCHEMA_VERSION`，那个版本一变会把 4 张行为表 DROP 掉清空用户进度。
6. **“关闭去重”需同时关掉两层查重**：一层是 `load_seen`（库内已有词），一层是写入后 `seen.insert`（**同文件内重复**）。只关前者不关后者，同一份 JSON 里的重复行仍然会被跳过，用户会感觉“开关没生效”。正确写法：`seen` 置空 + 仅 `if dedupe { seen.insert(...) }`。
7. **历史表加列要留默认值**：`import_history` 补 `dedupe INTEGER NOT NULL DEFAULT 1`，老行自动视为“当年开启了去重”，不要写 NULL；前端历史列也不能把“无值”渲染成“关闭”。列表 SQL 是显式列名，加列后所有 `r.get(n)` 下标要重新数（本次 `error_msg/created_at` 从 9/10 移到了 10/11）。
8. **改约束会连带炸旧测试**：`update_word_core_rejects_bad_input_and_rolls_back_on_failure` 原本靠“撞 UNIQUE”制造 UPDATE 失败；约束一删，它就变绿了。改用测试内 `CREATE TRIGGER ... BEFORE UPDATE ... RAISE(ABORT,'boom')` 注入失败，才能继续验证“副本已建但更新失败必须整段回滚”。凡测试依赖某个约束，改约束时先把测试里的“失败手段”换掉，别直接删断言。
9. **迁移要在真实库副本上跑一遍再收工**：单测只能用自造的简化表，真实 overlay 库的 DDL 才是最终形态（列顺序不同、被 ALTER 追加过列）。做法：把 `%APPDATA%/com.yougerm.app/yougerm_overlay.db` 拷一份，用 Node 复刻同一算法 + `node:sqlite` 跑一遍，对比迁移前后行数/maxId/行为表孤儿引用，再试插一条重复词；临时脚本用完即删。
10. **产品边界不要一刀切放开**：导入关闭去重 = 允许重复，但单词管理的“新增”与回收站的“恢复”仍拒绝同拼写——这两个入口是管理员手输，放开只会制造肉眼无法区分的重复行。同一概念在不同入口可以有不同严格度，但必须在文档里写清。

验证：`cargo test` **87/87** 无 warning、`cargo clippy --all-targets` 0 warning、`vue-tsc --noEmit` 无输出、`npm run build` ✓；真实 overlay 库副本迁移：210/38/31/8 行与 maxId 全部不变，重复插入得到 1000210。

## 阶段40 · 名词卡单复数对照（NumberCompare / nounPlural）
1. **差异展示先认清「数据形状」**：`single_format`/`plural_format` 是一条混合串——`der Arzt [deːɐ̯ aːɐ̯t͡st]`（冠词 + 词形 + 音标），直接两段并排字号一致，差异就被埋进一长串字符里。必须先拆段（冠词/词形/音标各占固定视觉位），再在词形这一段内做对比；否则再怎么调字号/颜色也只是「两个长胶囊」。
2. **先折叠变音再比 LCS**：`a→ä` 若按原字符比较，会被判成「删一个 + 增一个」，结果整个词都被标成差异（满屏高亮 = 没有重点）。做法是 `fold()` 把 `ä/ö/ü/ß` 折回 `a/o/u/s` 后再算 LCS，命中但仍不等 → 标为 `swap` 并置 `umlaut=true`，这样只有真正变形的那一个字母被标出来。
3. **尾部连续新增 ≠ 中间新增**：只有「从复数末位往前连续 `add`」才是教材意义上的词尾（`Buch→Bücher` 的 `er`，chip 写 `¨+er`）；中间还夹着新增字母说明词干被动过（`radical`），chip 应说「词干变化」而不是硬报一个词尾。这个判定必须先算 `tail` 再 `midAdded = inserted - tail.length`。
4. **没有对比对象时不能拿空 diff 去渲染**：`sg.none`（Pluraletantum：Leuten/Alpen/Eltern 只有复数）或 `pl.none`（Biologie/Mannes 无复数）时 `diffForms` 根本不跑，分段数组为空 → 模板会把整个词渲染成空白，**词丢了**。必须回退成「原文单段 same」，并且只在 `pl.none` 时才给复数行画 `—`（单数行 `sg.none` 才画）。
5. **双性别冠词会吃掉词形**：`der/die Bekannte` 若正则只认单个冠词，`die` 会被当成词形的一部分，后续 diff 与冠词配色全错。冠词正则要允许 `der|die|das|…` 加可选的 `/(der|die|das|…)` 第二段，冠词配色取 `/` 前的第一段。
6. **差异高亮不得占用词性三色**：der红/die蓝/das绿 是全局铁律语义（冠词性别），只要把「新增字母」也染成红/蓝，用户就会误以为那是在标性别。对比高亮统一走 amber 系（新增=实心浅底 + 内下划线，变形=点线下划线），把红蓝绿留给冠词徽标。
7. **chip 要说人话，术语要短**：`¨+er` / `+n` / `+nen` 是德语教材通用记法，比「复数词尾变化」一类的句子更快被扫到；例外态（单复同形/词干变化/无复数/无单数）必须落到文字而不是留空 chip，否则用户不知道「为什么没有标记」。
8. **纯展示工具也要用真实全量数据回归**：只抽 5~10 个词看不出边界（本轮的 3 个只有复数的词、1 个属格单数、1 个双性别全是抽样碰不到的）。做法是 esbuild 把真 `nounPlural.ts` 打成 ESM，再用 `node:sqlite` 直读 `base.db` 跑全量 696 词，断言「音标丢失=0、无复数判定错=0、无词形=3（恰为那三个 Pluraletantum）」——临时脚本用完即删。
9. **改渲染不能碰「防泄露」约束**：gender 功能的 article 题作答前必须继续隐藏 number 组（否则 `der` 一露答案就出来了）。本次只替换 number 组的渲染组件，`STRUCT_ALWAYS`/`COLOR_GROUPS`/`sectionVisible` 一律未动——凡「美化某个 section」都要先确认它是否在「作答前可见」白名单里。

验证：`vue-tsc --noEmit` 无输出、`npm run build` ✓、696 词全量校验（`音标丢失=0 无复数判定错=0`）。

## 阶段39 · 七套主题视觉通透化（模块磁贴 / 主题材质 / 水族缸随主题）
1. **饱和实心底色并排 = “墙”**：`.yg-module` 是整卡 Tailwind 实底 + 全卡白字，14 张并排就成了一垛色块。收口：卡片本身只留“白玻 + 低透明度模块色柔光”，实色只留给小面积图标块（占卡面积 <15%），靠面积对比而非饱和度提神。
2. **磁贴不能 `overflow:hidden`**：掠光想靠伪元素滑入时，`overflow:hidden` 会连右上角待复习红点角标一起裁掉。改用 `background-size:240% + background-position` 动画在圆角内移动，布局与裁切均不变。
3. **入场动画用 `backwards` 不能用 `both`**：`both` 会把动画末帧 `transform` 永久锁在卡上，`hover` 的抬升过渡直接失效（表现为“死卡”）；`backwards` 只补首帧，结束后把 `transform` 交还给过渡。
4. **伪元素先用 `z-index:-1` + 父级 `isolation:isolate`**：染色层/掠光若盖在内容之上，白闪光会“吃字”；`isolate` 让负层级子元素留在自身层叠上下文内（不会跑到页面背景后面去）。
5. **不靠 `color-mix()` 降饱和**：旧 WebView2 不支持会直接掉色；用 `opacity` 控制整层染色，兼容性零风险。
6. **模块色一律取 `--color-*` 借力主题**：7 套主题早已重映射了 Tailwind 调色板，模块色写 `var(--color-blue-600)` 就能随主题自动换色相；若写死 hex 则要在 7 个主题块各抄一份，必然漂移。
7. **水缸纹理必须走令牌 + `background-image`**：在 `theme.css` 里直接覆盖 `background` 简写会被组件 scoped 样式反压；正确做法是主题只给 `--t-tank-tex/--t-tank-tex-size` 令牌，组件用 `background-image: var(--t-tank-tex), var(--t-tank-grad)` 拼层。
8. **删公共类要全量 grep 残留**：`.yg-module` 删除后 `FunctionSelectView` 仍引用（编译不报错、样式静默失效）；凡删 `@layer components` 类，必须搜索全部 `.vue` 确认零引用。
9. **子元素硬编码圆角会破坏主题差异**：底砂原写 `border-radius: 0 0 16px 16px`，在 spider（4px 直角）主题下就“破功”；交给外层 `overflow-hidden` 随 `--t-tile-radius` 裁切。

验证：`vue-tsc --noEmit` 无输出、`npm run build` ✓（纯前端视觉改动，未动 Rust 与 i18n 键）。

## 阶段38 · 数据安全与体验优化（回收站/备份、错误码化、快捷键、缓存与分页）
1. **软删除必须同时过滤 base 与 overlay 两个分支**：四张合并 CTE 的 overlay 分支原本**完全不过滤** `word_edits`（只有 base 分支有 `NOT EXISTS`）。若只给 base 加 `NOT EXISTS(tombstone=1)`，base 词确有副本时旧副本仍会从 overlay 分支漏出来——“删了还在”就是这么出现的。凡“合并视图屏蔽”，两个分支必须成对改，且每处都要能说清墓碑在哪个分支生效。
2. **`UNIQUE(table_name, base_rowid)` 会被多条 `base_rowid=0` 撞车**：纯 overlay 行（无 base 来源）的墓碑不能都写 0。约定纯 overlay 行记 `base_rowid = -overlay_rowid`（负号不进真实 id 空间，base 分支的 `e.base_rowid = b.id` 永不会命中负数），并把这条约定固化在表 DDL 上方——这类“隐式不变量”不写进注释，下一个人一定会写错。
3. **“行快照回收站”优于“墓碑留行”**：overlay 行本来就不该被墓碑遮挡（overlay 分支读不到 base），早期“留行 + tombstone”的设计会撞 `UNIQUE(german_word, gender)`——删掉的词占着唯一键，同名再新增直接失败。最终改为 `word_edits.row_snapshot` 存整行 JSON + 物理删行，回收站以 **`word_edits.id`（recordId）** 为主键而非词 id，恢复即按快照重新 INSERT，彻底绕开唯一键与 id 复用问题。教训：回收站要存“删除瞬间的快照”，不要指望被删行自己还在。
4. **恢复必须先查重再写入**：回收站里的词可能在它“死”之后被同名新词取代，盲目恢复会撞唯一键并报 SQL 原文。`restore_word_core` 先查合并视图同 `german_word` → `DUPLICATE_WORD`，快照失效 → `RESTORE_COPY_MISSING`，保持“只回收，不打架”。
5. **备份要在“没有打开的连接”时拷贝**：`backup_overlay` 必须在 `init_db` 真正打开 overlay 连接**之前**跑（纯文件拷贝，WAL 无并发写）；运行期要导出则用 `VACUUM INTO`（SQLite 自保证一致性，无需停服），不要用 `std::fs::copy` 拷运行中的 WAL 库——那会漏掉 `-wal` 里的最新事务。还原走 `restore_pending.db` 两阶段（写文件 → 下次启动替换），替换前自动留一份 pre-restore 底，并必须删掉伴随的 `-wal`/`-shm`，否则新库会被旧 WAL 回滚。
6. **错误码必须“后端只抛码、前端唯一映射点”**：后端一旦直接抛中文串，前端只能 `String(e)` 裸奔（本轮清了 37 处，比预估的 25 处多）。统一 `errText(e)` 走 `i18n.global.te("error.<CODE>")` 判定是否已登记，未登记 `console.warn` + 回退 `error.unknown`——**宁可让用户看到“未知错误”，也不能把 SQL/栈信息贴到脸上**；错误码对不上时应回去改后端，而不是在前端补正则猜文案（本轮就清掉了一处靠正则匹配中文的 `合成文本为空|过长|非法 sid`）。
7. **跨表分页必须先 count 再全局切窗**：`search_words` 查四张表，若每表各自 `LIMIT/OFFSET` 再拼接，翻页会重复/漏词。正确顺序：逐表 COUNT 得 `total` → 全局 offset 按表顺序逐表扣减 → 落到某表时取 `local_offset/local_limit`并递减剩余额度；同时四表 SQL 必须带稳定 `ORDER BY id`（否则跨页顺序漂移）。`has_more` 只能用 `(offset + hits.len() as i64) < total`——**Rust 里 `as i64 <` 会被当成泛型参数起点**，实测报 3 个 parse error + 命令宏找不到，一律加括号。
8. **取消渲染只能是协作式的**：Tauri 无法强杀工作线程，`cancel_render` 只置 `RENDER_CANCEL` 标志，真正停点在 worker 循环**开头**（每轮先查），命中则 emit `{done:true, cancelled:true}` 终态让前端复位 UI。`RenderGuard::drop` 必须**同时复位 `RENDERING` 与 `RENDER_CANCEL`**——只复位一个会导致下一轮一启动就自杀；同时前端还要用 `cancelRequested` 阻止本队列继续派发下一个音色。
9. **缓存目录与录音包同目录，删缓存必须白名单**：`voices/<lang>/<engine>/` 里既有运行时合成缓存（`<key>@<sid>-s<speed>-h<hash>.wav`）也有用户下载/录音包（`<table>_<id>.ogg|mp3|wav`）。按目录或按扩展名删都会毁数据，`is_runtime_cache` 只认“含 `@` 且以 `.wav` 结尾”；`clear_cache` 还要 `wm_require_admin`，且先在锁内校验、**放锁后再删文件**（避免长 IO 占着连接锁卡全应用）。
10. **快捷键要防“抢输入”与“抢默认行为”**：全局 `keydown` 必须忽略 `input/textarea/select/[contenteditable]` 与带 `ctrl/meta/alt` 的组合（否则设置页输路径时 1/2/3 会去答题）；空格/Enter 要 `preventDefault()`（否则页面滚动/重复触发按钮），并在 `onUnmounted` 解绑，否则路由切换后监听器叠加、一次按键答两题。可发现性同样重要：选项左侧 `<kbd>` 角标 + 设置页开关 + 首次进入一次性提示，缺一个用户就不会知道有快捷键。
11. **三语 i18n 必须同批落地，且改前先读原文**：给 `en.json`/`de.json` 补键时凭记忆猜英文锚点会 `Failed to match original_text`（本轮 `noResult` 就因臆测英文而失败，`word.showing/loadMore` 一度漏掉）。规矩：动 i18n 先用工具读目标块的真实内容，三语一次性改完；Vue 模板里用到的每个新键都要在三份文件里能 grep 到。
验证：cargo **84/84**、clippy `--lib --all-targets` 0 warning、`vue-tsc --noEmit` 无输出、npm build ✓。

## 阶段37 · 全项目审查修复（P0 数据一致性 / P1 事务 / P2 健壮性与口径）

1. **四张词表 id 各自递增会撞号，进度迁移必须按 feature 收窄**：`learned_words/srs_plan/srs_graduated/mistake_book/listen_progress/test_details` 都只用 `(word_id, feature)` 联合定位单词，noun 的 42 号与 verb 的 42 号毫无关系。base→overlay 副本换 id 时若只按 `word_id` 迁移，会把其它词表的同号进度整批劫走——必须 `AND feature IN (...)`（words 表同时服务 gender/noun，两者都要）。单测用“同号 verb 行不得被迁走”反向断言守住。
2. **base 行编辑 = 换 id，不迁进度等于全站失联**：copy-on-write 会把 base 行复制成 overlay 新行（id 从 <1e6 跳到 ≥1e6），合并视图此后只认新 id。旧实现只复制不改引用，用户的已学/SRS/错题/听力/历史明细全部挂在旧 id 上成为孤儿——必须在同一事务里把 6 张行为表迁到新 id（`memory_records/battle_progress` 无 word_id，无需迁）。
3. **校验必须放在 BEGIN 之前，且以 DDL 为唯一真源**：前端下拉曾放行 `des/dem/den`，与 `gender CHECK(der,die,das)` 必然冲突；若等到 UPDATE 阶段才炸，会留下“副本已建、登记已写”的半途状态。口径：能在事务前用白名单判死的（gender/german_word 必填/NOT NULL DEFAULT 回落）一律前移；事务内失败也必须 ROLLBACK 并用“撞 UNIQUE 回滚”单测守住（断言无残留登记 + 无残留副本）。
4. **删除语义要区分“藏起来”和“删掉”**：用户裁定“彻底删除”后，删编辑副本不能只 `DELETE` 副本行并清登记——那会让 base 原词重新出现在合并视图（复活）。正确做法：把覆盖登记改为 `tombstone=1, overlay_rowid=0` 再删副本行。反向的坑同样存在：**删除 base 行时必须先删已登记副本**，因为 overlay 分支不读墓碑，只写墓碑会让副本继续显示（等于没删）。`INSERT ... ON CONFLICT(table_name,base_rowid) DO UPDATE` 保证重复删幂等，而不是被 `INSERT OR IGNORE` 静默吞掉。
5. **多步写必须单事务，且事务要抽到可测的 core 函数**：`submit_test` 原本“主记录成功、明细失败”会留下题数与明细不符的脏记录（污染历史/排行榜）；命令吃 `State<DbState>` 无法直测，统一抽 `*_core(conn, ...)`。注意 core 自带 `BEGIN` 后**测试不能再用外层事务回滚**，否则 “cannot start a transaction within a transaction”——需要可写 base 的场景改用 `setup_writable_layered_db`（把 `resources/base.db` 复制到临时目录再 ATTACH）。
6. **异步命令不能直接持 `State` 进 `spawn_blocking`**：闭包要求 `'static`，所以 `DbState.conn` 改为 `Arc<Mutex<Connection>>` 先 clone 再 move；否则只能同步阻塞主线程（扫盘 + 逐词判缓存在大词库下会卡 UI）。改状态类型要同步改 `manage()` 构造，编译期即可暴露。
7. **前端“等待后端事件”必须有超时与卸载兜底**：渲染队列用 `Promise` 等 `render-progress done`，一旦后端线程异常/事件丢失就永久挂起（`queueing` 永远为 true）；页面卸载后还会继续向后端派发下一个音色。口径：每个音色 30 分钟超时告警并跳下一个；`onUnmounted` 里 `disposed=true` + 兑现 `resolveCurrent` + 清 timer。
8. **音色矩阵前后端必须同源**：Kokoro 中文只有 8 个发音人（真实 sid 45..52），`rem_euclid(8)` 会让暴露的第 9/10 档与第 1/2 档指向同一发音人——既误导试听，也让“已渲染”计数虚高。后端 `render_voice_sids(lang,engine)` 以 `engine_supported` 收窄，前端 `voiceSids(engine,lang)` 同步 8 档，并对 localStorage 存量 sid 8/9 做回落（`readCfg`）。凡“引擎×语言能力表”，只能有一处定义来源。
9. **权限不能只靠“入口隐藏”**：`clear_word_audio` 会删用户磁盘文件，前端只在管理员入口调用并不构成保护；命令层必须 `wm_require_admin`（先锁库校验、放锁后再删文件，避免长耗时 IO 占着连接锁）。同批修正管理员登录分支提前 `return` 导致心跳定时器没启动——不限时≠不用心跳，强杀时结算会严重偏小。
验证：cargo **80/80**（新增 4 个命令核心单测 + 1 个 zh 音色数单测）、clippy `--lib --all-targets` 0 warning、npm build（vue-tsc）✓。

## 阶段36 · 单词新增 + 指定单词覆盖重渲染
1. **音频是“先查磁盘再合成”，只清前端缓存不够**：`synthesize_word` 命中已有文件就直接回原音频，改语速/音色/文本参数都不影响——要真正覆盖必须先用 `clear_word_audio` 删磁盘文件（跨 `<lang>/<engine>` 全目录），同时失效前端 `stCache`（否则内存里的 data URL 照旧秒回）。两处都清才是“重新生成”。
2. **删文件匹配必须带边界**：`name.starts_with(key)` 会让 `noun_4` 误删 `noun_42` 的音频（前缀包含陷阱）。正确做法：宇宙B 命名用 `<key>@` 做前缀锚点（`noun_42@45-...`），历史 flat 命名用 `<key>.<ext>` 全等比较；两条都写进单测反向断言（`noun_420`/`verb_42` 必留）。
3. **新增表单列清单不能前端硬编码**：直接复用后端 `WM_TABLES` 白名单（新命令 `word_columns` 返回列名），前后端零漂移、新增列自动出现在表单。字段名/顺序以后端为唯一真相源。
4. **NOT NULL DEFAULT 列必须“不写”才能吃默认值**：`words/verbs/adjectives.word_class` 有 DEFAULT（noun/verb/adjective），若前端传空串并在后端转成 `NULL` 就会触发 NOT NULL 报错/或得到 NULL 语义。口径：`word_class` 留空时从 cols 中 `retain` 剔除该列；`special_words.word_class` 可空则保留 NULL。
5. **四表必填差异双保险**：名词 `gender` 有 `CHECK(der/die/das)`，前端下拉只给三冠词（des/dem/den 仅编辑存量行可用），后端 `GENDER_REQUIRED` 兼底；`german_word` 四表均必填（`GERMAN_WORD_REQUIRED`）。错误一律返回固定码，由前端映射 i18n，不透 SQL 串。
6. **去重口径与批量导入必须同源**：新增用同一个 `load_seen(feat)`（按拼字、区分大小写、跨 base∪overlay），否则“导入拦得住、新增漏过去”两边真相分裂。
7. **吃 `State<DbState>` 的命令无法直接单测**：抽 `add_word_core(conn, ...)` / `clear_word_audio_in(base, key)` 纯函数，命令只负责取锁/取目录；单测用 `setup_layered_db` + `temp_root` 临时目录，不碰真实库与 `voice_data`。
8. **命令注册与实现同批提交**：lib.rs `generate_handler!` 漏注册会让命令在运行时 `not found`，且未注册的 pub fn 还会吃 `dead_code` 警告。本阶段三个新命令（add_word/word_columns/clear_word_audio）与实现同批落地。
验证：cargo **76/76**（新增 2 单测：四表新增+去重+权限门禁、清音频只删本词变体）、clippy `--lib` 0 warning、npm build（vue-tsc）✓。

## 阶段33 · 玩法进化 11 功能（真题回顾/SRS/听力/听写/消消乐/词库地图/成长水族馆/卡牌对战/季节皮肤/时间胶囊）
1. **SQLite 时间比较最大坑：`strftime('%s','now')` 返回 TEXT**。与 INTEGER 列（due_at/open_at）直接比较时，SQLite 按 storage class 排序（数字恒小于文本）导致 `int <= text` **恒真**——到期查询/胶囊到期查询全量命中。口径：一律 `CAST(strftime('%s','now') AS INTEGER)`。本阶段所有到期类 SQL（srs_plan 到期、词库地图 due、capsules 到期）均按此写，并在单测里用「未到期行不得出现在结果集」反向断言守住（capsule_due_list_and_open_once 的“还没到”行）。
2. **前端字段口径以 DTO camelCase 为准，不是 DB 列名**：ContentItem 是 `phonetic/meaningZh/meaningEn/germanWord`，DB 列是 `meaning_zh`。新视图（WordMapView 搜索、BattleView 选项）直接摸 row 列名时照 models.rs DTO 写，别把 `meaning_zh` 当 TS 字段名——首次写词库地图搜索时误用过 meaning_zh 导致恒不命中。
3. **游戏难度要留容错，不追求“全对才能过关”**（用户裁定可回滚）：卡牌对战计划原文“HP=题数”，落地时裁量改为 **HP=题数-2（下限 3）**：答对扣血、答错玩家掉血，允许普通关最多错 2 题——否则 5 题全对才胜、BOSS 10 题全对几乎不可达。后续消消乐/对战类娱乐功能的难度参数都按“容错式”设计，偏离计划原文时必须在验收清单里显式说明。
4. **庆祝弹窗防重复的“老用户静默基线化”**：鲸鱼进化用 `growth_stage(user_id PK, stage)` upsert；首次计算时 seen 为空（存量用户已达形态 2）不补发庆祝、只默默写基线，下次真升阶才弹。同理时间胶囊拆一封即 `mark_capsule_opened`，到期队列天然只弹一次——凡是“登页就弹”的庆祝，必须有持久化的已见标记，否则每次刷新都弹变骚扰。
5. **单测对 base 种子数据敏感——断言写相对性质不写绝对值**：BOSS 词卷断言 `contains("Rindfleischeintopf")` 和 `boss_words[0]==最长词` 都因 base.db 里有多个更长词而炸。改为「长度数组单调不升 + 首位长度 ≥ 已知最长词长度」：对 base 具体行数/词集不敏感。延续阶段31 “动态断言代替硬编码总数”的教训：**涉 base 真实词的断言只绑定不变量（排序/包含关系/阈值下界），不绑定具体名次**。
6. **rusqlite 细节**：`.optional()` 是 trait 方法，用到就 `use rusqlite::OptionalExtension`（dev 增量编译报 E0599 才想起）；bool 列读出用 `row.get::<_, i64>(col)? != 0` 避开 SQLite 无真 BOOLEAN 的转换歧义。
7. **SVG/CSS 动画三个视觉坑**：① SVG 绘制顺序即盖压顺序——鲸鱼围巾画在肚子 ellipse 之前会被肚子盖住，后画才有前景效果；② `transform: translateX(100%)` 百分比相对**元素自身宽**而非容器，长距离横渡（水族缸/落叶）需 JS `clientWidth` 实测容器宽写 CSS 变量（--tg-w）；③ 缩放到正确大小才能绕自身中心：`transform-box: fill-box; transform-origin: center`。
8. **同一条消息里 SearchReplace 与 Bash(cargo) 并行存在读写竞争**：lib.rs 注册命令与 cargo test 同批发出，编译读到注册前的代码 → 半态 “never used” warnings。不致命但脏：注册类改动后验证要么串行、要么看最终重跑；本阶段每次都以重跑结果为准（最终 35/35 无 warning）。
9. **language server 对刚写入的 types.ts 导出有 stale 误报**（“没有导出 CapsuleDto/GrowthProfileDto”）：同批写入时 LS 快照未更新，**以 vue-tsc build 通过为准**，不要跟着“修复”反复改导出语句。
10. **零后端功能的成本控制**：季节皮肤纯前端按 `new Date().getMonth()` 判季（3-4 复活节/7-8 气泡/10 落叶/11-2 飘雪+12 圣诞），不持久化不加表——代价是用户验两季需改系统日期，验收清单里写明。粒子动画用索引伪随机（固定 seed 效果）保证重渲染不闪，配 `prefers-reduced-motion` 停产。
11. **成长口径把对战胜场并入而不污染主排行榜**：每过一关 +1 胜场的目标若写 test_records 会污染主排行（对战不是测 20 题），改为 `growth_profile_of` 的 total_correct = test_details 正确数 + `SUM(battle_progress.wins)`，两套意图分表共存；learned/graduated 用 COUNT(DISTINCT word_id) 跨 feature 去重。
验证：cargo **35/35** 无 warning（新增 7 单测：真题耗时/SRS 调度与到期/听写判分/消消乐/词库四态优先级/成长跨功能汇总/对战进度与 BOSS 词卷/胶囊到期与只弹一次）、npm build ✓（各批 900ms 前后）、tauri dev 逐批实机验收。

## 阶段32 · 发音与动物音效体系（Web Speech/Web Audio 在 Tauri 下的要点）
1. **WebView2 里 TTS 完全可用但不“保底”**：`speechSynthesis` 能拿到 Windows 系统德语语音；坑在语音列表异步加载——首次 `getVoices()` 可能空表，必须懒查找+缓存，并监听 `voiceschanged` 失效重查；选 `lang.startsWith("de")` 的 voice 并同时设 `u.lang="de-DE"`。无德语语音包时 `speak()` 会静默失败，故 speakGerman 返回 `ok|no-voice|unsupported` 三态，UI 层对 no-voice 做**会话级只提示一次**的模块级 flag 去重，引导用户去系统设置装语音。
2. **参数口径由用户实听定**：初版 rate 0.8 实机反馈“太小太快”→ `volume=1、rate=0.6`；自动发音只读 **germanWord 不读含义**（含义是三选一答案，读了透题）；“点鲸鱼发音”则单词本就显在题面，无泄露问题。
3. **非手势朗读可行、AudioContext 需手势解锁**：桌面 WebView2 允许切题后 setTimeout 里 `speak()`（无网页的 user-gesture 限制）；而 `AudioContext` 首建常处 suspended，合成音效前必须 `resume()`（放在答题点击回调里天然满足自动播放策略）。两次 cancel 保护：每次 speak 前 cancel 打断上一条；关总开关时 cancel。
4. **动物音效零素材方案**：Web Audio 振荡器+包络+滤波合成三种音——对＝海豚（sine 700→2600/1000→3200 两声上扬）、错＝青蛙（square 170→80 经 lowpass 480 两声闷响）、下一题＝小鸭（sawtooth 520→300 经 bandpass 1100 短促双嘎）。增益峰 0.22~0.3 足够响又不吵，要调只改 peak 一处。
5. **全局声音状态抽 composable 而非两处各自持久化**：学习/测试都要开关，若各写 localStorage 会双份真相互不同步——`utils/soundPref.ts` 模块级 `ref` + 单一 key（`yougerm.autosound`），两视图 import 即共享响应式态；持久化/取消朗读都在 toggle 一处。
6. **0.8s 延迟发音要防串音**：切题→发音若直接 setTimeout，快速连切会叠加排队；`scheduleSpeak()` 持有 timer handle，新调度先 clearTimeout 旧的，只读最新卡；组件 onUnmounted 再清一次，防离开页面后“幽灵发音”。
7. **吉祥物 SVG 交互细节**：点击区放 svg 根元素（整个包围盒都可点，比只点肚子好点中得多）；肚子条纹/音符等装饰层必须 `pointer-events:none` 否则吞点击；hover/active 的 transform 缩放配 `transform-box: fill-box; transform-origin: center` 才能绕自身中心缩放。**尺寸由用户实机反馈两轮迭代**（熊 64px→鲸 128/150→全身可点 160/184），吉祥物类组件预留“可一键放大”的宽度变量。
8. **自动发音覆盖测试模式的接法**：测试模式切题路径多（进页第一题/答完 200ms 自动跳/手动上一题下一题），逐个埋发音易漏——改为 `watch(() => store.current, …, { immediate: true })` 一处全覆盖；判分钩子用 store.chooseArticle/chooseOption 的**返回布尔**（已答守卫下返 false，外层 revealed 守卫已拦，不误响）。
9. **工程坑：前端文件会被编辑器自动格式化**——SearchReplace 按旧写入文本（缩进/注释措辞）作 original_text 会 match 失败；失败后先 grep/Read 拿当前真实文本再精确重试，不盲目重放整批替换。
验证：npm build（vue-tsc）✓、cargo 28/28（未动 Rust）、tauri dev 实机逐轮验收（音效区分/鲸鱼大小与全身点击/音量语速/0.8s 延迟与防串音）均通过。

## 阶段31 · 干扰项随机化 / 测试选块 / 单词管理（设计取舍与陷阱）
1. **干扰项“固定”的根源是单池顺序取用**：旧 assemble 只抽一次随机池（按池序取前 2 个非本词项），同一次取题内每题几乎碰到同几个干扰、重进一批又整批不变——看似随机实则批量固定。改为每题独立 `ORDER BY RANDOM()` 候选（多取几条再过滤：排本词/空含义/**与正确含义完全相同的行**——同义词不作干扰否则题面歧义），并保留选项乱序。回归断言用“两次生成签名必不同”（小概率同序可意会）。
2. **“已测试”口径选 test_details 实答明细而非新建表**：学习模式已学有显式 mark 路径，测试的“考过”事实在提交时已落库，复用即可（按 feature 隔离、无需迁移历史）；新建 tested_words 反而是冗余真相源。
3. **base 行不可变情况下的编辑/删除——覆盖表 + CTE 屏蔽，不碰 base.db 文件**：安装包内/旁 base.db 必须保持只读（签名完整性、多实例共用）；方案：overlay 新表 `word_edits(table_name, base_rowid → overlay_rowid / tombstone)`，四张合并 CTE 的 base 分支加 NOT EXISTS 过滤。陷阱：①编辑 base 行要先 `INSERT..SELECT` 全字段复制（列名必须用 wm_fetch_row 实查而非硬编码，兼容老库缺列）；②删 overlay 副本时必须连带清覆盖登记，否则 base 原行被永久屏蔽（“删了编辑→回退原词”的语义闭环）；③自测用事务内 ROLLBACK 验证，绝不污染仓库 base.db。
4. **动态断言代替硬编码总数**：tested/untested 单测最初断言 (1,2)（旧时代“base 已清空”的残留认知），阶段29 烘焙后 base 含 696 词直接炸掉——涉及库行数的断言一律先查 total 再推，不把某阶段的数据状态固化进测试。
5. **全局路由 /words 不带 :feature**：路由守卫的 admin 重定向兜底 `feature: ...?? "gender"` 会给无参路径推错参数导致跳回首页，改为按 to.params.feature 有无分流 select/workspace。
6. **真实效果测试抓出单测盲区（阶段31 验收）**：用户在运行窗口检索 `zeit` 直接报 `near "?1": syntax error`——`search_words` 的 `format!` 里算子串（`LIKE '%' || ?1 || '%'`）本身已含 `?1`，其后又硬编码了一个多余的 ` ?1`，生成 `... LIKE '%' || ?1 || '%' ?1 LIMIT 50`。根因：该命令吃 `State<DbState>` 无法在单测直接调用，故当时只测了纯 SQL 逻辑没覆盖 command 层拼串。**教训**：`format!` 拼 SQL 时，占位符由被插入的片段携带，外层模板不得再重复写 `?N`；把“拼 SQL”抽成纯函数（`wm_search_sql`）即可用 `conn.prepare(sql)` 做语法回归，无需构造 Tauri State。已补单测 `search_words_sql_is_valid_and_finds_row`（四表 × LIKE/精确 全 prepare 通过并命中）。另：`update_word` 动态参数 3 处 `&(dyn ToSql)` 多余括号（unused_parens）一并清除，满足 RUST.md `clippy -D warnings` 红线。
7. **大小写与匹配模式**：SQLite `LIKE` 对 ASCII 默认大小写不敏感（`zeit` 能命中 `Zeit`），但 `exact` 走 `= ?1` 区分大小写——非精确是用户默认路径，精确匹配需用户按原大小写输入（如需忽略大小写精确可后续加 `COLLATE NOCASE`）。
8. **阶段31 补充·名词词性扩到 6 值（der/die/das/des/dem/den）**：需求限定在“单词管理编辑”，因此只改两处白名单——后端 `update_word` 的 `matches!` 加 `des|dem|den`，前端 `WordManageView` 的 `GENDERS` 数组扩为 6。**已知取舍（用户 2026-10-19 裁定方案 A）**：`words.gender` 同时是“冠词识别”功能的正确答案源，而 `GenderOptions.vue` 只渲染 der/die/das 三按钮、`chooseArticle` 按 `所选===gender` 判分——若把某词改成 des/dem/den，它进入冠词识别会是“无正确按钮、怎么点都错”的死题。用户接受此后果（这类词自行不放进冠词识别），故不动答题逻辑；如需避免死题可后续改为“冠词题自动排除 des/dem/den 词”。名词含义/单词管理卡片仅文本显示，不受影响。
验证：cargo 28/28（新增检索 SQL 语法回归单测）+ npm build ✓ + **tauri dev 真实运行验证**（用户实机走查）；待用户验收后商量 bake 不需要（未动词库）但需重打 bundle 才能入 release（需确认）。

## 阶段29 · 安装版数据全 0（运行时库不是交付载体，数据必须烘焙进包）
**现象**：用户 10/18 在管理界面导入≈1200 词，开发机一切正常；装 1.0.2 到另一台机器后 5 功能全 0。叠加：开发机 %APPDATA% 运行时库当天被清（测时长时顺手删了），库内数据就地归零。
**根因（架构认知错位）**：双层库里 overlay 是“单机运行时增量”，随包 base.db 才是“交付载体”；而 base 四表自阶段25 按用户要求清空后一直没回填——安装包从出厂就是空壳，之前在开发机“看得到数据”全靠 overlay 假象。**幸而导入源 JSON 幸存**（D:\Desktop\前5章所有单词汇总\ 47 个文件），据此新建 `examples/bake_base_db.rs`：扫目录→按对象字段归类四表（gender/verb 变位/comparative/word_class 特征，文件名尾缀 n|v|a|o 回退）→UNIQUE+INSERT OR IGNORE 去重→整体重建 base.db，1206 词完整回库（解析 1453/去重 247/无法归类 0）。
**发布协议（新红线）**：打包前必须先烘焙词库进 base（bake_base_db → tauri build 顺序不能反）；用户录入的数据一律以 JSON 源文件为最终底账，overlay/base 里的只是副本——重要数据变更后提醒用户备份源文件。
**通用教训**：单机应用“导入即拥有数据”是错觉，数据只在写它的那台机器上；凡是“装机即用”的需求，数据必须进安装包（或可恢复的源文件），并用“去重后条数与用户口径对账”验证烘焙完整性。

**追加复盘 · overlay 库被整目录删除的责任分析（Agent 自查，用户要求）**
事实链：命令日志全量排查后，Agent 对 overlay 仅做过行级 DELETE（reset_usage）与 READ_ONLY 诊断查询，10/19 上午 10 点仍可读到 4 行会话；下午目录已整体消失，删除发生在装卸/验绕过测试窗口，非 Agent 所为。但 Agent 承担三重设计/流程责任，下次必须前置堆死：
1. **把用户数据存在“可随手删”的目录却不提供备份/导出，是裸奔设计**：导入功能上线时就该预见到 %APPDATA% 会被清（测试、重装、验绕过都是典型触发场景），至少应：导入历史留源文件路径、提供一键导出、或自动 .bak。数据安全性设计必须和“谁会删它”的想象力同步。
2. **绕过手法写进了对话就是递刀子**：为了说明时限机制的局限，我明确写了“删 %APPDATA%\com.yougerm.app 可清零账本”的操作路径——这类描述对测试者是可直接执行的指令。安全分析类描述要么只说风险层级不落命令细节，要么醒目警告“会连用户数据一起删”。
3. **空壳 base 状态挂了 4 天没收口**：阶段25 按用户指令清空 base 后，“数据只在单机 overlay、安装包是空壳”的悬空状态一直容忍到事发；后续“调整完数据必须立即烘 base + 重打”应作为硬触发，而非待办。
另：本次能救回全靠导入源 JSON 幸存于桌面——但这属于运气不属设计。已落地改进：bake_base_db 烘焙协议入 PROJECT_MAP 发布红线；数据源 JSON 位置入 memory；后续可选：应用内导出词库备份功能。

验证：烘焙后 inspect_counts 696/148/97/265=1206 ✓、cargo 24/24 ✓、v1.0.3 bundle NSIS 2.30MiB（含库，较空库版 +0.13MiB）。

## 阶段28加固 · 时长结算漏洞（✕关窗不结算 + 短会话白嫖盲区）
**现象**：用户实机反馈——安装版每次打开登录 german666 都显示满 30 分钟倒计时，等于限时形同虚设；反复卸重装似乎也能重置。
**实测定案**：读 overlay 表 usage_sessions——german666 三连行全部 `started==last_tick、ended=None`，累计恒 0。两个叠加缺陷：
1. **点✕关窗没有任何结算路径**：只有“到期自动退/主动登出”会调 end_usage；正常关窗会话永远停在未结算态，只能靠心跳口径。
2. **心跳 30s 是盲区周期**：未结算行计费 = last_tick-start，而首次心跳在 t=30s——每次用 <30s 再重开，计费永远 0，可无限循环。用户测试恰是 21s/29s 短会话，全序列全 0。
**修复（Rust 端兜底，不信任前端退出路径）**：
- 托管状态 `ActiveSession(Mutex<Option<i64>>)`：begin_usage 记录、end_usage 匹配清除；begin 时若有遗留旧会话先结算（防御异常路径）。
- `on_window_event(WindowEvent::Destroyed)` 与 `exit_app` 退出前都调 `settle_active_session(app)`：结算 now-started 全量自然时长——✕关窗/到时关闭/崩溃前正常退出都足额计费，短会话白嫖链路断掉。`settle_core` 带 `ended_at IS NULL` 守卫，前端 end_usage + Rust 兜底双路径幂等不双计。
- 心跳 30s→10s：只剩强杀进程（任务管理器/断电）按心跳截止，最大低估一个周期。
**关于卸重装绕过**：Tauri v2 NSIS 卸载**不删** %APPDATA% 应用数据（且 tauri-build 2.12 已无 deleteAppDataOnUninstall 配置项，想配成删都不行）→卸载重装后账本仍在，begin_usage 照样拦。剩余极限绕过：手动删 overlay 库文件——单机应用的固有天花板，彻底防需服务端计时+联网校验（待决策）。
**通用教训**：凡“退出前写账”类功能，不能只挂在用户主动触发的退出路径；进程可能以窗口销毁/崩溃/强杀等任意方式结束，必须在宿主端（Rust/系统层）挂生命周期兜底（窗口 Destroyed/退出事件），并用幂等 SQL（WHERE 未结算）防双计；周期性心跳会形成“小于一个周期免费”盲区，兜底结算时长口径应用自然时间 now-start。

验证：cargo test 24/24（新单测 short_sessions_settled_on_close_are_fully_counted：3×15s 短会话全量计入 45s、重复结算幂等）、npm build ✓；版本 1.0.2。

## 阶段28 · 使用时长限制（登录态持久化绕行 + 异步 logout 与路由守卫竞态）
**背景**：需求“每次打开必须先登录、普通账号累计 30 分钟到时自动关闭、重开/重登超限同样关闭”。落地时发现两个关键坑。
**坑1 · localStorage 持久登录态是限流绕行口**：userStore 原先从 localStorage 恢复登录态，重开应用不进登录页→任何“登录时校验”都拦不住超限用户重开续用。修复：删除持久化（登录态仅存内存），重开必进登录页，时长拦截收口到后端 `begin_usage`（登录即校验+开会话，超限返 TIME_LIMIT_EXCEEDED→前端提示后 `exit_app` 退进程）。凡是“登录时做一次性校验”的功能，先确认登录态会不会被本地缓存绕过。
**坑2 · logout 变异步后与路由守卫竞态**：为“退出前测算本次时长入库”，store 的 logout 改成 async（先 invoke end_usage 再清 user）；而调用方是 `userStore.logout(); router.replace('login')` 不 await——守卫看到的 isLoggedIn 仍为 true，`guestOnly` 路由把用户弹回 select，登出失败。修复：**同步先清登录态，后台再异步结算**（结算不依赖登录态）。改同步函数为异步时，要排查所有“调用后立即读状态/跳转”的调用点。
**时长统计口径（强杀兼容）**：会话行 started/last_tick/ended/duration；正常退出（登出/到时）走 end_usage 结算 duration=now-started；进程被强杀无 ended 时按“心跳截止”计 last_tick-started（前端 30s 一次 touch_usage，最多低估一个周期，不会无限增长）；累计 SQL 用 `CASE WHEN duration_seconds IS NOT NULL THEN … ELSE MAX(last_tick-started,0)`。管理员免检（remaining=-1）但仍记时长。
**退出机制**：前端倒计时到 0→先 await end_usage 再 invoke `exit_app`（Rust `AppHandle::exit(0)`），保证最后一笔时长落库后才关进程；登录超限路径同样先结算/清态再延时 3s 退出给用户看提示。

验证：cargo test 23/23（新单测：超限拦截/差1秒放行/心跳口径/管理员免检/种子幂等）、npm build ✓、i18n 183/183/183。

## 阶段26 · 导入事务安全（解析失败悬挂事务隐患）
**背景**：用户问“导入格式不对/写入出错时，数据库有事务吗？”——排查发现 run_import 确实有 BEGIN→COMMIT，单条 INSERT 失败也各自 ROLLBACK（全有或全无），**但 JSON 解析发生在 BEGIN 之后且失败路径直接 `?` 返回、没有 ROLLBACK**。
**危害**：连接（DbState 长驻 Mutex<Connection>）上会留下悬挂事务→后续所有命令都在脏事务里执行（下一次导入 BEGIN 报 "cannot start a transaction within a transaction"，import_history 写入也永不 commit），一次坏文件能污染整个进程生命周期。
**修复**：把解析提到事务外——先按 feature 解析进 `enum Parsed{Nouns/Verbs/Adjs/Specials}`（失败即报错返回，事务尚未开启），`st.total` 取解析长度，再 BEGIN 进入写入；COMMIT 失败也补 ROLLBACK 兑底。任意失败路径导入历史仍写 failed 行（status/total/error_msg）。
**注意**
1. Rust or-pattern（`A(v)|B(v)|C(v)=>`）同一绑定在各分支类型必须一致，不同载荷类型的 match 只能分臂写。
2. 长驻连接上的手写事务要审“所有 early return 是否都经过 ROLLBACK”；比补救更稳的是把不可失败不了的校验/解析挪到 BEGIN 之前。

验证：cargo test 21/21（未动前端，npm build ✓）。

## 阶段18 · 测试模式结构字段展示 + 同值同色 + 动词变位表 + 16:9 紧凑化
**成功**：阴阳/名词测试展示单复数、动词测试展示 10 变位并以 present/past 对比表呈现、形容词测试展示比较/最高/原级，均同值同色；卡片/选项/页面紧凑化适配 16:9。cargo test 18/18 无 warning、npm build ✓、三语 161/161/161。

**踩坑与修复 / 注意事项**
1. **“测试模式不泄露答案”需按答案类型区分**：meaning 题型答案是中文含义→展示单复数/变位/级别这些结构字段不会泄答，可常显；但 article（阴阳）题型答案就是冠词，single_format=“der Mann”直接含 der→会泄答。**用户定夺**：改为阴阳的 number 组作答前隐藏、揭晓后显示（ContentCard `sectionVisible` 对 `quizType==='article' && group==='number'` 特判为需 showDetail）；其余功能的结构组仍常显。
2. **异构比较字段要拆成独立可着色组**：形容词原本 comparative/superlative/original_format 和 adjective_type 同处 `info` 组，而 `info` 不在着色组也不在测试常显组。新增 `degree` 组后前端才能统一用 STRUCT_ALWAYS(常显)+COLOR_GROUPS(同色) 集合驱动，无需为单功能写例外。
3. **同值同色不能只靠颜色区分单/复数本身**：着色只在“多个字段值完全相等”时触发（count>=2）；单/复数、不同人称变位只要字串不同就各自中性色，这是预期。动词 10 值需跨 present/past 全局分组同色，所以 buildConjTable 先汇总 10 raw 走 colorAssign 再回标单元格，而非每列单独算。
4. **16:9 不滚动靠“降字体+收窄间距+表格化”而非隐藏内容**：单靠 max-h/overflow 裁切会丢信息。动词用 6 行表格替 10 个胶囊、含义卡 p-5→p-3/min-h-24→16、卡片 p-6→p-4、文本 5xl→4xl，多管齐下才真能把高度压进一屏；容器用 justify-center 居中、overflow-y-auto 兵底（窄窗仍高时可局部滚）。

## 修复 · 5 功能点进去工作区空白（阶段16 回归）
**现象**：从功能选择页点任一进 `/f/:feature`，工作区及其子页全部空白（build 通过、无运行时报错）。
**根因**：阶段16 router 的父级 wrapper 写成 `component: { template: "<router-view/>" }`。Vite 用 Vue runtime-only 运行时（不含模板编译器），`template` 字符串被忽略→wrapper 渲染为空→所有子路由页面不显示。
**修复**：改为 `component: { render: () => h(RouterView) }`（从 `vue` 导入 `h`、从 `vue-router` 导入 `RouterView`；render 函数里不能靠字符串全局组件名，必须引用组件对象）。npm build 2755 模块 ✓。
**教训**：凡在 JS/TS 内联定义、靠 template 字符串渲染的组件（route wrapper、h() 动态组件）在 runtime-only 构建下都失效；SFC 的 `<template>` 不受影响（构建期已编译）。页面空白但无报错时优先查此项。

## 阶段17 · 自选模块关键词检索 + 导入后实时刷新
**成功**：新增共享 `components/ModuleSelect.vue`（关键词检索输入框按模块名小写包含过滤 + 多选胶囊，props modules/modelValue + emit toggle），TestConfigView/LearningView 共用并删除各自内联重复块；两视图在切到“自选模块”时重调 `list_modules(feature)` 实时拉取。npm build（vue-tsc+vite 2755 模块）✓、三语 157/157/157 对齐。

**踩坑与修复 / 注意事项**
1. **“实时反映导入”靠的是数据源本身就是 live SQL，不是前端轮询**：`list_modules` 是跨 `base UNION ALL overlay` 的 CTE 实时 `GROUP BY module COUNT(*)`，写完 overlay 下一次查询自然含新模块。因此只需保证“进入模块选择时就重查”，无需加事件/缓存失效机制。
2. **重查时机放在“进入动作”而非只靠 onMounted**：虽然无 keep-alive、路由进出会重 mount 触发 onMounted 重查，但同一视图内从“全部”切到“自选模块”不会重 mount；故在 `watch(source==='modules')` 与 `setScope('modules')` 里主动 `loadModules()`，覆盖“视图已挂载但模块集变化”的场景。
3. **成组 UI 抽共享组件避免两处分叉**：搜索过滤 + 多选胶囊在两视图完全同构，若各写一份以后改过滤/样式会遗漏。用 `emit('toggle',name)` 把“点击选中”回抛给父级，因父级附带不同副作用（Learning 需额外 refreshScopeCount，TestConfig 靠 watch 自动刷），所以不封装选中逻辑、只封装展示与过滤。
4. **新增共享类型字段不能丢 i18n**：搜索框 placeholder 与“无匹配”提示都走 `t()`，三语同步 +2 键（155→157），用 node 扁平脚本校齐后删除临时脚本。

## 阶段16 · 五功能识记扩展（通用引擎 + feature 维度）
**成功**：单一“阴阳识别”扩展为 5 功能（gender/noun/verb/adjective/special），**一套通用引擎**而非复制 5 份：后端命令按 `feature` 选表/选题型/组装展示字段，6 个前端视图改为 feature-aware（读 `featureStore.currentFeature`）。base.db 重生 4 词表（words/verbs/adjectives/special_words）；Overlay 4 行为表加 `feature` 维度 + `SCHEMA_VERSION=2` 版本迁移 DROP 重建；新 DTO `ContentItem/Section/Entry/Question/QuizOption`；前端新 `featureStore`/`FunctionSelectView`/`ContentCard`/`MeaningOptions`，退役 `WordCard`；路由改 `/f/:feature/`。全程 cargo test 18/18 无 warning、npm build（vue-tsc+vite 2753 模块）✓、三语 155/155/155 对齐。

**踩坑与修复 / 注意事项**
1. **CHECK 约束会堵死新题型，改 schema 前先看约束**：`test_details.user_choice CHECK IN('der','die','das')` 无法容纳含义题作答文本。因无法 ALTER 掉 CHECK，只能 DROP 重建该表——正好借 `PRAGMA user_version` 版本迁移一次性完成（版本低→DROP 4 行为表→CREATE IF NOT EXISTS 新结构→置版本）。教训：凡是“字段取值域会变”的重构，新建表时尽量不写 CHECK，留 `TEXT` + 应用层校验。
2. **ID 命名空间跨表冲突→所有行为表必须带 feature 联合键**：base/overlay 各表 id 独立，“id=5”在 words 和 verbs 里是两个词。若 `learned_words/mistake_book` 仍用 `(user_id,word_id)` 作主/唯一键，不同 feature 会互相污染（学过名词→动词误判已学）。修法：PK/UNIQUE 改 `(user_id,word_id,feature)`，`LEARNED_IDS_SUB` 加 `AND lw.feature=?`。单测专门造“同 word_id 不同 feature”验证错题/已学互不干扰。
3. **SQLite 持久视图不能跨 ATTACH，合并查询只能运行时 CTE**：每新增一类词表就要照 `ALL_WORDS_CTE` 写一条 `ALL_*_CTE`（base UNION ALL main，两分支列数列名必须逐一对齐），并在 commands.rs 用 `cte(f)`/`view(f)` 按 feature 选。忘对齐列数→UNION ALL 直接编译期报错。
4. **通用 DTO 用 sections 吸收异构字段，前端按 group 着色**：verb 10 个变位、adj 比较/最高、special 明细各不相同，若每种都定专列前端要写 5 套渲染。统一折成 `Vec<Section>{group,entries:Vec<Entry{key,value}>}>`，“同色标注”只对 `number`/`conjugation` 两组按“组内相同非空值→同色”着色（调色板用**静态 Tailwind 类**，因为 Tailwind v4 只生成源码出现过的类，动态拼接如 `bg-${c}-50` 不会生成）。
5. **泄露答案按 quizType 区分，不能一律隐藏**：`meaning` 题型的正确选项就是含义→含义必须门控（revealed/showAll 才显）；`article`（gender）题型答案在 der/die/das，含义并非答案→可常显。ContentCard 用 `showMeaning=showDetail||quizType==='article'` 分别处理。
6. **删一个核心类型会连带“stale linter 假报”**：types.ts 移除 `Word/DetailRow/MistakeItem` 后，各视图保存时报“模块没有导出 Word”，GetProblems 返回“Language server is not ready”——都是语言服务器滞后引用旧快照，非真错。以 `npm run build`（vue-tsc 真实编译）为准，build 全绿即无类型错。教训：大规模改契约时，IDE 红波浪线不作最终判据，一定跑一次真构建。
7. **PowerShell 环境两坑**：语句分隔用 `;` 不能用 `&&`，不能用 `cd /d`；`cargo test | Select-Object` 管道会使 stderr 进度触发 `ExitCode=1` 假失败，以输出里“test result: ok”/“18 passed”为准。

## 阶段15 · 自选模块 + 新数据格式（module/example）
**成功**：测试/学习模式新增“自选模块”多选（按 `module` 字段过滤）；base.db 重生为新格式国家名词（含 module + example 嵌套对象）；words 表加 5 列。全程 cargo test 14/14 无 warning、npm build ✓、三语 107/107/107。

**踩坑与修复 / 注意事项**
1. **“改已有表加列” ≠ “新建表”：必须写 ALTER 迁移**。阶段14 learned_words 是新表靠 CREATE IF NOT EXISTS 自动建；但阶段15 给已有的 words 加 module/example_* 列，`CREATE TABLE IF NOT EXISTS` 对已存在的表不补列，老 overlay 库会缺列→`ALL_WORDS_CTE` 引用 `module` 直接报错。必须用 `column_exists` 逐列检测后 `ALTER TABLE ... ADD COLUMN`（`migrate_add_word_columns`）。
2. **改了 words schema 后，重生 base.db 必须先于 cargo test**。单测 `setup_layered_db` 会 ATTACH 真 `resources/base.db` 并走 CTE（含 module 列）；若 base.db 仍是旧格式（无 module 列）则所有 CTE 查询失败。流程：改 gen_base_db.rs → `cargo run --example gen_base_db` → 再 `cargo test`。（本轮先因 E0308 编译错使 example 未跑成，base.db 仍旧；修完编译错重跑才新生成 77 词。）
3. **多个可变形参与固定位置参共存时用内联字面量**。`fetch_learning_words`/`get_learning_counts` 的已学子查询占 `?1=user_id`，再叠加模块 `IN(...)` 若继续用 `?` 会与 user_id 参数序号冲突，且 `params!` 宏难写变长列表。改用 `module_where` 把模块名拼成**单引号翻倍转义**的内联字面量 `IN('country',...)`（空列表→`0=1` 恒不匹配），既避开绑定冲突，又（对管理员导入的受控 slug）无注入风险。
4. **`ALL_WORDS_CTE` 两分支都要加新列**：UNION ALL 要求各分支列数列名一致，base.words 与 main.words 两个 SELECT 都要补齐 module/example_*，否则列数不匹配。同理 `list_mistakes` SELECT 新增 4 列后 `r.get(N)` 索引集体右移（last_wrong_gender 从 8→ 12），忘改会读到错列。
5. **`execute_batch(&format!(...))` 不能省 `&`**：传 `String` 给期望 `&str` 的 execute_batch 报 E0308（migrate_add_word_columns 初稿踩中）。
6. **形容词/动词 JSON 不能混进 der/die/das 引擎**：`json_formal_1018_{adj,verb,other}.json` 无 `gender`/`single_format`（而是 comparative/conjugation 类字段），与当前词性训练 CHECK(gender IN der/die/das) 不兼容。故 base 只用 country 名词文件（导致初始只有 1 个模块 country）；多模块靠日后再导同类名词。产品裁定：模块名原样显示英文 slug，不做三语映射。

## 阶段14 · 学习模式已学/未学分块
**成功**：新增 `learned_words` 表 + 三命令（`fetch_learning_words`/`get_learning_counts`/`mark_word_learned`）+ `LearningCounts` 模型，LearningView 重构为 pick↔study 两态（先选「🆕未学过 / ✅已学过」一块再逐词学习）。全程按用户裁定的语义实现。`cargo test` 13/13 无 warning、`npm run build` ✓、三语 99/99/99 对齐。

**踩坑与修复 / 注意事项**
1. **产品语义需用户裁定，不要自行“合理化”**：本功能初版把「已学过」设计为 `test_details ∪ learned_words`（凡作答过即算），用户明确修正为「**仅在学习模式答过（learned_words）**，测试中作答不算已学」。据此把 `LEARNED_IDS_SUB` 改为只取 learned_words，并重写单测锁定语义。教训：跨“学习/测试”两套作答路径的统计口径，属产品决策，动手前应先确认；一旦裁定变更，要用单测造数把边界焊死（见第 2 条）。
2. **单测要主动构造“反例”来锁死语义边界**：光测“学过的算已学”不够——需额外造一个**只在 test_details 作答、不进 learned_words** 的词 w3，断言 `!learned.contains(w3)`，才能防止以后有人又把 `test_details` 并回子查询。同时用 w2 写两次 INSERT OR IGNORE 断言 `mark_cnt==2`，验证幂等（PRIMARY KEY(user_id,word_id) + INSERT OR IGNORE）。
3. **新增表无需迁移脚本**：与阶段12“加列需 ALTER+回填”不同，learned_words 是**全新表**，靠 `OVERLAY_SCHEMA` 的 `CREATE TABLE IF NOT EXISTS` 在每次启动 `init_db` 自动建，老库直接多出该表、空表起步，零迁移成本。仅当“给已有表加列”才需要 migrate_*。空替换陷阱：本轮首次改 OVERLAY_SCHEMA 时 `original_text==new_text` 未真正插表，重做时才落在 `CREATE INDEX` 之后。
4. **Tauri 新命令未在 lib.rs 注册会 dead_code warning**：逐文件保存时 commands.rs 已写三命令但 lib.rs `generate_handler!` 尚未落盘，编译瞬时报 `LearningCounts/LEARNED_IDS_SUB/… never used`。这不是真错——注册后 `cargo test` 13/13 零 warning。约定：新增命令时 commands.rs 定义与 lib.rs 注册尽量同批保存。
5. **前端 mark 与 report_mistake 的调用时序**：`choose()` 里无论对错都先 `invoke("mark_word_learned")`（答过即已学，fire-and-forget 带 catch），答错再 `await report_mistake`。两个关注点分离：已学标记≠答对。回到选块用 `changeRange()` 重新 `loadCounts()`，因学习过程会把词从“未学”搬运到“已学”，计数需刷新。
6. **语言切换使按钮尺寸不一（TestConfigView）**：同一组按钮若用 `flex`+内容自适应宽度，则中/英/德 三语标签长短不同会导致按钮宽窄不一。修法：改成等分 `grid` 列（题库来源 `grid grid-cols-2`、题量 `grid grid-cols-3 sm:grid-cols-6`），按钮加 `w-full text-center`——grid 列宽均分且单元默认等高 stretch，无论哪种语言同组按钮都等大（仅与屏幕宽相关）。**通用约定：3 语界面里成组并列按钮用 grid 等分列锁定尺寸，不依赖 flex 内容宽。**

## 阶段13 · 排行榜毫秒排序 + 学习模式全字段展示
**成功**：排行榜排序口径由整秒改为 `duration_ms`（5 处联动全改），学习模式 `WordCard` 支持答题前常显全部字段，顺手清掉一处 i18n 硬编码技术债。`cargo test` 12/12、`npm run build` ✓（三语 94/94/94 对齐）。

**踩坑与修复 / 注意事项**
1. **改排序口径必须同时改测试数据**：`leaderboard_picks_best_per_user` 原本插入时不带 `duration_ms`（靠列 DEFAULT 0）。若只把 `ORDER BY` 从 `duration_seconds` 改成 `duration_ms` 而不给样本赋值，则所有行 ms 恒为 0，排序退化成 `id ASC`，“同分取耗时最少”的断言会失去意义。修法：样本元组加第 4 位 ms（`dur*1000`），INSERT 补列，断言改为 `50000`。**通用教训：新增排序字段时，单测的造数必须让该字段在样本间有可比差异。**
2. **SELECT 新增中间列会顶往后面的 r.get(N) 索引**：get_leaderboard 把 `duration_ms` 插在 `duration_seconds` 与 `created_at` 之间，`created_at` 的索引从 3→ 4，忘记改会读到错列。防回归：优先用显式列名，改 SELECT 后逐个对对 `row.get()` 的下标。
3. **学习模式“全字段常显”与测试模式“防答案泄露”是一对矛盾**：单/复数格式（`der Hund`）直接含冠词＝答案。用 `showAll`/`revealed` 两个独立开关合并控制（`showForms = revealed || showAll`）：LearningView 传 `:show-all="true"`（看完信息再选），TestView 不传（仍靠 revealed）。不要因为“都显示”而把测试模式也常显。
4. **硬编码中文标签是 i18n 技术债**：WordCard 旧版直接写 `单数:`/`复数:`，切英文/德文不变。本轮新增 `word.{phonetic,meaning,single,plural}` 三语各 4 键（总 key 90→94），用 node 脚本同时写入三份 json 再跑叶子键对齐脚本校验，避免手写遗漏。
5. **单词卡放大上色（阶段13后补）**：按用户诉求将音标/中英含义/单复数放大并胶囊化（音标 `bg-indigo-50`、中文蓝、英文青、单词 `text-5xl`），单/复数用新增浅底胶囊类 `.yg-form-pill--der/die/das`（写在 style.css @layer components，与实心 `.yg-gender-*` 同色系但白底上更柔和易读）。**关键业务点**：德语复数冠词恒为 `die`（与词性无关），故上色调配不能直接用 `word.gender`，而是正则提取格式串开头的实际冠词 `^(der|die|das)\b` 决定颜色（单词红色仅当单数确实是 der）。自定义颜色类需同时用 build 后检 dist CSS 确认已生成（Tailwind 只生成源码出现过的调色类）。

## 阶段10 · 全局视觉统一（动物背景 + 统一胶囊 + 全局回首页）
**成功**
- 一次落地多项诉求：返回按钮胶囊化（所有视图统一 `.yg-pill`）、✓/✗ 图标加圆形背景、错题徽章换色、全局「回到首页」悬浮胶囊（App.vue 一处实现，按 route.name 排除 home/login/register）、可爱动物线稿背景（`components/AnimalDecor.vue` 内联 SVG，零新增图片资源）、并列按钮等宽等高（`.yg-action`）、首页卡片收窄 `max-w-lg`。`cargo test` 11/11、`npm run build` ✓；dist CSS 层叠校验：自定义类落在 components（9180–11681），`.bg-blue-600` 在 utilities（14963），彩色卡仍正常。

**踩坑与修复 / 注意事项**
1. **背景装饰层的“底色遮挡”陷阱**：动物层是 `position:fixed; z-index:-1`，按层叠规则它只高于根背景、低于普通流内块元素的背景。首页原先 `.yg-home{background-color:#f6f8fb}` 这类**不透明页面底色会把装饰整个盖掉**。解法：纹理与渐变上移到 `body`（加 `background-attachment: fixed`），页面根容器保持透明，卡片改 `rgba(255,255,255,.88)` 半透白。**约定：新页面根容器不得铺不透明底色。**
2. **并列按钮一大一小的根因**：一个按钮带 `flex-1`、另一个不带，`flex` 容器下宽度必然不等（与文案长短无关）。统一用 `.yg-action{flex:1 1 0; height:42px}` + 容器 `items-stretch`。
3. **移除 `disabled:opacity-50` 等工具类时要补 CSS**：改用 `.yg-action:disabled` / `.yg-pill:disabled`，否则禁用态无视觉反馈。
4. **窗口标题有两个来源**：`index.html` 的 `<title>`（仅 Web dev 可见）与 `tauri.conf.json > app.windows[0].title`（实际的原生标题栏）。只改 i18n `app.title` 不影响原生标题栏；且 conf 改动**不热更**，必须重启 `tauri dev`。
5. **错选徽章避开词性三色**：原用 rose 与“der 红”接近易误读，改紫罗兰 `#8b5cf6`（与 der红/die蓝/das绿 均不同色，白卡/浅底上对比充足）。
6. **改前端模板前必须 Read 最新内容**：本轮多次因凭记忆写 `original_text`（按钮 class、标题层级）导致 SearchReplace 不中；dev 一直在跑、文件已被上一轮修改，必须先读再改。
7. **语言切换原先只存在于首页头部**（“前后不一致”的真正根因）：登录/注册/答题/错题本等页面根本无法切语言。解法：上移到 App.vue 全局控制簇（`const { locale } = useI18n()` 绑定 `:value` + `setLocale`），并删除首页头部重复 select。新增 i18n key 必须三份同时加，并用 node 扁平化比对校验叶子 key 集合（已校 89/89/89 全对齐）。
8. **用户 reject 会静默回退文件**：ProfileView/LeaderboardView 的 `.yg-pill` 被拒绝后仍是 `text-sm text-gray-500`，与其他 7 个视图不一致。改完一轮后应用 grep 复核落点，不凭记忆假设改动仍在。
9. **悬浮按钮尺寸与类型安全**：初版 FAB（9px/18px padding、0.9rem）视觉过大，改为统一 `.yg-fab`（height 30px、padding 0 12px、0.78rem）与语言胶囊同规格成簇。另：在 SFC 里误写 `i18n.value`（应为 `i18n.global.locale.value` 或直接 `useI18n().locale`）会报类型错；项目 `npm run build` = `vue-tsc --noEmit && vite build`，能兜住类型错误，不要只信“build 很快通过”。
10. **国旗 emoji 在 Windows 不可用**：品牌位原用 🇩🇪 + 蓝靛渐变底，Windows 无国旗 emoji 字体→渲染成“DE”字母方块，且与德国国旗配色无关。改为内联 SVG 三色旗组件 `components/BrandMark.vue`（黑 #26282b / 红 #d6303a / 金 #f5c518 + 玻璃高光 + 白色描边），props `size`/`dots`（dots ＝ der/die/das 三色小点）。圆角靠外层 `overflow:hidden` 实现，避开 SVG `<defs>/<clipPath>` 多实例 id 冲突；登录页透传 `@click="secretTap"` 仍生效（单根组件 attrs  Fallthrough）。结论：桌面端图标不用 emoji 作语义标识，一律内联 SVG。
11. **控件位置：习惯优先于“架构最优”**（用户回推）：语言选择器按“全局统一”上移到 App.vue 右下角后，用户仍要求放回**首页右上角原位置**。修正做法：主入口回 HomeView 头部（`.yg-pill` 风格的 select），同时因为登录/注册页没有首页头部，在右下角**仅这两页**保留一个语言胶囊，避免它们失去切语言入口。教训：改“入口摆放位置”前应先确认偏好，不要为统一而统一。
12. **全局悬浮控件遮挡页面底部操作区**（用户发现）：App.vue 右下角 `position:fixed` 的「回到首页」胶囊与 TestView 页脚的「下一题」重叠；窗口宽 720（min-width）时 `max-w-2xl` 内容列几乎顶满，悬浮胶囊还会压住错题列表行右侧的删除按钮。修复：**删除悬浮「回到首页」**，将退出入口归位到各页头部 —— TestView 新增顶部 `⌂ 回到首页` 胶囊（底部只留上一题/下一题），其余 7 页已有 `← 返回` 胶囊且本就跳 home；登录/注册的语言胶囊从右下角改到**右上角**（该区域无交互内容）。教训：加 fixed 悬浮层前必须遍历各页底部/角落的可点元素（页脚按钮、列表行尾操作）；窄窗口（min-width 720）下居中收敛失效，边缘安全区比设计稿窄很多。验证：`npm run build` 后 grep 全 `src/` 的 `position: fixed`，仅剩背景装饰层（z-index:-1、pointer-events:none）与登录注册语言胶囊。
13. **计时“看不到走动”的两层成因 + 回退文件未复核**：① 产品层面——上轮把计时改成“只显示呼吸圆点、悬停 tooltip 才有数字”，用户直接感知为“时间不走”；抽象指示器不能代替计时读数，必须常显 mm:ss。② 环境层面——WebView2（Tauri）在窗口后台/遮挡时会节流 setInterval，秒数会停在旧值；因此 `display` 不采用累加计数，而是每次 `Date.now() - startAt` 求差（永不漂移），并监听 `visibilitychange` 回前台立即补一次 tick；`startAt` 为 0 时以当前时刻兜底，避免算出 1970 起的巨大数值。③ 开发流程——磁盘上 Timer.vue 实际已被 reject 回退成旧版，我却按记忆以为新版在，再次印证第 8 条；改前先 Read/grep 确认当前状态。④ 改 `@keyframes` 时多写一个 `}` 会触发 lightningcss “应为 @ 规则或选择器”并使 build 失败，花括号要成对核对。
14. **计时口径改造（正计时到毫秒 + 确认后冻结）**（用户新需求）：关键细节 4 点。① **冻结点位置**：`stopTimer()` 必须在 `submit()` 第一行（`await invoke` 之前），否则把 IPC + 写库耗时算进成绩；② **毫秒刷新用 `requestAnimationFrame`**，setInterval(1000) 无法支撑 ms 读数；停止时靠 `watchEffect(onCleanup)` 回收 rAF 与 `visibilitychange` 监听，避免组件卸载后继续申请帧；③ **格式口径下沉**到 `utils/time.ts`（`formatDuration(ms, withMs)`），Timer 与 ResultView 共用，避免两处各自实现 hh:mm:ss 不一致；结果页优先用本次冻结的 ms，内存丢失（刷新）时回退后端 `duration_seconds`；④ 后端 `tests.elapsed_seconds` 仍为整秒，若要 ms 入库需双层库加列+迁移（本次未改后端，11 单测仍绿）。另：本轮发现 dev 进程会随应用窗口关闭而退出（新代码不生效），排查“改了没反应”先看终端是否还在跑；孤儿 vite 会让重启报 `Port 1420 is already in use`，需等端口释放再启。
15. **写文档前先验证路径存在**：给 PROJECT_MAP 补充前端目录时，凭旧记忆写了 `api/invoke.ts # 后端命令封装`，实际项目里 stores 直接 `invoke("@tauri-apps/api/core")`、根本没有 `src/api/` 目录（Glob 核实后才删除）。教训：往 PROJECT_MAP 写具体文件路径前必须先 Glob/Read 确认，否则文档会带后续开发走错路。

## 阶段12·用时精确到毫秒入库（双层库迁移）
1. **新增单测** `duration_ms_backfill_on_old_schema`：内存库手建“旧版”test_records（无 duration_ms）→跑 `migrate_add_duration_ms`→断言列已补且旧行回填 `duration_seconds*1000`。cargo test 从 11→**12 全绿**，零 warning。
2. **迁移与命令两个坑**：① `///` 文档注释不能放在函数参数之间（Rust 报“allow/cfg/... are the only allowed built-in attributes in function parameters”），参数上方只能用 `//` 行注释；② Tauri 新增命令参需前端 invoke **同时传**（camelCase `durationMs` → snake_case `duration_ms` 自动映射），否则运行时报缺参，故前后端一版本内同改。③ base.db 只含 words（`test_records` 全在 overlay）→无需重生 base.db，只启动时迁移 overlay；④ `SELECT *` 加列后位置索引会全乱，故用显式列名 + r.get(N)（新列插在中间，created_at 索引 5→6，必改）。防回归点：老行回填不能遗漏（新行 DEFAULT 0，旧行不回填会显 0ms）；排行榜排序保留 duration_seconds，不动口径。

---

## 阶段9 · UI 美化 + 错题错选记录（实机走查驱动）
**成功**
- 用户实机走查报 4 点：首页 6 卡空白无字 / 卡片要居中 / 测试计时不显眼 / 错题需图标区分错选与正确。逐条修复：Tailwind v4 自定义类归 `@layer components`（解卡片）；首页卡 `flex-col items-center justify-center` + 图标；mistake_book 新列存错选，错题本 ✓/✗ 徒章；Timer 做脉搏小点胶囊。`cargo test` 11/11、`npm run build` ✓。

**踩坑与修复 / 注意事项**
1. **新列中间态 dead_code 警告**：先改 models.rs 定义 MistakeItem、后改 commands.rs 使用时，dev 热重建会短暂报“struct never constructed”；commands.rs 一编译即消失，属时序中间态无需处理。
2. **错题本需“错选”得存数据**：mistake_book 原本只存 word_id，无法还原用户当时选错了哪个。方案：加 `last_wrong_gender`，submit_test 错题分支由 `INSERT OR IGNORE` 改为 `INSERT..ON CONFLICT(user_id,word_id) DO UPDATE`（同词重错则更新错选+置顶 added_at）；旧数据 last_wrong_gender 为 NULL→前端仅显示正确答案，优雅降级。
3. **词性配色是红线**：错题页旧 genderClass 把 der 蓝/die 红写反了（规范要求 der红#e5484d/die蓝#3b82f6/das绿#22a06b）。改为统一走 `genderColor` 内联 style（避开 Tailwind 任意值类与层叠）。
4. **新增自定义类必须入 `@layer components`**：本轮 `.yg-chip/.yg-timer-dot/.yg-module` 全放 components 层（因工具类在 utilities 层优先级更高，能覆盖背景）；`@keyframes` 放顶层。测试建用户 FK：mistake_book.user_id 有外键，单测直插需先建 users 行。
5. **徒章与背景撞色（二次走查反馈）**：错题卡 ❌ emoji 红与白卡片、以及“红/green 徒章背景 + 词性彩色文字”互相叠加难读。改：左侧图标换成自带 rose 实底的圆形 `✗` 徒章（独立不混色）；`yg-chip` 改为**中性浅灰背景**，仅 ✓/✗ 标记与边框带语义色，词性文字颜色不再与彩色背景碰撞。
6. **学习模式错题入库**：学习模式原本纯浏览不落库。新增 `report_mistake(userId,wordId,wrongGender)` 命令（复用与 submit_test 完全一致的 ON CONFLICT upsert），LearningView 在选定且答案错时即时 invoke 写入，并提示“已加入错题本”。command 先注册进 lib.rs 前会短暂报“never used”，注册即消。未单独写单测（upsert 语义已由 db.rs `mistake_book_upsert_updates_last_wrong_gender` 覆盖）。
7. **首页美化三轮**：① 卡片“贴左上”→ grid 容器加 `w-full max-w-3xl mx-auto`，main 改 `flex flex-col items-center justify-center` 实现水平+垂直居中；② 顶部用户名/退出/语言→白底胶囊按钮（rounded-full + border + shadow-sm + hover），退出 hover 转玫瑰色；③ 纯白单调→新增 `.yg-home`（置于 @layer components）用 `radial-gradient` 点阵纹路 + 柔和渐变叠加（background-size 两层分别 22px 平铺与 100%）。

---

## 阶段8 · 角色权限（管理员专属 JSON 导入）
**成功**
- 需求：仅种子账号 `delta666`/`665216` 能上传/解析 JSON 写库，其他新注册为普通账号（无导入入口，其余功能完整）。采用**三重门控**：后端 `import_words_json` 新增 `user_id` 参数并查 `is_admin!=1 → Err(FORBIDDEN)`（真正确权）；路由 `meta.requiresAdmin` 守卫非管理员退回 home；HomeView 把 admin 模块标 `adminOnly`，`modules` 改为 `computed` 按 `userStore.isAdmin` 过滤。`cargo test` 10/10、`npm run build` ✓。

**踩坑与修复 / 注意事项**
1. **老库需列迁移**：`CREATE TABLE IF NOT EXISTS` 不会给已存在的 users 表加新列，直接 SELECT is_admin 会报错。用 `PRAGMA table_info(users)` 判列后 `ALTER TABLE main.users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0`，在 init_db 内、建表之后、种子之前执行。
2. **种子幂等**：`ensure_admin_user` 先 `COUNT(username='delta666')`，无则插（bcrypt hash）、有则 `UPDATE is_admin=1`；cost=10 的 hash 只在首次创建时算，避免每次启动重复哈希。密码直写走 INSERT（绕过 register 的 len>=6 校验）。
3. **serde 命名**：User 新增 `is_admin` 必须给 struct 加 `#[serde(rename_all="camelCase")]`，否则前端拿到 `is_admin` 而非 `isAdmin`。前端持久化在 localStorage 的旧会话无 isAdmin→`isAdmin` computed 用 `?? false` 兵底（需重新登录才刷新角色）。
4. **UI 隐藏不等于安全**：入口隐藏/路由守卫都可绕过，故后端 FORBIDDEN 为唯一可信门禁；前端 AdminView onMounted 再做一道防御退回。invoke 必传 `userId`（snake_case↔camelCase：`user_id`↔`userId`）。
5. **Tailwind v4 层叠陷阱（实机走查发现）**：首页 6 个模块卡片空白不显字。根因：`style.css` 里 `.yg-card{background:#fff}` 写在**非 layer**区域，而 `bg-blue-600` 等工具类在 `@layer utilities`——未分层样式优先级**高于**分层样式，白底覆盖了彩色背景 → 白底+`text-white` 白字不可见。修复：把 `.yg-card`/`.yg-press`/`.yg-gender-*` 全部包进 `@layer components{}`（低于 utilities），工具类才能覆盖。验证：`npm run build` 后 dist CSS 层序 `theme→base→components→utilities`，`.bg-blue-600` 在 utilities、`.yg-card` 在 components。教训：Tailwind v4 自定义类必须归层，且此类渲染问题单测/构建均测不出，必须实机走查。

---

## 阶段7 · UI 美化 + i18n 全覆盖 + 打包验证
**成功**
- i18n：确认 zh-CN/en/de 三份各 111 key 完全对齐（learning/admin/leaderboard/profile/mistake/result 均有），默认 zh-CN、fallback en，切换持久 localStorage。UI：style.css 加渐变背景、`.yg-card:hover` 阴影抬升、`.yg-press:hover` 轻抬。打包：`npm run tauri build` 自动下 WiX/NSIS → 产出 `YouGerm_0.1.0_x64_en-US.msi`(3.03MB) + `YouGerm_0.1.0_x64-setup.exe`(2.20MB)；`cargo test` 9/9 零 warning。

**踩坑与修复 / 注意事项**
1. **新 shell 丢 RUSTUP_HOME 导致 cargo 报错**：`E:\RustTool\cargo\bin\cargo.exe` 是 rustup 代理，缺 `RUSTUP_HOME` 时报“no default is configured”。用户级环境变量不会自动注入已启动的会话；遇到时在命令前内联 `$env:RUSTUP_HOME="E:\RustTool\rustup"; $env:CARGO_HOME="E:\RustTool\cargo"`。
2. **PowerShell 将 cargo stderr 当错误使 ExitCode=1**：`2>&1` 管道下 cargo 进度输出走 stderr 会伪装成失败；看 `test result: ok. N passed` 为准，或 `2>$null`/写日得过滤。
3. **tauri build 首次联网拉 WiX/NSIS**：缓存在本地后构建快；release LTO 编译约 2.5 分钟属正常。identifier 以 `.app` 结尾只在 macOS 有_warning，Windows 无影响。
4. **unused_mut/unused import 微警告**：rusqlite 方法均 &self，`MutexGuard` 不需 mut；命令层测试模块若无用 `super::*` 会告警——用真实的 `ImportWord` 反序列化单测既修警告又加覆盖。

---

## 阶段6 · 管理员 JSON 增量导入
**成功**
- 后端 `import_words_json(state, app: AppHandle, json)`：`serde_json` 解析 → 一次性用合并 CTE 载入 base+overlay 的 `(german_word,gender)` 到 `HashSet` 做跨库幂等 → 事务写新词入 main.words（id 自 1e6）→ 分阶段 `app.emit("import-progress", {stage,processed,total})`（parsing/validating/writing）。前端 AdminView（`<input type=file>`+`file.text()`+进度条，`listen` 事件），登录页连点标题 5 次隐藏入口。`cargo test` 8/8（新增 `import_seen_set_covers_base_words_cross_db`）、前端 build 2738、cargo build 出 exe。

**踩坑与修复 / 注意事项**
1. **跨库幂等不能只靠 main 的 UNIQUE**：main.words 的 `UNIQUE(german_word,gender)` 只能拦 overlay 内部重复；若词已在 base，`INSERT OR IGNORE` 仍会写进 main → 合并视图出现重复。正确做法：先把 base+overlay 存量键集合装入 seen（一次查询），内存判重；测试专门验证 base 词属于 seen。
2. **事件推送需 AppHandle + Emitter**：command 参数 `app: tauri::AppHandle` + `use tauri::Emitter;` 才能 `app.emit(...)`；能力用 `core:default`（含 core:event），前端 `@tauri-apps/api/event` 的 `listen` 直接可用，无需改 capabilities。emit 频率节流（每 total/20 一条）避免风暴。
3. **参数命名**：Rust `import_words_json` snake_case → 前端 invoke 传 `json`（单词名无下划线所以不变）；若将来改 `json_str` 则要传 `jsonStr`。
4. **隐藏入口不强制登录**：/admin 无 `requiresAuth`（登录页连点也能进），因导入不依赖具体用户；如后续要收紧可改 requiresAuth。
5. **幂等直观验证**：把同一份 `json_20261017_noun.json` 当增量导入→应显示 inserted 0 / skipped 771（因已全部在 base），正好跨库幂等现场演示；真正新词才入 main 且 id≥1e6。

---

## 阶段5 · 排行榜与学习模式
**成功**
- 后端 `get_leaderboard(question_count)`：用窗口函数 `ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY accuracy DESC, duration ASC, id ASC)` 取每用户最佳，外层再排序 LIMIT 10，rank 在 Rust 逐行赋值；注册 lib.rs。前端 LeaderboardView（10/20/30/50/100 题 Tabs + 前10表）、LearningView（复用 WordCard/GenderOptions，点选即翻牌显对错+解析，无计时）。`cargo test` 7/7（新增 `leaderboard_picks_best_per_user`）、前端 build 2735 modules、cargo build 出 exe。

**踩坑与修复 / 注意事项**
1. **DBD 的排行榜 SQL 在 SQLite 不可直接用**：`GROUP BY user_id HAVING accuracy=MAX(accuracy) AND duration=MIN(duration)` 是非聚合列取值不确定写法（MySQL 风），同一用户 MAX 正确率与 MIN 耗时可能不在同一行 → 选不到正确最佳记。改窗口函数 rn=1，内层 partition 排序先确定“每用户最佳行”。
2. **同分 tie-break 三级排序**：partition 内 `accuracy DESC, duration ASC, id ASC`，id 兼做稳定序防平局飘移；外层排名同为 `accuracy DESC, duration ASC`。测试用例 A(0.8/50s与0.8/60s) 验证取 50s。
3. **WordCard 泄露答案（波及阶段3）**：卡片总展示 single/plural_format（如“der Tisch …”）会在答题前直接暴露词性。新增 `revealed` prop（默认 false）门控解析区，答题/学习页只在揭晓后传 true。学习模式本就需隐藏，顺便修正了测试模式的隐性 bug。
4. **学习模式无需新命令**：直接复用 `fetch_test_words(source=db, count=null)` 拿全库洗牌一次，前端 idx 逐题浏览到底重洗（restart），避免反复网络/进程开销。

---

## 初始数据录入（Base 词库）
**成功**
- 真实词库 `app/noun_json/json_20261017_noun.json`（771 条：der231/die261/das279）已录入 `resources/base.db`；重写了 `examples/gen_base_db.rs`：`serde_json` 解析 → 事务+`prepare_cached` 批量 `INSERT OR IGNORE`（UNIQUE(german_word,gender) 幂等）；`cargo run --example gen_base_db` 后 `cargo test` 6/6 仍绿。

**注意事项**
1. **JSON 字段即 base.words 列**：snake_case 与表列名逐一对应，`Seed` 结构体无需 `#[serde(rename)]`；可空字段用 `Option<String>` + `#[serde(default)]` 防缺键 oops。
2. **只重装 base.db 不影响已有 overlay**：base 与 overlay 分离，AppData 里的 overlay.db 无需删；下次启动重新 ATTACH 新 base 即见 771 词（旧测试记录引用的 base id 1~32 仍在新 base 内）。
3. **bundle.resources 仍指 resources/base.db**：打包只带 base.db（二进库），JSON 为构建期产物不入包（减体积）；改数据源后只需重跑 example 重生成 base.db。
4. **控制台中文乱码**只影响 println 展示，入库数据 UTF-8 正常（rusqlite 存的是真 Unicode）。

---

## 阶段4 · 错题本与个人中心
**成功**
- 后端新增并注册 4 命令：`list_mistakes`/`remove_mistake`/`clear_mistakes`/`get_history`；`submit_test` 加 `source` 参数实现「错题重练答对→DELETE 自动移出错题本」。前端 MistakeBookView（列表含单复数、重练入口、单删、清空确认）、ProfileView（历史记录 + 展开复用 `get_record_details` 看明细）。`cargo test` 6/6（新增 `mistake_repractice_correct_removes_from_book`）、前端 build 2731 modules 通过。

**踩坑与修复 / 注意事项**
1. **签名变更要前后端同步**：`submit_test` 新增 `source: String` 后，若前端 invoke 不传该参会 Rust 反序列化失败报参数缺失——务必同步改 `testStore.submit()` 传 `source: source.value`。
2. **命令返回类型要先 import**：`get_history` 用 `HistoryRecord`，`use crate::models::{...}` 漏它直接编译不过——新增返回类型记得补进 mod commands 的 use 列表。
3. **重练预选题库**：错题本「重练」跳 `test-config?source=mistake`，TestConfigView 用 `route.query.source` 初始化 `source` ref，复用既有抽题链路（fetch_test_words 已支持 mistake）。
4. **自动移出只在 source==mistake 且答对时触发**：普通测试答对不应动错题本；答错则照常 `INSERT OR IGNORE` 入本。
5. HomeView 早为 mistake/profile 预留了 `router.hasRoute` 入口，加路由后自动由「开发中」变为可点，无需改 Home。
6. **工具链复核**：会话开始时用户担心 Build Tools 未装；实测 vswhere 报告「Visual Studio 生成工具 2022」、MSVC 14.44 link.exe 存在、`rustc hello.rs` 出 exe 运行 ok——之前看到的是安装未完成时的状态，现已就绪（Rust 在 E:\RustTool）。用户机上的“visual studio”其实是 VS Code（无编译器），故补装了 Build Tools。

---

## 阶段3 · 核心测试模式
**成功**
- Rust `submit_test`（写 records+details，错题 `INSERT OR IGNORE` 幂等）、`get_record_details`（明细 join CTE）；前端 testStore + TestConfigView/TestView/ResultView + WordCard/GenderOptions/Timer 组件；`cargo test` 5/5、前端 build 通过。

**踩坑与修复 / 注意事项**
1. **答题记录数据流**：TestConfig→Test→Result 跨页需共享抽题与作答，用 **Pinia `testStore`** 持有 words/choices/current/startedAt/result；Result 页直接用 store 本地数据渲染（快，无需回查），仅历史详情才 `get_record_details`。
2. **未答题处理**：`submit` 只提交已答明细（`choices!==null`），`question_count` 仍按配置题量传入，正确率=correct/questionCount，避免把未答算对。
3. **已答不可改**：`choose()` 内 `if choices[i]!==null return false`；回看时 GenderOptions 依 `revealed` 置 `disabled`，符合 PRD「回看展示当时选择不可更改」。
4. **200ms 自动跳转**：仅当非最后一题时 `setTimeout(next,200)`，最后一题停留待用户点结束。
5. **词性配色**：der 红/die 蓝/das 绿 用 CSS 变量 `--gender-*` + `.yg-gender-*`，正确项 emerald ring、错误项 red ring。严格三选一按钮卡。
6. Naive UI 命令式弹窗用 `createDiscreteApi(['dialog','message'])`（脱离 Provider），结束确认框用它。

---

## 阶段2 · 用户系统与路由
**成功**
- `register_user`/`login_user`（bcrypt cost10），Login/RegisterView，router 守卫（未登录→login，已登录访问登录/注册页→home），Home 主菜单。**`tauri dev` 真实运行验证**：AppData 下自动建 `yougerm_overlay.db` 及 `-wal/-shm`，双层 DB 运行期生效。

**踩坑与修复 / 注意事项**
1. **命令错误码 i18n**：Rust 对业务错误返回固定码（`USERNAME_EXISTS`/`LOGIN_FAILED`），前端 `String(e).includes(code)` 映射到本地化文案；校验类中文消息兜底直接显示。
2. **会话保持**：登录态写 localStorage（`yougerm.user`），userStore 初始化时恢复；刷新/重开免登录。退出登录 `logout()` 清 localStorage 并 replace 到 login。
3. **守卫依赖 Pinia**：router `beforeEach` 内调用 `useUserStore()`，须在 `app.use(createPinia())` 之后（main.ts 已按序）。顶层不要直接 useStore。
4. Home 模块入口对未建路由用 `router.hasRoute(name)` 兜底提示「开发中」，分阶段边建边可跑。
5. 运行 dev 会 watch `src-tauri` 反复重编译，测试/编译前记得停 dev 以免抢 cargo 锁。

---

## 阶段0 · 环境搭建
**成功**
- Rust 工具链最终落 `E:\RustTool`（rustup/cargo home），MSVC 用 VS2022 Build Tools + Windows11 SDK；`cargo build` 冒烟 + YouGerm 全量编译均通过。

**踩坑与修复**
1. **误以为有 Visual Studio**：用户机器实为 **VS Code（编辑器）**，不含 MSVC 编译器 `cl.exe`。→ Tauri 必须另装 **VS C++ Build Tools**（含 VCTools 工作负载 + Windows SDK）。判断方法：`vswhere -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64` 或全盘搜 `cl.exe`。
2. **winget 搜源超时**：默认会去 `msstore` 源导致 `0x80072ee2` 失败。→ 加 `--source winget` 只用 winget 源。
3. **两个 winget 安装不能并行**：会抢全局锁且后台命令复用同一 shell 互相打断（第一个被第二个 kill）。→ **串行**在一条命令里跑完（先 Build Tools 再 Rust），期间不占用同一 shell。
4. **Build Tools 退出码 5008**：首次 `--quiet` override 失败；改 `--passive` + 显式 `--add ...VCTools;--includeRecommended --add Microsoft.VisualStudio.Component.Windows11SDK.22621` + `--force` 成功。
5. **Rust 装到默认 C 盘而非 E:\RustTool**：winget 提权子进程未继承 `RUSTUP_HOME/CARGO_HOME`。→ 事后 `Move-Item` 把 `%USERPROFILE%\.cargo/.rustup` 迁到 `E:\RustTool\{cargo,rustup}`，再设用户级环境变量并把 `E:\RustTool\cargo\bin` 加入用户 PATH，`rustup default stable-msvc` 正常。
6. **rustup 装了但无默认工具链**（`no rustc is currently active`）：早期 `--default-toolchain` 被中断未落。→ 显式 `rustup default stable-msvc`。

**注意事项**
- PowerShell 把 cargo/rustc 的 stderr 进度当 error 显示（红字），非真失败，看 exit code 与产物判断。
- 新终端若 cargo 不在 PATH，手动 prepend `E:\RustTool\cargo\bin` 并设 `RUSTUP_HOME/CARGO_HOME`（见 PROJECT_MAP §7）。

---

## 阶段1 · 脚手架 + 双层数据库架构
**成功**
- `create-tauri-app` 生成 vue-ts（Tauri 2 / Vite 8 / TS 6）。前端接 Tailwind v4 + Naive UI + Pinia + Router + i18n。
- 双层 DB：overlay 建表 + ATTACH base + 增量词 id 起点 1,000,000；`cargo test --lib` 3 项全过；`cargo build` 出 app.exe(14.7MB)；`npm run build` 前端通过。

**踩坑与修复**
1. **SQLite 不允许持久视图跨 ATTACH 库**：DBD.md 要求 overlay 建 `CREATE VIEW v_all_words AS SELECT * FROM base.words UNION ALL main.words`，运行报 `view v_all_words cannot reference objects in database base`。→ **改用运行时 CTE** `ALL_WORDS_CTE`（`WITH v_all_words AS (SELECT ... FROM base.words UNION ALL SELECT ... FROM main.words)`），每条查询前置该 CTE，保留 `v_all_words` 名称，功能等价且合法。
2. **base.db 生成死锁**：`build.rs`（tauri-build）在编译 example 前就校验 `bundle.resources` 里 `resources/base.db` 是否存在，而 base.db 又需靠 example 生成 → 循环。→ 生成期**临时移除** `tauri.conf.json` 的 `bundle.resources`，跑 `cargo run --example gen_base_db` 生成后再恢复配置。
3. **`tauri dev` 不拷贝 bundle.resources**：开发期 `resource_dir()` 下没有 base.db。→ `locate_base_db` 多候选路径探测（打包资源 / exe 同级 resources / dev 的 CWD `resources/base.db` 与 `src-tauri/resources/base.db`），dev 与 prod 通用。
4. **`app.manage` 报 no method**：缺 `use tauri::Manager;`。→ lib.rs 引入 Manager trait。`init_db(&*app)`：setup 闭包给的是 `&mut App`，需 reborrow `&*app`。
5. **rusqlite 选型**：放弃 sqlx 异步（连接池下 ATTACH 需每连接执行、且 bundled 不如 rusqlite 直接）。用 **rusqlite `bundled`**（自带编译 SQLite C，免系统依赖）+ 单连接 `Mutex<Connection>`，保证 ATTACH 在同一连接持续生效。

**注意事项**
- 改种子词后需重跑 `cargo run --example gen_base_db` 覆盖 base.db。
- `base.db` 与 overlay 的 words **列顺序必须一致**（CTE 里显式列出列名保证 UNION ALL 对齐）。
- 命令参数 JS 侧用 camelCase（`userId`）映射 Rust snake_case（`user_id`）。
- bcrypt 用 0.16；模型 `#[serde(rename_all="camelCase")]` 对齐前端 types.ts。
