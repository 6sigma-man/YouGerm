<script setup lang="ts">
// 项目介绍（全局只读页）：分类分层展示全部功能，并集中维护“更新变动说明”。
// 约定：每次功能新增/修改/优化后，在 changelog 顶部追加一条三语记录，保持中英德同步。
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";

const router = useRouter();
const { t } = useI18n();

type ChangeKind = "new" | "opt" | "fix";
interface ChangeEntry {
  date: string;
  kind: ChangeKind;
  zh: string;
  en: string;
  de: string;
}

interface FeatureSection {
  id: string;
  icon: string;
  tint: string;
  items: { key: string; icon: string }[];
}

const sections: FeatureSection[] = [
  {
    id: "core",
    icon: "📚",
    tint: "var(--color-blue-600)",
    items: [
      { key: "gender", icon: "🎭" },
      { key: "plural", icon: "🔢" },
      { key: "noun", icon: "📦" },
      { key: "verb", icon: "⚡" },
      { key: "adjective", icon: "🎨" },
      { key: "special", icon: "✨" },
      { key: "learning", icon: "📖" },
      { key: "test", icon: "📝" },
      { key: "placementExam", icon: "🎓" },
    ],
  },
  {
    id: "scope",
    icon: "🎯",
    tint: "var(--color-emerald-600)",
    items: [
      { key: "range", icon: "🧩" },
      { key: "modules", icon: "🗂️" },
      { key: "scenes", icon: "🌿" },
      { key: "reset", icon: "↺" },
    ],
  },
  {
    id: "practice",
    icon: "🔁",
    tint: "var(--color-cyan-600)",
    items: [
      { key: "review", icon: "🔁" },
      { key: "mistakes", icon: "📕" },
      { key: "listen", icon: "🎧" },
      { key: "dictate", icon: "✍️" },
      { key: "flash", icon: "🃏" },
      { key: "memory", icon: "🧠" },
      { key: "battle", icon: "🎮" },
    ],
  },
  {
    id: "vocab",
    icon: "🗺️",
    tint: "var(--color-violet-600)",
    items: [
      { key: "genderGuide", icon: "🧭" },
      { key: "sceneClass", icon: "🌍" },
      { key: "wordMap", icon: "🗺️" },
      { key: "export", icon: "📤" },
      { key: "compare", icon: "🔍" },
    ],
  },
  {
    id: "growth",
    icon: "🐋",
    tint: "var(--color-indigo-500)",
    items: [
      { key: "profile", icon: "👤" },
      { key: "leaderboard", icon: "🏆" },
      { key: "capsule", icon: "⏳" },
      { key: "aquarium", icon: "🐋" },
      { key: "audioFx", icon: "🔊" },
    ],
  },
  {
    id: "manage",
    icon: "⚙️",
    tint: "var(--color-slate-700)",
    items: [
      { key: "login", icon: "🔐" },
      { key: "import", icon: "📥" },
      { key: "wordManage", icon: "🗃️" },
      { key: "batchDelete", icon: "🗑️" },
      { key: "settings", icon: "⚙️" },
      { key: "voiceTest", icon: "🎙️" },
    ],
  },
];

const stats = [
  { valueKey: "about.statFeaturesValue", subKey: "about.statFeaturesSub" },
  { valueKey: "about.statItemsValue", subKey: "about.statItemsSub" },
  { valueKey: "about.statLangsValue", subKey: "about.statLangsSub" },
];

// 更新变动说明：新条目追加在最前（倒序），一次维护三语，无需改模板。
const changelog: ChangeEntry[] = [
  {
    date: "2026-12-31",
    kind: "fix",
    zh: "修复一键安装版读不到随包预渲染音频与纠正发音的根因：`resource_voices_dir()` 曾把用户数据目录误判为随包资源，导致 `audio_dirs()` 退化为两处同指用户目录，11,653 个 @5 音频与纠正覆盖层全被遮蔽、安装版只能现场合成基线错音（如 Chor）；现安装版只查随包只读资源并对目录去重，随包 163 条纠正发音恒优先。新增 Chef 经验证纠正音（IPA PER 0.333→0.000，双 ASR 无回归），纠正音总数 163；设置页「发音引擎」「一键渲染」新增三语警示，提醒用户不要改动随包音频。",
    en: "Fixed the root cause preventing installed builds from reading bundled pre-rendered audio and pronunciation overrides: `resource_voices_dir()` treated the user data directory as bundled resources, collapsing `audio_dirs()` to two identical user paths so all 11,653 @5 clips and override corrections were shadowed and the installer fell back to synthesizing baseline mispronunciations (e.g. Chor). Installed builds now resolve only bundled read-only resources with deduplication, keeping all 163 verified overrides first. Added a verified Chef correction (IPA PER 0.333→0.000, no dual-ASR regression), bringing overrides to 163; added trilingual warnings on the Voice Engine and Batch Rendering tabs not to modify bundled audio.",
    de: "Ursache behoben, weshalb Installationsversionen keine mitgelieferten Vor-Render-Audios und Aussprachekorrekturen lasen: `resource_voices_dir()` hielt das Benutzerdatenverzeichnis für das Ressourcenverzeichnis, wodurch `audio_dirs()` auf zwei identische Benutzerpfade zusammenfiel und alle 11.653 @5-Clips sowie Korrekturen verdeckt wurden — die Installation erzeugte stattdessen fehlerhafte Baseline-Audios (z. B. Chor). Installierte Versionen verwenden nun ausschließlich die mitgelieferten schreibgeschützten Ressourcen mit Pfad-Deduplizierung, sodass alle 163 verifizierten Overrides Vorrang haben. Ergänzt: verifizierte Chef-Korrektur (IPA-PER 0,333→0,000, kein Doppel-ASR-Rückschritt), damit insgesamt 163 Overrides; dreisprachige Warnhinweise auf den Reitern „Stimm-Engine“ und „Stapel-Rendering“ weisen darauf hin, die mitgelieferten Audiodateien nicht zu verändern.",
  },
  {
    date: "2026-12-31",
    kind: "new",
    zh: "新增「单词审查」模块（名词/动词/形容词/其他词四功能）：选块→选范围→逐词审查，发音/书写分别判对错并进对应错题本，判对即毕业；错题库支持按子范围重审。单词卡改为固定分区（640px 定高、超长词单行自动缩字号、3选1 胶囊统一尺寸）并加「点击我 👉」手指提示。词库地图新增等级×词性矩阵；全项目审计修复跨表台账、性别冠词题、删词清账、空列表语义与多处 N+1；词库去重与音标校对后合并 11,653 词。发音覆盖层经 348 个词典真人/神经音频全量 IPA PER + 双 ASR 甄别，最终 162 条（105 wav + 57 ogg）随 11,653 个 @5 预渲染音频一同打进 Windows NSIS 与 macOS Intel/Apple Silicon DMG 安装包。",
    en: "Added the Word Audit module (noun/verb/adjective/other): pick a block → pick a scope → review word by word, judging pronunciation and spelling independently into separate mistake books, with a correct judgement graduating the word; mistake books can be reviewed by sub-scope. Word cards now use fixed zones (640 px height, single-line auto-shrink for long words, uniform 3-option pills) plus a “Tap me 👉” hint. The word map gained a level × part-of-speech matrix; a full-project audit fixed cross-table ledger pollution, gender article questions, ledger cleanup on deletion, empty-list semantics and several N+1 queries. After vocabulary deduplication and IPA proofreading the merged corpus is 11,653 words. All 348 dictionary/natural and neural audio candidates were screened by full IPA PER + dual ASR, leaving 162 verified overrides (105 wav + 57 ogg) bundled with 11,653 @5 pre-rendered clips in the Windows NSIS and macOS Intel/Apple Silicon DMG installers.",
    de: "Neues Modul „Wortprüfung“ (Nomen/Verben/Adjektive/Sonstige): Block → Umfang → Wort für Wort prüfen, Aussprache und Schreibung getrennt bewerten und in die jeweiligen Fehlerbücher aufnehmen; eine richtige Bewertung entlässt das Wort, Fehlerbücher sind per Teilumfang erneut prüfbar. Wortkarten erhielten feste Zonen (640 px Höhe, automatische Schriftverkleinerung für lange Wörter in einer Zeile, einheitliche 3-Optionen-Kapseln) sowie den Hinweis „Tippe mich 👉“. Die Wortkarte zeigt nun eine Matrix Stufe × Wortart; ein Projekt-Audit behob tabellenübergreifende Ledger-Verunreinigung, Genus-Artikel-Fragen, Ledger-Bereinigung beim Löschen, Leerlisten-Semantik und mehrere N+1-Abfragen. Nach Deduplizierung und IPA-Korrektur umfasst der zusammengeführte Wortschatz 11.653 Einträge. Alle 348 Kandidaten aus Wörterbuch- und neuronaler Audio wurden per vollständigem IPA-PER + Doppel-ASR geprüft; die verbleibenden 162 Overrides (105 wav + 57 ogg) werden zusammen mit 11.653 @5-Clips in die Windows-NSIS- und macOS-Intel/Apple-Silicon-DMG-Installer gepackt.",
  },
  {
    date: "2026-12-30",
    kind: "opt",
    zh: "德语发音默认配置定为「Supertonic（AI）· 音色 6（内部 sid=5）」：全库 11,671 个 @5 预渲染音频覆盖绝大多数词条，已修复的 107 条纠正发音（voices/override/de）在播放链最前端自动优先、与引擎/音色/语速无关；设置页「发音引擎」新增德语发音方案卡片，提供「使用 Supertonic · 音色 6」与「管理单词纠正发音」快捷按钮，仍可在三级选择树改选系统语音。",
    en: "Set the default German pronunciation to Supertonic (AI) · Voice 6 (internal sid=5): all 11,671 @5 pre-rendered clips cover the corpus and 107 verified pronunciation overrides (voices/override/de) are always served first, independent of engine/voice/speed. The Settings → Voice Engine tab now includes a German policy card with quick buttons for “Use Supertonic · Voice 6” and “Manage word overrides”; the system voice remains selectable in the three-level tree.",
    de: "Standardaussprache für Deutsch auf Supertonic (AI) · Stimme 6 (intern sid=5) gesetzt: Alle 11.671 @5-Vor-Render-Clips decken den Wortschatz ab, 107 verifizierte Einzelkorrekturen (voices/override/de) stehen unabhängig von Engine/Stimme/Tempo immer an erster Stelle. Der Reiter „Stimm-Engine“ enthält nun eine deutsche Regelkarte mit den Schnellbuttons „Supertonic · Stimme 6 verwenden“ und „Wortkorrekturen verwalten“; die Systemstimme bleibt im dreistufigen Baum wählbar.",
  },
  {
    date: "2026-12-30",
    kind: "fix",
    zh: "第三轮真实偏差补修：合并音标校对（audio_wrong/mixed 23 词）、中等 PER 真偏差（62 词）与双 ASR 真错读（26 词）共 96 个待修词，用 asyncio 协程生成 845 个候选（8 种 Edge 德语语音 + 定向拼写替身），4 进程音素 PER + 4 进程双 ASR 分片筛选（约 8 分钟），新增安装 39 条 override，累计 107 条（Goethe、Charakter、Onkel、Zoo、Stewardess、Pädagoge、Paradies、krächzen 等）。剩余 57 词中 46 词最佳候选仍不达音素门禁（多为法语鼻音/ɐ̯ 表示差异或超短词），11 词音素达标但双 ASR 一致错读，按防回归原则保留基线；已用 4 进程并行重采样重建发布语音包（11,671 个 @5 WAV + 107 条 override，22 秒完成）并同步安装版资源目录。",
    en: "Third targeted correction pass: merged 96 real-deviation words from IPA proofreading (23), mid-PER triage (62) and dual-ASR triage (26); asyncio generated 845 candidates (8 Edge German voices plus targeted spelling variants) and 4-process phoneme PER plus 4-process dual ASR screened them in ~8 minutes. Installed 39 more overrides (107 total; Goethe, Charakter, Onkel, Zoo, Stewardess, Pädagoge, Paradies, krächzen, etc.). Of the remaining 57 words, 46 still miss the phoneme gate (mostly French nasals, ɐ̯ representation or ultra-short words) and 11 pass phonemes but are consistently misread by both ASRs, so they stay on baseline to avoid regressions; rebuilt the release voice pack with 4-process parallel resampling (11,671 @5 WAVs + 107 overrides in 22 s) and synced the installed-app resource directory.",
    de: "Dritte gezielte Korrekturrunde: 96 echte Abweichungen aus IPA-Prüfung (23), Mittel-PER-Triage (62) und Doppel-ASR-Triage (26) zusammengeführt; asyncio erzeugte 845 Kandidaten (8 Edge-Deutsch-Stimmen plus gezielte Schreibvarianten), 4 Prozesse Phonem-PER und 4 Prozesse Doppel-ASR filterten sie in ~8 Minuten. 39 weitere Overrides installiert (insgesamt 107; u. a. Goethe, Charakter, Onkel, Zoo, Stewardess, Pädagoge, Paradies, krächzen). Von den verbleibenden 57 Wörtern verfehlen 46 weiterhin das Phonem-Gate (meist französische Nasale, ɐ̯-Darstellung oder sehr kurze Wörter) und 11 bestehen phonemseitig, werden aber von beiden ASRs konsistent falsch gelesen — sie bleiben zur Vermeidung von Regressionen auf Baseline; das Release-Sprachpaket wurde mit 4-prozessigem Parallel-Resampling neu gebaut (11.671 @5-WAVs + 107 Overrides in 22 s) und das Ressourcenverzeichnis der Installationsversion synchronisiert.",
  },
  {
    date: "2026-12-30",
    kind: "fix",
    zh: "对三路遗留疑点做根因甄别：逐词核对 88 个高 PER 词（对照 Wiktionary/Wikipedia 标准德语 IPA）确认词库音标 0 处错误，其中 54 词为音素分词器失真、23 词为真实音频误读、11 词待定；甄别 955 个中等 PER 词仅 62 词为真偏差（其余为音系变体/短音频噪声/分词器失真）；分类 1,059 条双 ASR 遗留疑点仅 26 词真错读（其余 893 噪声、123 同音/拼写）。据 1,362 个双 ASR PASS 词标定，将音素分词器中非成音节 r 音色 ɐ̯ 由 ɐ 改为 R（平均 PER 0.299→0.212），消除系统性假阳性；按修正后口径重跑全库审查，PER 均值降至 0.209、中位 0.182、PER≥0.50 由 1,098 降至 1,026、PER≥0.75 由 134 降至 131。",
    en: "Root-cause triage of three residual queues: proofreading all 88 high-PER words against Wiktionary/Wikipedia standard German IPA found 0 dictionary IPA errors (54 tokenizer artifacts, 23 real audio misreadings, 11 uncertain); of 955 mid-PER words only 62 are real deviations; of 1,059 legacy dual-ASR flags only 26 are true misreadings (893 ASR noise, 123 homophones/spelling). Calibrated on 1,362 dual-ASR PASS words, the phoneme tokenizer now maps the non-syllabic r-coloring ɐ̯ to R instead of ɐ (mean PER 0.299→0.212), removing systematic false positives; the re-audit lowered mean PER to 0.209, median to 0.182, PER≥0.50 from 1,098 to 1,026 and PER≥0.75 from 134 to 131.",
    de: "Ursachenanalyse dreier Restlisten: Die Prüfung aller 88 Hoch-PER-Wörter gegen Wiktionary/Wikipedia-IPA ergab 0 falsche Wörterbucheinträge (54 Tokenisierungsartefakte, 23 echte Audiofehllesungen, 11 unklar); von 955 mittleren PER-Wörtern sind nur 62 echte Abweichungen, von 1.059 Dual-ASR-Meldungen nur 26 echte Fehllesungen (893 Rauschen, 123 Homophone/Schreibweise). Kalibriert auf 1.362 Dual-ASR-PASS-Wörter bildet der Phonem-Tokenizer den nichtsilbischen r-Klang ɐ̯ nun R statt ɐ ab (Mittel-PER 0,299→0,212), wodurch systematische Fehlpositive entfallen; die Nachprüfung senkte den Mittel-PER auf 0,209, den Median auf 0,182, PER≥0,50 von 1.098 auf 1.026 und PER≥0,75 von 134 auf 131.",
  },
  {
    date: "2026-12-30",
    kind: "fix",
    zh: "按全库 IPA 审查结果开展第二轮定向纠音：对 134 个 PER≥0.75 中尚未覆盖的 126 词及 19 个含 /ʒ/ 中高 PER 词（去重 137 词），用 asyncio 协程并发（Semaphore 6 × 8 种 Edge 德语神经语音 + 拼写替身）生成 1,195 个候选，再由 4 进程音素 PER + 4 进程 Kroko DE / Whisper(de) 双 ASR 分片筛选（约 10 分钟）。新安装 40 条 override，累计 68 条；全库高 PER 词已有 46 条被纠正（Prix、Bonbon、Deutsche、Chance、Jazzfan、Orange 等），剩余 88 词主要为词库 IPA 本身与标准读音不符（法语鼻音、弱读单音节过长）或音素达标但双 ASR 一致错读，保留基线并列入音标校对队列。",
    en: "Second targeted correction pass driven by the full-corpus IPA audit: for 126 of the 134 PER≥0.75 words without overrides plus 19 medium/high-PER /ʒ/ words (137 unique), asyncio with Semaphore(6) generated 1,195 candidates across 8 Edge German neural voices and spelling variants, then 4-process phoneme PER plus 4-process Kroko DE / Whisper(de) dual ASR selected winners in ~10 minutes. Installed 40 more overrides (68 total), correcting 46 of the 134 high-PER words (Prix, Bonbon, Deutsche, Chance, Jazzfan, Orange, etc.); the remaining 88 are mostly dictionary IPA that disagrees with standard German (French nasals, over-long weak-form monosyllables) or phoneme-matching clips rejected by dual ASR, kept on baseline for IPA proofreading.",
    de: "Zweite gezielte Korrekturrunde auf Basis der Vollkorpus-IPA-Prüfung: Für 126 der 134 Wörter mit PER≥0,75 ohne Override sowie 19 mittel-/hoch-PER-Wörter mit /ʒ/ (137 eindeutig) erzeugte asyncio mit Semaphore(6) 1.195 Kandidaten aus 8 Edge-Deutsch-Stimmen und Schreibvarianten; 4 Prozesse Phonem-PER plus 4 Prozesse Kroko-DE / Whisper(de)-Doppel-ASR wählten in ~10 Minuten die Treffer aus. 40 weitere Overrides installiert (insgesamt 68), damit sind 46 der 134 Hoch-PER-Wörter korrigiert (Prix, Bonbon, Deutsche, Chance, Jazzfan, Orange u. a.); die verbleibenden 88 betreffen meist IPA-Einträge, die von der Standardaussprache abweichen (französische Nasale, zu lange einsilbige Schwachformen), oder phonemgleiche Clips mit Doppel-ASR-Fehllesung — sie bleiben auf Baseline und kommen in die IPA-Korrekturwarteschlange.",
  },
  {
    date: "2026-12-30",
    kind: "opt",
    zh: "完成全库 11,671 词 IPA 音素级发音审查（词库 phonetic 覆盖率 100%），并重构审查流水线：按音频时长分桶批处理减少 padding、每 worker 独占分片 CSV 并以 .part 原子替换落盘、断点续跑与降并发恢复、2 线程预读 WAV 与推理重叠、torch.inference_mode() 推理，消除多进程写同一文件的锁冲突，稳态吞吐由约 7 词/秒提升至约 10 词/秒（+43%）。全库统计：PER 均值 0.220、中位 0.200、p90 0.444、p99 0.750；PER≥0.50 共 1,098 词、PER≥0.75 共 134 词、首辅音疑似缺失 900 词。",
    en: "Completed the full 11,671-word IPA phoneme-level pronunciation audit (100% phonetic coverage) and restructured the audit pipeline: duration-bucketed batching to cut padding, per-worker shard CSVs with atomic .part replacement, resume and automatic concurrency fallback, 2-thread WAV prefetch overlapping inference, and torch.inference_mode(), eliminating write-lock contention on a shared CSV and raising steady-state throughput from ~7 to ~10 words/s (+43%). Corpus results: mean PER 0.220, median 0.200, p90 0.444, p99 0.750; 1,098 words with PER≥0.50, 134 with PER≥0.75, and 900 suspected dropped initial consonants.",
    de: "Vollständige IPA-Phonemprüfung über alle 11.671 Wörter abgeschlossen (100 % phonetic-Abdeckung) und die Prüfpipeline umgebaut: Batching nach Audiolänge zur Reduktion von Padding, pro Worker eine eigene Shard-CSV mit atomarem .part-Ersatz, Resume und automatische Herabsetzung der Parallelität, 2-Thread-WAV-Vorlesen parallel zur Inferenz sowie torch.inference_mode(); Schreibkonflikte auf einer gemeinsamen CSV sind ausgeschlossen, der Durchsatz stieg von ca. 7 auf ca. 10 Wörter/s (+43 %). Gesamtergebnis: PER-Mittel 0,220, Median 0,200, p90 0,444, p99 0,750; 1.098 Wörter mit PER≥0,50, 134 mit PER≥0,75 und 900 vermutete Anlautverluste.",
  },
  {
    date: "2026-12-29",
    kind: "fix",
    zh: "德语发音纠正新增单音频覆盖层（voices/override/de/<key>.wav，合成前优先于 @5 缓存）：对 PER≥0.75 的 29 词及全库 62 个含 /ʒ/ 词做拼写替身与多语音检索，用 Edge TTS 神经网络语音（de-DE-KatjaNeural / ConradNeural、de-AT-JonasNeural、de-CH-JanNeural / LeniNeural）生成候选，经音素级 PER 与 Kroko DE + Whisper(de) 双 ASR 双重筛选，最终安装 28 条覆盖（Etage、Regime、Garage、Filmregisseur、Reportage 等 /ʒ/ 与 Show、Schuh、Chor、CD 等高偏差词），其中 6 条因双 ASR 一致错读被剔除；build_voice_pack.py 同步纳入 override 目录，发布包可随带纠正音频。",
    en: "Added single-clip pronunciation overrides (voices/override/de/<key>.wav, served before the @5 cache): tested spelling variants and multiple neural voices for the 29 words with PER≥0.75 and all 62 /ʒ/ words in the vocabulary. Edge TTS voices (de-DE-KatjaNeural / ConradNeural, de-AT-JonasNeural, de-CH-JanNeural / LeniNeural) were screened by phoneme-level PER plus Kroko DE and Whisper(de) dual ASR, installing 28 verified overrides (including /ʒ/ cases Etage, Regime, Garage, Filmregisseur and high-deviation words Show, Schuh, Chor, CD) while rejecting 6 dual-ASR mismatches. build_voice_pack.py now packages the override directory so releases ship the corrections.",
    de: "Einzelclip-Aussprache-Overrides ergänzt (voices/override/de/<key>.wav, vor dem @5-Cache wirksam): Für die 29 Wörter mit PER≥0,75 sowie alle 62 Wörter mit /ʒ/ wurden Schreibvarianten und mehrere neuronale Stimmen geprüft. Edge-TTS-Stimmen (de-DE-KatjaNeural / ConradNeural, de-AT-JonasNeural, de-CH-JanNeural / LeniNeural) wurden per phonemebasiertem PER und Kroko-DE + Whisper(de) Doppel-ASR gefiltert; 28 verifizierte Overrides wurden installiert (u. a. /ʒ/-Fälle Etage, Regime, Garage, Filmregisseur sowie Show, Schuh, Chor, CD), 6 Doppel-ASR-Fehllesungen verworfen. build_voice_pack.py packt nun das override-Verzeichnis mit, sodass Release-Pakete die Korrekturen enthalten.",
  },
  {
    date: "2026-12-29",
    kind: "fix",
    zh: "新增基于词库 IPA 音标的音素级发音质检（wav2vec2-xlsr-53-espeak-cv-ft 音素识别 vs phonetic 音标，覆盖全库 98.5% 词条），弥补此前词级 ASR 无法发现「读成英语却仍被识别为原词」与吞音的盲区；按音素错误率定向校正 Ski→[ʃiː]（PER 1.00→0.00）、Sandwich→[ˈzɛntvɪt͡ʃ]（0.29→0.14）、Taxifahrer 词首 /t/ 爆破能量提升约 8 倍，映射表扩至 47 条；Supertonic 难以发出的 /ʒ/（如 Etage [eˈtaːʒə]、Regie）保留基线并建议单音频覆盖。",
    en: "Added phoneme-level IPA pronunciation QA (wav2vec2-xlsr-53-espeak-cv-ft vs the vocabulary's phonetic IPA, covering 98.5% of words), closing the blind spot where word-level ASR still recognizes an English-reading word and misses dropped onsets. IPA-guided fixes corrected Ski to [ʃiː] (PER 1.00→0.00), Sandwich to [ˈzɛntvɪt͡ʃ] (0.29→0.14), and raised Taxifahrer's initial /t/ burst energy ~8×; the mapping table now has 47 entries. Phonemes Supertonic cannot produce such as /ʒ/ (Etage, Regie) stay on baseline pending single-clip overrides.",
    de: "Phonemebasierte IPA-Ausspracheprüfung ergänzt (wav2vec2-xlsr-53-espeak-cv-ft gegen das phonetic-IPA des Wortschatzes, 98,5 % Abdeckung): schließt die Lücke, in der wortbasierte ASR englisch gelesene Wörter trotzdem korrekt erkennt und Anlautverluste übersieht. IPA-geführte Korrekturen: Ski → [ʃiː] (PER 1,00→0,00), Sandwich → [ˈzɛntvɪt͡ʃ] (0,29→0,14), Anlaut-/t/-Impuls bei Taxifahrer ca. 8× verstärkt; Zuordnungstabelle nun 47 Einträge. Von Supertonic nicht darstellbare Phoneme wie /ʒ/ (Etage, Regie) bleiben bis zu Einzel-Audio-Overrides auf Baseline.",
  },
  {
    date: "2026-12-29",
    kind: "fix",
    zh: "德语发音自动质检与定向纠音：用 Kroko DE 与 Whisper(base, de) 两套离线 ASR 对全库 11,671 个 @5 音频做双盲回读比对，筛出英语/混合拼读及 é 等字符映射错乱；在德语合成文本前端加入 44 条经双 ASR 验证的逐词发音映射与拉丁重音字符折叠，仅定向重渲染 48 个受影响词，全库 11,671 音频仍 100% 一一对应。复检后双 ASR 一致错读由 54 降至 37（剩余均为德语短词同音/词尾清化歧义），通过数由 10,570 升至 10,599，音色 6（sid=5）与全库基线保持不变。",
    en: "Automated German pronunciation audit and targeted fixes: dual offline ASR (Kroko DE + Whisper base de) read back all 11,671 @5 clips to isolate English/mixed readings and broken accented characters such as é. Added 44 ASR-verified per-word synthesis-text mappings plus Latin accent folding to the German text front-end, re-rendering only the 48 affected clips while keeping all 11,671 WAVs in exact 1:1 correspondence. Re-audit reduced confirmed dual-ASR mismatches from 54 to 37 (remaining ones are German short-word homophones/final devoicing) and raised passes from 10,570 to 10,599, with Voice 6 (sid=5) unchanged.",
    de: "Automatische deutsche Ausspracheprüfung und gezielte Korrekturen: Zwei unabhängige Offline-ASR-Modelle (Kroko DE + Whisper base de) lesen alle 11.671 @5-Clips zurück, um englische/gemischte Aussprachen und fehlerhaft abgebildete Akzentzeichen wie é zu finden. Der deutschen Textvorstufe wurden 44 per Dual-ASR verifizierte Wort-zu-Aussprache-Zuordnungen sowie Latin-Akzentfaltung hinzugefügt; nur die 48 betroffenen Clips wurden neu gerendert, alle 11.671 WAVs bleiben exakt 1:1 zugeordnet. Die Nachprüfung senkte bestätigte Doppel-ASR-Abweichungen von 54 auf 37 (Rest sind deutsche Kurzwort-Homophone bzw. Auslautverhärtung) und erhöhte die Treffer von 10.570 auf 10.599, Stimme 6 (sid=5) unverändert.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "按默认音色 6（内部 sid=5）完成德语音频缓存清理与打包参数校正：删除 490 个已不在词库的孤儿音频与 6 个同词多哈希旧文件（共 496 个、约 60.6 MiB），保留的 11,671 个 @5 WAV 与当前词面 FNV 哈希 100% 一致、零缺失；build_voice_pack.py 的 SID_TO 由 0 改为 5，后续发布包直接保留 @5 命名，无需重新合成语音。",
    en: "Cleaned German audio caches and corrected the voice-pack parameters for default Voice 6 (internal sid=5): removed 490 orphan WAVs no longer in the vocabulary plus 6 stale same-key hash variants (496 files, ~60.6 MiB). The remaining 11,671 @5 WAVs match the current word-text FNV hashes 100% with zero gaps; build_voice_pack.py now sets SID_TO=5 so future release packs keep @5 naming with no TTS re-rendering.",
    de: "Deutsche Audio-Caches bereinigt und Pack-Parameter für Standardstimme 6 (intern sid=5) korrigiert: 490 verwaiste WAV-Dateien nicht mehr vorhandener Wörter sowie 6 veraltete Hash-Varianten gleicher Keys entfernt (496 Dateien, ca. 60,6 MiB). Die verbleibenden 11.671 @5-WAVs stimmen zu 100 % mit den aktuellen FNV-Hashes der Wortformen überein, keine Lücken; build_voice_pack.py setzt nun SID_TO=5, künftige Release-Pakete behalten @5 ohne neues TTS-Rendering.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "统一德语 Supertonic 默认音色为设置页「音色 6」（界面从 1 编号，对应内部 sid=5）：前端 getSupertonicSid / 德语默认 sid 与后端渲染命令默认 sid 均由 0 改为 5，与现有全库预渲染一致。全库发音审计：合并词库 11,671 词 100% 命中 @5 预渲染（12,161 个 key、12,167 个 44.1kHz WAV，约 1.50 GiB），含 490 个孤儿 key 与 6 个同词多哈希冗余；发布语音包目前把 @5 重命名为 @0（10,046 个 16kHz WAV），下次重打包将改为保留 @5 并补齐新增词，无需重新合成语音。",
    en: "Unified the default German Supertonic voice to \"Voice 6\" in Settings (the UI numbers voices from 1, which maps to internal sid=5): front-end getSupertonicSid/German default sid and back-end render command defaults all changed from 0 to 5, matching the existing full pre-render library. Full audio audit: all 11,671 merged-vocabulary words are covered by @5 pre-renders (12,161 keys, 12,167 44.1kHz WAVs, ~1.50 GiB), including 490 orphan keys and 6 duplicate-hash files. The release voice pack currently renames @5 to @0 (10,046 16kHz WAVs); the next repack will keep @5 and add newly imported words, with no TTS re-rendering needed.",
    de: "Standardstimme für deutsches Supertonic auf „Stimme 6“ in den Einstellungen vereinheitlicht (die Oberfläche nummeriert ab 1, entsprechend intern sid=5): Frontend getSupertonicSid/Standard-sid und Backend-Renderstandard wurden von 0 auf 5 geändert und stimmen damit mit der vollständigen Vorabrendering-Bibliothek überein. Vollständige Audio-Prüfung: Alle 11.671 Wörter der zusammengeführten Wortbasis sind durch @5-Vorabrenders abgedeckt (12.161 Keys, 12.167 44,1-kHz-WAVs, ca. 1,50 GiB), davon 490 verwaiste Keys und 6 doppelte Hash-Dateien. Das Release-Stimmenpaket benennt @5 derzeit in @0 um (10.046 16-kHz-WAVs); beim nächsten Packen wird @5 beibehalten und um neue Wörter ergänzt, ohne die Stimmen neu zu rendern.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "分级考试推荐完成时间由 30 分钟统一调整为 20 分钟：后端 get_placement_exam_config、前端倒计时与选级页/副标题/项目介绍三语文案同步更新，归零仍自动交卷评分。",
    en: "Shortened the Placement Exam recommended completion time from 30 to 20 minutes: backend get_placement_exam_config, the front-end countdown, and all level-page/subtitle/feature-catalog copy in three languages are aligned; timeout still auto-submits for scoring.",
    de: "Empfohlene Bearbeitungszeit des Einstufungstests von 30 auf 20 Minuten verkürzt: Backend get_placement_exam_config, Frontend-Countdown sowie Niveau-, Untertitel- und Funktionsbeschreibungen in drei Sprachen wurden angepasst; bei Ablauf wird weiterhin automatisch abgegeben und bewertet.",
  },
  {
    date: "2026-12-29",
    kind: "fix",
    zh: "修复考试记录及全站时间显示偏差：SQLite CURRENT_TIMESTAMP / datetime('now') 存 UTC（北京时间比显示值快 8 小时），此前界面直接展示原始字符串导致分级考试记录等时间不准。新增本地时区格式化工具，统一转换分级考试记录、个人测试历史、导入历史、排行榜日期、时间胶囊与回收站删除时间；数据库 UTC 口径不变，旧记录自动按本地时间正确显示。",
    en: "Fixed UTC time display across the app (including Placement Exam records): SQLite CURRENT_TIMESTAMP / datetime('now') stores UTC, so raw strings appeared 8 hours behind in UTC+8 regions. Added a local-timezone formatter applied to exam history, test history, import history, leaderboard dates, capsules and recycle-bin deletion times; the database keeps its UTC convention and existing records now display correctly.",
    de: "Zeitanzeige in der gesamten App korrigiert (inkl. Einstufungstest-Verlauf): SQLite CURRENT_TIMESTAMP / datetime('now') speichert UTC, sodass rohe Zeitstrings in UTC+8 um 8 Stunden nach hinten verschoben wirkten. Ein Lokalzeit-Formatter wird nun für Prüfungsverlauf, Testverlauf, Importverlauf, Bestenlistendaten, Zeitkapseln und Papierkorb-Löschzeiten verwendet; die Datenbank bleibt bei UTC, bestehende Einträge werden korrekt angezeigt.",
  },
  {
    date: "2026-12-29",
    kind: "new",
    zh: "首页菜单新增「分级考试」：可选 A1/A2/B1/B2/C1 五级，按模块字段识别等级并从对应词库随机组 5 大题共 75 题（阴阳识别 10×1、复数识别 5×1、词义测试 18×1、听力 17×1、听写 25×2），全卷 75 词互不重复、满分 100 分；30 分钟推荐倒计时，归零自动交卷；低于 80 不合格、80–94 通过、95–100 优秀；交卷后生成独立考试记录，原题全部题解与错题专项题解均可一键复制，错题按「功能+模式」写入对应错题本，不污染正式测试榜与已测试练习口径；选级、答题、结算界面均常驻「返回首页菜单」按钮（作答中返回需确认）；考试记录卡片以胶囊显示等级、考试用时与本地交卷时间。",
    en: "Added Placement Exam to the home menu: choose A1/A2/B1/B2/C1 and get a randomized 75-question, 100-point paper drawn from that CEFR level's modules (Gender 10×1, Plural 5×1, Vocabulary 18×1, Listening 17×1, Dictation 25×2) with no repeated words across all five sections. A 30-minute recommended countdown auto-submits at zero; scoring is Fail below 80, Pass 80–94, Excellent 95–100. Each attempt creates its own exam record with one-click copy for the full answer key and a wrong-answers-only key; mistakes go into the matching feature/mode mistake book without affecting the regular test leaderboard or tested scope. A \"Back to Home Menu\" button is always available on the level, exam and result screens (with confirmation while an exam is in progress); exam history cards show pills for grade, time spent and local submission time.",
    de: "„Einstufungstest“ im Startmenü hinzugefügt: Niveau A1/A2/B1/B2/C1 wählen, daraus wird eine zufällige Prüfung mit 5 Teilen und 75 verschiedenen Wörtern zusammengestellt (Genus 10×1, Plural 5×1, Wortschatz 18×1, Hörverstehen 17×1, Diktat 25×2, maximal 100 Punkte). Ein 30-Minuten-Countdown reicht bei Ablauf automatisch ab; unter 80 nicht bestanden, 80–94 bestanden, ab 95 sehr gut. Jede Prüfung erzeugt einen eigenen Eintrag mit Ein-Klick-Kopieren aller Lösungen sowie einer Fehlerliste; Fehler werden ins passende Fehlerheft (Funktion + Modus) übernommen, ohne Bestenliste oder „bereits getestet“ zu verändern. Auf Niveau-, Prüfungs- und Ergebnisbildschirm ist stets „Zurück zum Startmenü“ verfügbar (während einer laufenden Prüfung mit Rückfrage); Prüfungsverlaufskarten zeigen Status, Bearbeitungszeit und lokale Abgabezeit als Pills.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "管理员账户体系优化：废弃旧账号（german666、deutsch777），保留 delta666 并新增 4 个永久管理员；另新增 5 个临时管理员账号，具备项目全部功能，但独立受累计使用时长限制，到时后无法继续登录使用。使用时长提示同步适配临时管理员。",
    en: "Updated the administrator account system: retired the old accounts (german666, deutsch777), kept delta666 and added 4 permanent administrators, plus 5 temporary administrator accounts with full project features and an individual usage-time cap. Usage countdown and time-limit handling now also apply to temporary administrators.",
    de: "Administrator-Kontensystem aktualisiert: Alte Konten (german666, deutsch777) wurden entfernt, delta666 bleibt erhalten und 4 weitere dauerhafte Administratoren wurden hinzugefügt. Zusätzlich gibt es 5 temporäre Administratorkonten mit allen Funktionen, jedoch mit eigener Nutzungszeitbegrenzung. Countdown und Zeitlimit greifen nun auch für temporäre Administratoren.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "单词卡片新增唯一「级别」标签（A1/A2/B1/B2/C1），按模块字段自动派生并用五级专属配色显示；词库地图 UI 优化：按 A1→A2→B1→B2→C1 五级分区，每级内模块按序列数字递增有序排列，模块名统一为 A1-3 / B1-W1 / C1-9 风格，采用双栏模块卡片点阵展示。",
    en: "Added a unique CEFR level badge (A1/A2/B1/B2/C1) to word cards, derived from the module field with a five-level color scheme. Redesigned the Word Map: grouped into A1→A2→B1→B2→C1 sections with modules ordered by ascending sequence number, unified module labels (e.g. A1-3 / B1-W1 / C1-9) and a two-column module card dot grid.",
    de: "Wortkarten erhalten ein eindeutiges Niveau-Abzeichen (A1/A2/B1/B2/C1), automatisch aus dem Modulfeld abgeleitet und mit fünf eigenen Farben dargestellt. Die Wortkarte wurde neu gestaltet: gegliedert in A1→A2→B1→B2→C1-Bereiche, Module innerhalb jeder Stufe nach aufsteigender Nummer sortiert, einheitliche Modulnamen (A1-3 / B1-W1 / C1-9) und eine zweispaltige Modul-Punktrasteransicht.",
  },
  {
    date: "2026-12-29",
    kind: "opt",
    zh: "原 b12-wordsadded-1～9 模块按歌德官方 B1 词表（3,099 词）拆分为 B1 与 B2：规范化词形命中 B1 的归入 b1-wordsadded-1..N，其余归入 b2-wordsadded-1..M；四张词表共 1,760 条记录已同步更新 base.db 与 overlay.db，模块序号各自连续递增并均匀分组。前端模块标签同步适配，拆分后的追加词模块显示为 B1-W1 / B2-W1 等，并归入 B1 / B2 分组排在 lesson 序列之后。",
    en: "Split the former b12-wordsadded-1..9 modules into B1 and B2 using the official Goethe B1 word list (3,099 entries): normalized word forms matching B1 moved to b1-wordsadded-1..N, all others to b2-wordsadded-1..M. All 1,760 rows across the four tables were updated in both base.db and overlay.db with consecutive, balanced module numbering. Front-end module labels were adapted: added-word modules display as B1-W1 / B2-W1 etc., grouped under B1 / B2 after the lesson modules.",
    de: "Die früheren Module b12-wordsadded-1..9 wurden anhand der offiziellen Goethe-B1-Wortliste (3.099 Einträge) in B1 und B2 aufgeteilt: Normalisierte Wortformen mit B1-Treffer kamen nach b1-wordsadded-1..N, alle übrigen nach b2-wordsadded-1..M. Alle 1.760 Einträge in den vier Worttabellen wurden sowohl in base.db als auch in overlay.db aktualisiert, mit fortlaufender, gleichmäßiger Modulnummerierung. Die Frontend-Modulbeschriftung wurde angepasst: Zusatzwort-Module erscheinen als B1-W1 / B2-W1 usw. in den Gruppen B1 / B2 nach den Lektionsmodulen.",
  },
  {
    date: "2026-12-29",
    kind: "new",
    zh: "听力、听写、闪卡三模式同步新增「每组词数」选项：可在选范围界面选择 10 / 20 / 30 个词一组（默认 30，自动记忆上次选择）；每完成一组后，结算页自动生成该组全部德语单词的 1. 2. 3. 编号清单，并支持一键粘贴复制。",
    en: "Added a \"Words per round\" selector (10 / 20 / 30, default 30, remembered across sessions) to the scope picker shared by Listening, Dictation and Flashcards. After completing a round, the summary now shows all German words from that round numbered 1. 2. 3. ... with one-click copy.",
    de: "Für Hören, Diktat und Karteikarten gemeinsam ist nun im Bereichsauswahl-Dialog „Wörter pro Runde“ wählbar (10 / 20 / 30, Standard 30, letzte Auswahl wird gespeichert). Nach jeder abgeschlossenen Runde zeigt die Zusammenfassung alle deutschen Wörter dieser Runde durchnummeriert (1. 2. 3. …) mit Ein-Klick-Kopieren.",
  },
  {
    date: "2026-12-29",
    kind: "fix",
    zh: "修复「选择场景后底部本范围共 0 词」的底层错误：后端 get_word_count 在 source=db 且带场景过滤时漏写视图别名 w，导致 SQL 报 no such column: w.id；选范围组件静默吞掉异常并停留在 0/0，与上方场景卡片（如基数词 131 词）矛盾。现已补齐别名并同步修复听写/听力/闪卡、学习、测试与导出四处选范围界面：未勾选模块/场景时改为明确提示先选择，计数失败显示错误并清零旧值，重置进度按当前范围刷新总数；另补场景卡片数与底部总数一致性的回归测试。",
    en: "Fixed the root cause of \"0 words in scope\" after selecting a scene: backend get_word_count omitted the view alias w when source=db had a scene filter, causing SQL error no such column: w.id; the scope picker silently swallowed the error and stayed at 0/0, contradicting scene cards (e.g. Cardinal Numbers 131). The alias is now added, and all four scope pickers (dictation/listening/flashcards, learning, test setup, export) were aligned: unselected scopes show an explicit selection prompt, failed count queries surface an error and clear stale values, and progress resets refresh the active scope total. Added a regression test asserting scene card counts match the scope total.",
    de: "Ursache für „0 Wörter im Bereich“ nach der Szenenauswahl behoben: Backend get_word_count ließ bei source=db mit Szenenfilter den View-Alias w aus, was zu no such column: w.id führte; die Bereichsauswahl verschluckte den Fehler still und blieb bei 0/0 im Widerspruch zu den Szenenkarten (z. B. Grundzahlen 131). Der Alias wurde ergänzt und alle vier Bereichsauswahlen (Diktat/Hören/Karten, Lernen, Testkonfiguration, Export) vereinheitlicht: ohne Auswahl erscheint ein klarer Hinweis, fehlgeschlagene Zählabfragen melden einen Fehler und verwerfen veraltete Werte, Fortschritts-Reset aktualisiert die Gesamtzahl des aktiven Bereichs. Zusätzlich wurde ein Regressionstest für die Übereinstimmung von Szenenkarte und Bereichsanzahl ergänzt.",
  },
  {
    date: "2026-12-28",
    kind: "opt",
    zh: "分类体系升级至 v9：为 c1-word 16 组共 2,117 个新词（名词 766、动词 764、形容词 494、特殊词 93）完成场景归类并写入精确规则；新增 8 个 C1 专属子场景（诉讼审判与犯罪惩治、军事编制与武器装备、宗教仪式与人生礼仪、疾病诊疗与药物预防、数学与基础科学学科、拍卖交易与珠宝珍品、船舶海事与航运、岩石矿物与荒野地貌），子场景总数增至 134；同时从既有词释义挖掘 2,235 条高精度语义关键词，既有词归类保持不变。",
    en: "Upgraded the scene taxonomy to v9: assigned scenes and exact-word rules for all 2,117 new words in the 16 c1-word modules (766 nouns, 764 verbs, 494 adjectives, 93 special words). Added 8 C1-specific sub-scenes (Litigation & Criminal Punishment, Military Forces & Weaponry, Religious Rites & Life Ceremonies, Clinical Diseases & Prevention, Mathematics & Fundamental Sciences, Auctions & Valuables, Ships & Maritime, Rocks & Wilderness), bringing the total to 134, plus 2,235 mined high-precision semantic keywords; existing word classifications remain unchanged.",
    de: "Szenen-Taxonomie auf v9 aktualisiert: Für alle 2.117 neuen Wörter der 16 c1-word-Module (766 Substantive, 764 Verben, 494 Adjektive, 93 Sonderwörter) wurden Szenen und Präzisionsregeln hinterlegt. Acht neue C1-Teilszenen ergänzt (Gerichtsverfahren & Strafverfolgung, Militär & Waffen, Religiöse Riten & Lebenszeremonien, Krankheitsdiagnose & Vorbeugung, Mathematik & Grundlagenwissenschaften, Auktionen & Wertgegenstände, Schiffe & Seefahrt, Gesteine & Wildnis) — insgesamt nun 134 — sowie 2.235 aus bestehenden Bedeutungen abgeleitete Präzisions-Schlüsselwörter; bestehende Zuordnungen bleiben unverändert.",
  },
  {
    date: "2026-12-28",
    kind: "opt",
    zh: "分类体系升级至 v9：为 c1-word 16 组共 2,117 个新词（名词 766、动词 764、形容词 494、特殊词 93）完成场景归类并写入精确规则；新增 8 个 C1 专属子场景（诉讼审判与犯罪惩治、军事编制与武器装备、宗教仪式与人生礼仪、疾病诊疗与药物预防、数学与基础科学学科、拍卖交易与珠宝珍品、船舶海事与航运、岩石矿物与荒野地貌），子场景总数增至 134；同时从既有词释义挖掘 2,235 条高精度语义关键词，既有词归类保持不变。",
    en: "Upgraded the scene taxonomy to v9: assigned scenes and exact-word rules for all 2,117 new words in the 16 c1-word modules (766 nouns, 764 verbs, 494 adjectives, 93 special words). Added 8 C1-specific sub-scenes (Litigation & Criminal Punishment, Military Forces & Weaponry, Religious Rites & Life Ceremonies, Clinical Diseases & Prevention, Mathematics & Fundamental Sciences, Auctions & Valuables, Ships & Maritime, Rocks & Wilderness), bringing the total to 134, plus 2,235 mined high-precision semantic keywords; existing word classifications remain unchanged.",
    de: "Szenen-Taxonomie auf v9 aktualisiert: Für alle 2.117 neuen Wörter der 16 c1-word-Module (766 Substantive, 764 Verben, 494 Adjektive, 93 Sonderwörter) wurden Szenen und Präzisionsregeln hinterlegt. Acht neue C1-Teilszenen ergänzt (Gerichtsverfahren & Strafverfolgung, Militär & Waffen, Religiöse Riten & Lebenszeremonien, Krankheitsdiagnose & Vorbeugung, Mathematik & Grundlagenwissenschaften, Auktionen & Wertgegenstände, Schiffe & Seefahrt, Gesteine & Wildnis) — insgesamt nun 134 — sowie 2.235 aus bestehenden Bedeutungen abgeleitete Präzisions-Schlüsselwörter; bestehende Zuordnungen bleiben unverändert.",
  },
  {
    date: "2026-12-28",
    kind: "opt",
    zh: "调整数据导入逻辑：JSON 批量导入单词时默认不再立即做语义场景匹配，只写入词表、不写场景关系，也不会因场景未命中而整批回滚；导入命令保留可选 autoMatch 参数（默认关），显式开启时仍按旧口径校验并一次性报告全部未匹配词。后续可在单词管理中手动指定场景或按需重新匹配。",
    en: "Changed JSON import behavior: batch word imports no longer run semantic scene matching by default — words are written to the vocabulary tables without scene relations and are never rolled back for unmatched scenes. The import command keeps an optional autoMatch flag (off by default); when explicitly enabled, the previous all-or-nothing validation and full unmatched-word report still apply. Scenes can be assigned later in Word Management or matched on demand.",
    de: "Importverhalten angepasst: Beim JSON-Stapelimport wird standardmäßig keine sofortige semantische Szenenzuordnung mehr ausgeführt — Wörter werden ohne Szenenbeziehungen in die Worttabellen geschrieben und nicht wegen fehlender Szenen zurückgerollt. Der Importbefehl behält den optionalen Parameter autoMatch (standardmäßig aus); bei expliziter Aktivierung gelten weiterhin die bisherige Alles-oder-Nichts-Prüfung und der vollständige Bericht nicht zugeordneter Wörter. Szenen lassen sich später in der Wortverwaltung manuell zuweisen oder bei Bedarf neu abgleichen.",
  },
  {
    date: "2026-12-27",
    kind: "opt",
    zh: "分类体系升级至 v8：为 57 个新增名词补齐精确场景规则（按语义归入现有 126 个子场景），并启用 126 个子场景的 921 条低权重语义关键词层（1 分，受 100 分精确词门控隔离，不影响既有词归类）；此后未收录新词可凭中英释义自动泛化匹配，不恢复「其他词」兜底。",
    en: "Upgraded the scene taxonomy to v8: added exact scene rules for 57 new nouns across the existing 126 sub-scenes and enabled a 921-entry low-weight semantic keyword layer (1 point, gated by 100-point exact rules so existing words are unaffected). Newly imported words can now be classified from their Chinese/English meanings without reinstating a catch-all scene.",
    de: "Szenen-Taxonomie auf v8 aktualisiert: Präzisionsregeln für 57 neue Substantive in den bestehenden 126 Teilszenen ergänzt und eine semantische Schlüsselwortschicht mit 921 Einträgen aktiviert (1 Punkt, von 100-Punkt-Exaktregeln abgeschirmt, sodass bestehende Wörter unverändert bleiben). Neue Wörter lassen sich nun anhand ihrer chinesischen/englischen Bedeutungen automatisch zuordnen, ohne eine Auffangszene wieder einzuführen.",
  },
  {
    date: "2026-12-27",
    kind: "new",
    zh: "新增中英双语 README：按先英文后中文的顺序介绍全部功能、当前词库规模（9,565 条 / 9,507 个不同拼写，A1–B2 65 模块、40 主类 / 126 子场景）以及 Windows/macOS 一键安装包的下载与登录使用方式。",
    en: "Added a bilingual README (English first, Chinese second) covering all features, the current vocabulary scope (9,565 entries / 9,507 distinct spellings, 65 A1–B2 modules, 40 main / 126 sub scenes), and how to download and start using the Windows/macOS one-click installers.",
    de: "Zweisprachige README hinzugefügt (zuerst Englisch, dann Chinesisch): Übersicht über alle Funktionen, den aktuellen Wortschatzumfang (9.565 Einträge / 9.507 verschiedene Schreibweisen, 65 A1–B2-Module, 40 Haupt- / 126 Unter-Szenen) sowie Download und Einstieg für die Windows-/macOS-Ein-Klick-Installer.",
  },
  {
    date: "2026-12-27",
    kind: "new",
    zh: "发布 Windows 与 macOS 一键安装版：安装包内置最新合并词库 base.db 与 10046 个 16kHz 德语预渲染语音（安装后开箱即用），语音文件优先读取用户数据目录、并以前往随包只读资源作为兜底；Windows 版另内置离线语音合成运行库，macOS 版内置预渲染语音，新词可走系统语音。",
    en: "Released one-click installers for Windows and macOS: both bundle the latest merged vocabulary base.db and 10,046 pre-rendered 16kHz German WAV voices (ready to use right after installation). Voice lookup prefers the writable user data directory with the bundled read-only resources as fallback; the Windows installer also includes the offline TTS runtime, while macOS relies on pre-rendered voices plus system speech for new words.",
    de: "Ein-Klick-Installer für Windows und macOS veröffentlicht: Beide enthalten die aktuelle zusammengeführte Wortbasis base.db sowie 10.046 vorab gerenderte deutsche 16-kHz-WAV-Stimmen (direkt nach der Installation einsatzbereit). Stimmen werden bevorzugt aus dem beschreibbaren Benutzerdatenverzeichnis geladen, mit den mitgelieferten schreibgeschützten Ressourcen als Fallback; die Windows-Version enthält zusätzlich die Offline-TTS-Laufzeit, die macOS-Version nutzt vorab gerenderte Stimmen und für neue Wörter die Systemstimme.",
  },
  {
    date: "2026-12-25",
    kind: "fix",
    zh: "修复复数识别功能的取词与计数口径：该功能一律禁用跨表查询，避免形容词/特殊词及无复数名词进入复数题并被误用单数作答；场景卡片词数改为按有复数词形的名词（v_all_plural）统计，与底部本范围词数一致；复数词形解析改为只取分号/逗号前的首个并列词形（如 Strauß 的 die Strauße），同步校正本机并列写法并补回归测试。",
    en: "Fixed word selection and counting for Plural Recognition: cross-table lookup is now disabled for this feature so adjectives, special words and nouns without a plural can no longer leak into questions and be answered with their singular form; scene card counts now use nouns with a plural form (v_all_plural), matching the scope footer; plural parsing takes only the first semicolon/comma-separated alternative (e.g. die Strauße for Strauß), with local data normalized and regression tests added.",
    de: "Korrektur der Wortauswahl und Zählung bei der Pluralerkennung: Für diese Funktion ist die tabellenübergreifende Suche nun dauerhaft deaktiviert, damit Adjektive, Sonderwörter und Substantive ohne Plural nicht mehr als Pluralaufgaben mit der Singularform erscheinen; die Szenenkarten zählen jetzt nur Substantive mit Pluralform (v_all_plural) und stimmen mit der Bereichsanzeige überein; die Pluralanalyse übernimmt nur die erste durch Semikolon/Komma getrennte Variante (z. B. die Strauße für Strauß), lokale Daten wurden bereinigt und Regressionstests ergänzt.",
  },
  {
    date: "2026-12-25",
    kind: "new",
    zh: "听写模式快捷字符条新增字母 é（适用于全部词义功能）：便于输入 Café、Theatercafé 等含 é 的单词，与原有 ä/ö/ü/ß 快捷按钮共用同一输入逻辑。",
    en: "Added the letter é to the Dictation quick-character bar for all features, making words such as Café and Theatercafé easy to type alongside the existing ä/ö/ü/ß buttons.",
    de: "Die Schnellzeichenleiste im Diktat wurde um den Buchstaben é ergänzt (für alle Wortschatzbereiche), sodass Wörter wie Café oder Theatercafé neben ä/ö/ü/ß direkt eingefügt werden können.",
  },
  {
    date: "2026-12-25",
    kind: "fix",
    zh: "审查并澄清自选模块/选择场景卡片词数与底部范围词数口径：卡片显示该模块/子场景总词数，底部原仅显示当前学习块（已学/未学）词数，现改为同时展示「本范围共 X 词，当前「块」Y 词」；学习、测试、听力、听写、闪卡的范围页同步，并同步展示本范围总词数，数据口径本身无偏差。",
    en: "Audited and clarified the wording of module/scene card counts versus the scope summary: cards show total words in a module/sub-scene while the footer previously showed only the active block (learned/unlearned etc.). All scope screens (Learn, Test, Listen, Dictate, Flash) now show both the scope total and the active block count; the underlying counts were already consistent.",
    de: "Prüfung und Präzisierung der Wortzahlen auf Modul-/Szenenkarten gegenüber der Bereichsanzeige: Karten zeigen die Gesamtzahl eines Moduls/Teilszenarios, die Fußzeile zeigte bisher nur die aktuelle Teilmenge (gelernt/ungelernt usw.). Alle Bereichsansichten (Lernen, Test, Hören, Diktat, Lernkarten) zeigen nun sowohl die Gesamtzahl des Bereichs als auch die Anzahl der aktiven Teilmenge; die zugrunde liegenden Zahlen waren bereits konsistent.",
  },
  {
    date: "2026-12-25",
    kind: "fix",
    zh: "修复词表去重审查口径：此前只扫描 overlay 词表，遗漏了底包独有词条（如 verschieden/verschiedenen 中的 verschiedenen）；改为按 base+overlay 合并可见词表重审三类词，补删 10 个形容词变格词（含 verschiedenen→verschieden、lange→lang、kurze→kurz、internationale→international、Guten→gut、achten→achte、vierten→vierte、viele→viel、Interkulturelle→interkulturell、laute→laut）、2 个动词变位词（erzähl、vorstellt）与 6 个名词变格/复数词（Leuten、Regens、Mannes、Öffnungszeiten、Cappuccini、Erdbeer），同样走墓碑路径可还原。",
    en: "Fixed the vocabulary dedupe audit scope: earlier passes only scanned overlay rows and missed base-only entries (such as “verschiedenen” alongside “verschieden”); re-audited all three vocabularies against the merged base+overlay view and removed 10 more inflected adjectives (including verschiedenen→verschieden, lange→lang, kurze→kurz, internationale→international, Guten→gut, achten→achte, vierten→vierte, viele→viel, Interkulturelle→interkulturell, laute→laut), 2 conjugated verbs (erzähl, vorstellt) and 6 declined/plural nouns (Leuten, Regens, Mannes, Öffnungszeiten, Cappuccini, Erdbeer), all restorable via tombstones.",
    de: "Korrektur des Prüfumfangs für die Wortschatz-Bereinigung: Bisher wurden nur Overlay-Zeilen geprüft, sodass reine Basis-Einträge (wie „verschiedenen“ neben „verschieden“) übersehen wurden; nach erneuter Prüfung aller drei Wortschätze auf der zusammengeführten Basis+Overlay-Sicht wurden 10 weitere flektierte Adjektive (u. a. verschiedenen→verschieden, lange→lang, kurze→kurz, internationale→international, Guten→gut, achten→achte, vierten→vierte, viele→viel, Interkulturelle→interkulturell, laute→laut), 2 konjugierte Verben (erzähl, vorstellt) und 6 flektierte/Plural-Substantive (Leuten, Regens, Mannes, Öffnungszeiten, Cappuccini, Erdbeer) über Grabsteine wiederherstellbar entfernt.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "审查动词与名词词表并去重：删除 5 个动词变位/分词词（保留 hoffen、ärgern、enden、mischen）与 36 个名词复数/变格词（保留对应单数原形），均按既有墓碑与整行快照路径可原 id 还原，并同步清理词景关联及各功能答题进度；同形异义、名词化、不同性别与词形歧义项予以保留待复核。",
    en: "Audited and deduplicated the verb and noun vocabularies: removed 5 conjugated/participle verb entries (keeping hoffen, ärgern, enden, mischen) and 36 plural/declined noun entries (keeping their singular base forms), all via the standard tombstone + full-row snapshot path so they remain restorable by original ID, with scene links and progress cleaned up; homographs, nominalized forms, gender-distinct and ambiguous lemma variants were kept for manual review.",
    de: "Verb- und Substantivwortschatz geprüft und bereinigt: 5 konjugierte-/Partizip-Verbeinträge (Grundformen hoffen, ärgern, enden, mischen bleiben) und 36 Plural-/Flektions-Substantiveinträge (Singular-Grundformen bleiben) wurden über den üblichen Grabstein- und Zeilen-Snapshot-Pfad mit Wiederherstellung per Original-ID entfernt, zusammen mit Szenenverknüpfungen und Fortschritt; Homonyme, nominalisierte Formen, geschlechtsspezifische und mehrdeutige Grundformvarianten blieben zur manuellen Prüfung erhalten.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "审查形容词词表并去重：对同时存在原形与变格/比较级形式的 27 个词条只保留原形，删除对应变格词（按应用既有墓碑与整行快照路径，可原 id 还原），同步清理词景关联与相关答题进度；名词化、序数词及已词汇化的独立词条予以保留。",
    en: "Audited and deduplicated the adjective vocabulary: where both a base form and declined/comparison forms existed, kept the base form and removed 27 inflected entries via the app's standard tombstone + full-row snapshot path (restorable by original ID), cleaning up scene links and related progress; nominalized, ordinal and lexicalized independent entries were kept.",
    de: "Adjektivwortschatz geprüft und bereinigt: Wenn Grundform und flektierte-/Komparativformen gleichzeitig vorhanden waren, wurde nur die Grundform behalten und 27 flektierte Einträge über den üblichen Grabstein- und Zeilen-Snapshot-Pfad entfernt (mit Original-ID wiederherstellbar), zusammen mit Szenenverknüpfungen und zugehörigem Fortschritt; nominalisierte, Ordnungszahlen und eigenständige lexikalisierte Einträge blieben erhalten.",
  },
  {
    date: "2026-12-25",
    kind: "new",
    zh: "学习、测试、听力、听写、闪卡五处错题本卡片旁新增「查看错题」小按钮：按当前词义功能与对应模式列出错题单词、词性、音标、释义和最近错答，支持逐词复制、一键复制全部单词与纯词表粘贴（与错题本出题、重置完全同口径）。",
    en: "Added a “View mistakes” button next to all five mistake-book cards (Learn, Test, Listen, Dictate, Flash): lists mistake words with gender, phonetic, meanings and last wrong answer for the current feature and mode; supports copying a single word, copying all words, and pasting a plain word list (same scope as mistake-book practice and reset).",
    de: "Neben allen fünf Fehlerheft-Karten (Lernen, Test, Hören, Diktat, Lernkarten) wurde ein Button „Fehler ansehen“ ergänzt: zeigt Fehlerwörter mit Artikel, IPA, Bedeutungen und letzter Falschantwort für die aktuelle Funktion und den jeweiligen Modus; einzelne Wörter, alle Wörter oder eine reine Wortliste lassen sich kopieren (deckungsgleich mit Fehlerheft-Übung und -Reset).",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "听力、听写、闪卡三种模式每轮默认单词数统一调整为 30 个（听力/听写原为 10 个，闪卡原为 15 个），所有词义功能与范围选择同步生效。",
    en: "Unified the default round size to 30 words across Listen, Dictate and Flashcard modes (previously 10 for Listen/Dictate and 15 for Flashcards), applied to all features and scopes.",
    de: "Die Standard-Rundenlänge für Hören, Diktat und Lernkarten wurde einheitlich auf 30 Wörter erhöht (bisher 10 bei Hören/Diktat bzw. 15 bei Lernkarten) und gilt für alle Bereiche und Auswahlbereiche.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "听写模式提交规则优化：拼写正确时提示「拼写正确」约 1.2 秒后自动进入下一题；拼写错误则停留在当前题，需手动点「下一题」前进；新增「上一题」按钮可回看已作答单词的正确答案（只读，不重复计分或上报错题）。全部词义功能同步生效。",
    en: "Improved Dictation submission: a correct spelling shows “Correct spelling” briefly (~1.2s) then advances automatically, while a wrong spelling stays on the current question until you manually tap “Next”; added a “Previous” button to review the previous word's correct answer (read-only, no duplicate scoring or mistake reporting). Applies to all dictation scopes.",
    de: "Diktat-Auswertung verbessert: Bei richtiger Schreibweise erscheint ca. 1,2 s „Richtig geschrieben“ und es geht automatisch weiter; bei falscher Schreibweise bleibt die aktuelle Aufgabe stehen und wird erst über „Weiter“ verlassen; neuer Button „Zurück“ zeigt die richtige Antwort der vorherigen Aufgabe an (schreibgeschützt, ohne doppelte Wertung oder Fehlermeldung). Gilt für alle Diktatbereiche.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "系统修复与性能优化：修发音打断令牌、音色连续试听、弹窗卸载与消消乐冠词配色/错题上报；统一各模式定时器与在途请求竞态保护；修跨表导出同 id 覆盖、测试重置同秒边界、新增词场景失败回滚、单条删词进度清理与场景+模块计数口径；补 5 组索引并缓存分类规则、消除导入/检索/删除/回收站等主要 N+1；清理本机坏墓碑与悬空进度引用。",
    en: "System fixes and performance tuning: repaired speech-interrupt tokens, continuous voice audition, modal unmounting, and Memory game gender colors / mistake reporting; added timer and in-flight request race guards across modes; fixed cross-table export ID collisions, same-second test-reset boundaries, add-word rollback on scene match failure, single-word delete progress cleanup, and scene+module count consistency; added 5 indexes, cached classification rules, and removed major N+1 queries in import, search, delete and recycle bin; cleaned up broken tombstones and dangling progress records in the local database.",
    de: "Systemreparaturen und Leistungsoptimierung: Sprachunterbrechungs-Tokens, durchgehendes Stimmen-Probehören, Dialog-Abbau sowie Artikel-Farben und Fehlerbericht im Memory-Spiel behoben; Timer- und Wettlaufschutz für laufende Anfragen in allen Modi ergänzt; Überschneidende IDs beim tabellenübergreifenden Export, Sekundengrenze beim Test-Reset, Rollback bei fehlender Szene beim Wortanlegen, Fortschrittsbereinigung bei Einzel Löschung und einheitliche Zählweise für Szene+Modul korrigiert; 5 Indizes ergänzt, Klassifikationsregeln zwischengespeichert und die wichtigsten N+1-Abfragen bei Import, Suche, Löschen und Papierkorb beseitigt; defekte Grabsteine und verwaiste Fortschrittsverweise in der lokalen Datenbank bereinigt.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "听力/听写等点读提示统一改为「点角色图标」，不再硬编码鲸鱼身体，适配全部 8 套主题。",
    en: "Unified click-to-play prompts to “character icon” instead of hardcoding the whale, matching all 8 themes.",
    de: "Klick-Hinweise für die Aussprache auf „Charakter-Symbol“ vereinheitlicht statt fest auf den Wal bezogen, passend für alle 8 Themen.",
  },
  {
    date: "2026-12-25",
    kind: "opt",
    zh: "听力与听写模式的盲听阶段不再显示当前词音标，避免提示答案；作答揭晓后仍可在结果区查看音标。",
    en: "Hidden the current word's phonetic during blind listening in Listen and Dictate modes to avoid giving away the answer; the phonetic remains visible in the reveal area after answering.",
    de: "In den Modi Hören und Diktat wird das IPA der aktuellen Wortes während des blinden Hörens nicht mehr angezeigt, um keine Hinweise zu geben; nach der Auflösung bleibt es im Ergebnisbereich sichtbar.",
  },
  {
    date: "2026-12-25",
    kind: "new",
    zh: "词表新增序数词 111、222、333、444、555、666、777、888、999、1111、1000001（参考 erste，归入「序数词」）；审查并补全 1/2–1/10 与 2–10 倍，另新增 1/20、20 倍、1/100、百倍、1/1000、千倍、1/10000、万倍、1/1000000、百万倍（参考 zweimal，归入「倍数分数词」）。",
    en: "Added ordinals 111, 222, 333, 444, 555, 666, 777, 888, 999, 1111 and 1000001 (modeled on erste, under “Ordinal Numbers”); audited and completed 1/2–1/10 and 2–10 multiples, plus 1/20, 20×, 1/100, 100×, 1/1000, 1000×, 1/10000, 10000×, 1/1000000 and 1000000× (modeled on zweimal, under “Multiples & Fractions”).",
    de: "Ordnungszahlen 111, 222, 333, 444, 555, 666, 777, 888, 999, 1111 und 1000001 hinzugefügt (nach erste, unter „Ordnungszahlen“); Brüche 1/2–1/10 und Vielfache 2–10 geprüft und vervollständigt sowie 1/20, 20×, 1/100, 100×, 1/1000, 1000×, 1/10000, 10000×, 1/1000000 und 1000000× ergänzt (nach zweimal, unter „Vielfache und Brüche“).",
  },
  {
    date: "2026-12-25",
    kind: "new",
    zh: "词表补全 0–99 全部基数词并新增 101、111、212、222、323、333、434、444、545、555、656、666、767、777、878、888、989、999，统一参考 Sieben 字段并归入「基数词」场景；基数词场景作为例外允许超过 100 词。另新增序数词 fünfzigste（参考 erste），归入「序数词」场景。",
    en: "Completed all cardinal numbers 0–99 and added 101, 111, 212, 222, 323, 333, 434, 444, 545, 555, 656, 666, 767, 777, 878, 888, 989, 999 using Sieben's field pattern under “Cardinal Numbers”; the cardinal scene is now exempt from the 100-word cap. Also added the ordinal fünfzigste (modeled on erste) under “Ordinal Numbers”.",
    de: "Alle Grundzahlen 0–99 vervollständigt sowie 101, 111, 212, 222, 323, 333, 434, 444, 545, 555, 656, 666, 767, 777, 878, 888, 989, 999 nach dem Vorbild von Sieben unter „Grundzahlen“ ergänzt; die Grundzahlen-Szene ist nun von der 100-Wörter-Grenze ausgenommen. Zusätzlich die Ordnungszahl fünfzigste (nach erste) unter „Ordnungszahlen“ hinzugefügt.",
  },
  {
    date: "2026-12-24",
    kind: "new",
    zh: "场景选择器新增全局「跨表查询」开关（默认关闭），所有场景界面同步；开启后按场景跨名词、动词、形容词、特殊词四表全取关联词，关闭时仍按当前功能单表取词。",
    en: "Added a global “Cross-table” toggle (off by default) synced across every scene view; when on, scene queries include linked words from all four word tables, and when off, only the current feature's table is used.",
    de: "Globaler Schalter „Tabellenübergreifend“ (standardmäßig aus) in allen Szenenansichten synchronisiert; Ein berücksichtigt verknüpfte Wörter aus allen vier Worttabellen, Aus nur die Tabelle der aktuellen Funktion.",
  },
  {
    date: "2026-12-24",
    kind: "opt",
    zh: "「基数序数与倍数分数」拆分为「基数词」「序数词」「倍数分数词」三个场景，遍历四表补齐数量相关词；所有基数词统一迁入名词表（words）并统一词性与相关字段。",
    en: "Split “Cardinal, Ordinal & Fractions” into “Cardinal Numbers”, “Ordinal Numbers” and “Multiples & Fractions”, completing quantity-related words across all four tables; all cardinal numbers were migrated into the noun table (words) with unified part of speech and fields.",
    de: "„Grund-, Ordnungszahlen und Brüche“ in „Grundzahlen“, „Ordnungszahlen“ und „Vielfache und Brüche“ aufgeteilt und mengenbezogene Wörter über alle vier Tabellen vervollständigt; alle Grundzahlen wurden in die Substantivtabelle (words) migriert und vereinheitlicht.",
  },
  {
    date: "2026-12-24",
    kind: "opt",
    zh: "精简项目介绍中的账号功能说明文案。",
    en: "Streamlined the account feature description in About.",
    de: "Die Konto-Beschreibung in der Projektinfo wurde gestrafft.",
  },
  {
    date: "2026-12-24",
    kind: "new",
    zh: "首页新增「项目介绍」，分类分层汇总全部功能，并建立更新变动说明区块。",
    en: "Added “About” to the home menu: all features grouped by category plus a synchronized changelog section.",
    de: "„Projektinfo“ im Startmenü hinzugefügt: alle Funktionen nach Kategorien geordnet plus ein synchronisierter Änderungsbereich.",
  },
  {
    date: "2026-12-24",
    kind: "new",
    zh: "复习模块与 5 类错题本新增一键重置清零，可单独清空当前功能的复习计划或对应模式错题，保留已练台账与历史。",
    en: "One-tap reset for spaced review and all five mistake books: clears only the current feature's review plan or the selected mode's mistake marks, keeping practice logs and history.",
    de: "Ein-Klick-Zurücksetzen für Wiederholung und alle fünf Fehlerhefte: löscht nur den Wiederholungsplan bzw. die Fehlermarkierungen der aktuellen Funktion und behält Fortschritt und Verlauf.",
  },
  {
    date: "2026-12-24",
    kind: "new",
    zh: "新增管理员账号 deutsch777，与 delta666 同享导入及词库管理权限。",
    en: "Added administrator account deutsch777 with the same import and vocabulary management rights as delta666.",
    de: "Administrator-Konto deutsch777 hinzugefügt, mit denselben Import- und Wortverwaltungsrechten wie delta666.",
  },
  {
    date: "2026-12-24",
    kind: "opt",
    zh: "模块与场景搜索框统一为封闭式卡片样式；自选模块 B12 类子模块标签改为纯数字显示。",
    en: "Unified closed-card styling for module and scene search boxes; B12-style sub-module labels now show plain numbers.",
    de: "Einheitlicher Kartenstil für Modul- und Szenensuche; B12-Untermodul-Labels werden jetzt als reine Zahlen angezeigt.",
  },
  {
    date: "2026-12-24",
    kind: "opt",
    zh: "词条检索嵌入原模块/场景选择器；JSON 导入未匹配场景时整批回滚并列出全部问题词。",
    en: "Entry search embedded in the original module/scene selectors; JSON import rolls back the whole batch and lists every unmatched word.",
    de: "Worteintragssuche direkt in Modul-/Szenenauswahl integriert; JSON-Import rollbackt die gesamte Charge und listet alle nicht zugeordneten Wörter.",
  },
  {
    date: "2026-12-24",
    kind: "fix",
    zh: "清理无引用的空壳主场景；手工维护的场景不再被自动重算覆盖。",
    en: "Removed unreferenced empty main scenes; manually curated scenes are no longer overwritten by automatic recomputation.",
    de: "Nicht referenzierte leere Hauptszenen entfernt; manuell gepflegte Szenen werden nicht mehr automatisch überschrieben.",
  },
];
// 「更新变动说明」按用户要求不在 UI 展示，但按约定每次功能变动仍在此维护三语记录
void changelog;

function jumpTo(id: string) {
  document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
}

function goBack() {
  if (window.history.length > 1) router.back();
  else router.push({ name: "select" });
}
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="sticky top-0 z-10 flex items-center justify-between px-4 sm:px-6 py-3 bg-white/85 backdrop-blur border-b border-slate-200/70 shadow-sm">
      <button class="yg-pill" @click="goBack">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">📘 {{ t("about.title") }}</h2>
      <span class="text-xs font-semibold px-2.5 py-1 rounded-full bg-slate-100 text-slate-500">{{ t("about.version") }}</span>
    </header>

    <main class="flex-1 p-4 sm:p-6 max-w-6xl mx-auto w-full">
      <!-- 概览 Hero -->
      <section class="yg-card p-5 sm:p-7 mb-5 bg-gradient-to-br from-violet-50 via-white to-sky-50 border-violet-100">
        <span class="inline-block text-[11px] font-bold uppercase tracking-widest text-violet-600 mb-2">
          {{ t("about.eyebrow") }}
        </span>
        <h1 class="text-2xl sm:text-3xl font-extrabold text-slate-800 leading-tight">
          {{ t("about.heroTitle") }}
        </h1>
        <p class="text-sm text-slate-600 mt-2 max-w-3xl leading-relaxed">
          {{ t("about.heroDesc") }}
        </p>
        <div class="grid grid-cols-1 sm:grid-cols-3 gap-3 mt-5">
          <div
            v-for="st in stats"
            :key="st.valueKey"
            class="rounded-2xl bg-white/85 border border-slate-200/80 px-4 py-3 shadow-sm"
          >
            <div class="text-lg font-extrabold text-slate-800">{{ t(st.valueKey) }}</div>
            <div class="text-xs text-slate-500 mt-0.5">{{ t(st.subKey) }}</div>
          </div>
        </div>
      </section>

      <!-- 分类快跳 -->
      <nav class="flex flex-wrap gap-2 mb-6">
        <button
          v-for="s in sections"
          :key="s.id"
          class="yg-pill text-xs yg-press"
          @click="jumpTo(s.id)"
        >
          {{ s.icon }} {{ t(`about.sections.${s.id}.title`) }}
        </button>
      </nav>

      <!-- 分类分层功能清单 -->
      <div class="space-y-7">
        <section
          v-for="s in sections"
          :id="s.id"
          :key="s.id"
          class="scroll-mt-24"
        >
          <div class="flex items-center gap-3 mb-3">
            <span
              class="w-10 h-10 rounded-xl flex items-center justify-center text-xl bg-white/90 border shadow-sm shrink-0"
              :style="{ borderColor: s.tint, boxShadow: `0 6px 18px -8px ${s.tint}` }"
            >{{ s.icon }}</span>
            <div class="min-w-0">
              <h2 class="text-base sm:text-lg font-bold text-slate-800">{{ t(`about.sections.${s.id}.title`) }}</h2>
              <p class="text-xs text-slate-500">{{ t(`about.sections.${s.id}.sub`) }}</p>
            </div>
            <span class="ml-auto text-xs font-semibold text-slate-400 tabular-nums">{{ s.items.length }}</span>
          </div>
          <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
            <article
              v-for="it in s.items"
              :key="it.key"
              class="yg-card p-3.5 flex items-start gap-3"
            >
              <span class="text-xl leading-none mt-0.5 shrink-0">{{ it.icon }}</span>
              <div class="min-w-0">
                <h3 class="text-sm font-bold text-slate-800">{{ t(`about.items.${it.key}.name`) }}</h3>
                <p class="text-xs text-slate-500 leading-relaxed mt-0.5">{{ t(`about.items.${it.key}.desc`) }}</p>
              </div>
            </article>
          </div>
        </section>
      </div>

    </main>
  </div>
</template>
