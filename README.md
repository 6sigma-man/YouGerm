# YouGerm — German Vocabulary Studio

> **Make German stick.** A beautifully crafted, offline-ready desktop studio with 9,500+ curated German entries, 35 focused features, real pronunciation, and playful drills — install once and start learning immediately.

![Version](https://img.shields.io/badge/version-1.2.3-blue) ![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-lightgrey) ![UI](https://img.shields.io/badge/UI-ZH%20%7C%20EN%20%7C%20DE-green) ![License](https://img.shields.io/badge/license-Apache--2.0-orange)

---

## Why YouGerm

Most vocabulary apps stop at flashcards. YouGerm trains every layer of a German word — **gender, plural, spelling, meaning, conjugation, and usage** — inside one calm, themeable workspace that works even without internet.

- **Six learning domains, independently tracked**: Gender, Plural, Nouns, Verbs, Adjectives, and Special Words. Progress, review plans and mistake books are kept separately for each domain.
- **35 features in 6 domains**: Study & Testing, Custom Scope, Review & Practice, Vocabulary Tools, Records & Growth, Account & Admin.
- **Learn by context, not by list**: 65 curriculum modules plus a 40-category / 126-sub-scene taxonomy. Filter by blocks, multi-select modules or scenes, switch on cross-table lookup, and jump straight to any entry with instant search.
- **Hear it, say it, type it**: 10,046 pre-rendered 16 kHz German voices are bundled right inside the installer. Listening, dictation (with slow playback and an umlaut/special-character bar including `ä ö ü ß é`), audio flashcards, and automatic pronunciation work out of the box. Windows also ships an offline TTS runtime; macOS adds system speech for newly added words.
- **Practice that keeps you coming back**: Spaced review, per-feature mistake books with one-tap reset, memory match, card battle with bosses, word map, time capsule, and a whale that evolves as you answer correctly.
- **Made for real study sessions**: Trilingual UI (中文 / English / Deutsch), 7 visual themes, keyboard shortcuts, sound feedback, JSON import/export, word management, and per-question test history.

## Vocabulary Scope

The latest release bundles the complete merged dictionary directly into the installer — **9,565 entries (9,507 distinct spellings)** organized across 65 modules (A1–B2) and 40 main / 126 sub scenes:

| Word table | Entries | What you get |
| --- | ---: | --- |
| Nouns (`words`) | 5,947 | `der / die / das`, IPA, plural forms, gender-association guide, bilingual meanings, example sentences |
| Verbs (`verbs`) | 1,540 | Conjugation tables, separable/auxiliary flags, past participle, examples |
| Adjectives (`adjectives`) | 1,385 | Comparative & superlative forms, declension notes, examples |
| Special words (`special_words`) | 693 | Numerals, fractions, adverbs and other words with usage notes |
| **Total** | **9,565** | **9,507 unique German spellings, 10,046 bundled pronunciation clips** |

## Download & Get Started

**One-click installers (recommended)** — the database and German voices are already inside, so no extra setup or internet connection is needed:

| System | Installer | Size |
| --- | --- | ---: |
| Windows 10/11 (x64) | [YouGerm_1.2.3_x64-setup.exe](https://github.com/6sigma-man/YouGerm/releases/download/v1.2.3-installers/YouGerm_1.2.3_x64-setup.exe) | ~319 MB |
| macOS (Apple Silicon) | [YouGerm_1.2.3_aarch64.dmg](https://github.com/6sigma-man/YouGerm/releases/download/v1.2.3-installers/YouGerm_1.2.3_aarch64.dmg) | ~361 MB |

Or browse all releases: <https://github.com/6sigma-man/YouGerm/releases>

1. Download the installer for your system and run it.
2. Sign in with a built-in account:
   - `german666` / `666666` — standard learner account
   - `delta666` / `665216` — administrator account (JSON import and admin tools)
   - `deutsch777` / `777777` — administrator account (JSON import and admin tools)
3. Switch the interface language between 中文 / English / Deutsch in Settings at any time; pick one of 7 themes and start with Gender, Plural, or your favorite module.

> **macOS tip:** The DMG is unsigned. If Gatekeeper blocks the first launch, right-click the app and choose **Open**, or run `xattr -cr /Applications/YouGerm.app`. The current DMG targets Apple Silicon Macs.

### Build from source

```bash
cd app
npm ci
npm run tauri dev      # development
npm run tauri build    # local installer (requires Rust + Tauri 2 prerequisites)
```

The desktop app is built with Vue 3, TypeScript, Tailwind CSS, Rust, Tauri 2 and SQLite. See `.github/workflows/release.yml` for the automated Windows/macOS packaging pipeline.

## License

Apache License 2.0 — see [LICENSE](LICENSE).

---

# YouGerm — 德语词汇训练工作室

> **让德语真正记住。** 一款精致、可离线使用的桌面学习工作室：收录 9,500+ 精选德语词条、35 项功能、真实发音与趣味练习，一键安装后即刻开练。

![版本](https://img.shields.io/badge/版本-1.2.3-blue) ![平台](https://img.shields.io/badge/平台-Windows%20%7C%20macOS-lightgrey) ![界面](https://img.shields.io/badge/界面-中%20%7C%20英%20%7C%20德-green) ![许可](https://img.shields.io/badge/许可-Apache--2.0-orange)

---

## 为什么选择 YouGerm

多数背词软件止步于卡片。YouGerm 把一个德语单词的**冠词、复数、拼写、词义、变位与用法**全部练到位，融入清爽、可换主题的桌面工作台，断网也能完整使用。

- **六大独立学习领域**：冠词识别、复数识别、名词、动词、形容词、特殊词；各领域的学习进度、复习计划与错题本彼此独立。
- **6 大板块、35 项功能**：学习与测试、自定义范围、复习与练习、词汇工具、记录与成长、账户与管理。
- **按语境学，不靠死记**：65 个课程模块 + 40 主类 / 126 子场景体系；支持按学习块筛选、模块/场景多选、跨表查询开关，以及即时词条检索与复制。
- **听得见、拼得准**：安装包内置 10,046 个 16 kHz 德语预渲染语音；听力、听写（支持慢速回放与 `ä ö ü ß é` 快捷字符条）、音频闪卡、自动发音开箱即用。Windows 另内置离线合成运行库，macOS 新增词可调用系统语音。
- **让坚持变得有趣**：间隔复习、各功能错题本与一键清零、记忆配对、带 Boss 的卡牌对战、星墙词图、时间胶囊，以及随正确率进化的鲸鱼伙伴。
- **为真实学习设计**：中 / 英 / 德三语界面、7 套主题、快捷键、音效反馈、JSON 导入导出、词库管理、逐题测试记录。

## 词库收录范围

最新版本将完整的合并词库直接烘焙进安装包——**9,565 条词条（9,507 个不同拼写）**，覆盖 A1–B2 的 65 个模块与 40 主类 / 126 子场景：

| 词表 | 词条数 | 内容 |
| --- | ---: | --- |
| 名词（`words`） | 5,947 | `der / die / das`、音标、复数形式、词性联想指南、中英释义、例句 |
| 动词（`verbs`） | 1,540 | 完整变位表、可分/助动词标记、过去分词、例句 |
| 形容词（`adjectives`） | 1,385 | 比较级与最高级、变格说明、例句 |
| 特殊词（`special_words`） | 693 | 数词、分数、副词及其他附用法说明的词 |
| **合计** | **9,565** | **9,507 个不同德语拼写，10,046 条内置发音** |

## 下载与使用

**一键安装包（推荐）**：词库与德语语音均已内置，无需额外配置，安装即可离线使用：

| 系统 | 安装包 | 大小 |
| --- | --- | ---: |
| Windows 10/11（x64） | [YouGerm_1.2.3_x64-setup.exe](https://github.com/6sigma-man/YouGerm/releases/download/v1.2.3-installers/YouGerm_1.2.3_x64-setup.exe) | 约 319 MB |
| macOS（Apple Silicon） | [YouGerm_1.2.3_aarch64.dmg](https://github.com/6sigma-man/YouGerm/releases/download/v1.2.3-installers/YouGerm_1.2.3_aarch64.dmg) | 约 361 MB |

查看全部发布页：<https://github.com/6sigma-man/YouGerm/releases>

1. 下载对应系统的安装包并直接安装。
2. 使用内置账号登录：
   - `german666` / `666666` — 普通学习账号
   - `delta666` / `665216` — 管理员账号（含 JSON 导入等管理权限）
   - `deutsch777` / `777777` — 管理员账号（含 JSON 导入等管理权限）
3. 在设置中随时切换 中 / 英 / 德 界面语言，挑选 7 套主题之一，从冠词识别、复数识别或任意模块开始学习。

> **macOS 提示**：DMG 未做 Apple 签名，首次打开若被系统拦截，可右键点击应用选择「打开」，或执行 `xattr -cr /Applications/YouGerm.app`。当前 DMG 适用于 Apple Silicon 芯片的 Mac。

### 从源码构建

```bash
cd app
npm ci
npm run tauri dev      # 开发模式
npm run tauri build    # 本地打包（需 Rust 与 Tauri 2 环境）
```

桌面端采用 Vue 3、TypeScript、Tailwind CSS、Rust、Tauri 2 与 SQLite 构建；双平台自动打包流程见 `.github/workflows/release.yml`。

## 开源许可

Apache License 2.0，详见 [LICENSE](LICENSE)。
