# 📄 文档 4：Agent 任务列表

# YouGerm AI Agent 开发任务列表 (Task List)

**指令给 AI Agent**：请按照以下任务顺序，逐步生成生产级代码。技术栈：Tauri 2.0 + Vue 3 + TypeScript + SQLite + Tailwind CSS + Pinia。注意：**必须采用 Base(只读) + Overlay(AppData) 双层数据库架构**。

## 阶段一：环境搭建与双层数据库架构 (重点)

- □ 

  **T1.1**：初始化 Tauri + Vue 3 + TypeScript 项目 (`npm create tauri-app@latest`)。

- □ 

  **T1.2**：安装并配置 Tailwind CSS、Vue Router、Pinia、vue-i18n。

- □ 

  **T1.3**：配置 Tauri Rust 端依赖 (`sqlx`, `bcrypt`, `tokio`, `serde`)。

- □ 

  **T1.4**：准备初始 `base.db` 文件（包含无数据的表结构和基础单词数据），放入 `src-tauri/resources/`，并在 `tauri.conf.json` 的 `bundle.resources` 中配置打包。

- □ 

  **T1.5**：在 Rust 端实现数据库初始化逻辑：

  - 获取 `app_data_dir` 路径创建 `overlay.db`。
  - 启动时执行 `ATTACH DATABASE 'base.db' AS base;`（通过 `app.path().resolve("resources/base.db")` 定位）。
  - 在 `overlay.db` 中创建完整表结构（users, words, test_records, test_details, mistake_book）和合并视图 `v_all_words`。
  - 开启 `PRAGMA journal_mode=WAL;`。
  - 确保 Overlay 的 words 表 `AUTOINCREMENT` 起始值为 1,000,000（可通过 `INSERT INTO sqlite_sequence` 或初始插入一条 ID=1000000 的占位数据后删除实现）。

## 阶段二：用户系统与路由

- □ 

  **T2.1**：创建 `LoginView.vue` 和 `RegisterView.vue`，实现 UI 表单。

- □ 

  **T2.2**：实现 Rust 端 `register_user` 和 `login_user` 命令（写入 Overlay 库，bcrypt 哈希密码）。

- □ 

  **T2.3**：前端通过 `invoke` 调用登录/注册，成功后写入 Pinia `userStore`，并跳转 `HomeView`。

- □ 

  **T2.4**：实现路由守卫，未登录用户重定向到登录页。

## 阶段三：核心测试模式 (MVP 核心)

- □ 

  **T3.1**：实现 `TestConfigView.vue`，展示题库来源选择、题量选择，调用 `get_word_count` 显示基于 `v_all_words` 的实时总数。

- □ 

  **T3.2**：实现 Rust 端 `fetch_test_words`，从 `v_all_words` 随机抽题。

- □ 

  **T3.3**：实现 `TestView.vue`，包含：

  - 单词卡片：展示 `german_word`、`phonetic`、`meaning_zh`、`meaning_en`、`single_format`、`plural_format`。
  - 3 个性别选项卡片：严格配色 `der`（**红色**）、`die`（**蓝色**）、`das`（**绿色**）。
  - 计时器、进度条、上一题/下一题导航。

- □ 

  **T3.4**：实现答题逻辑：点击选项 -> 记录选择 -> 延迟 200ms 自动跳转下一题。

- □ 

  **T3.5**：实现“结束测试”弹窗，调用 `submit_test` 命令，将本次记录写入 Overlay 的 `test_records` 和 `test_details`，同时将错题写入 `mistake_book`（幂等插入）。

- □ 

  **T3.6**：实现 `ResultView.vue`，展示正确率、耗时，并提供“查看错题”和“查看所有单词”的抽屉/弹窗。

## 阶段四：错题本与个人中心

- □ 

  **T4.1**：实现 `MistakeBookView.vue`，列表展示错题（含 `single_format`、`plural_format`），支持“错题重练”按钮（跳转 TestConfigView 并预选“错题本”来源）。

- □ 

  **T4.2**：实现错题重练逻辑：答对后自动调用 `remove_mistake` 移出错题本。

- □ 

  **T4.3**：实现“我的答题记录”页面，按时间倒序展示历史记录，点击可查看详情。

## 阶段五：排行榜与学习模式

- □ 

  **T5.1**：实现 `LeaderboardView.vue`，顶部 Tabs 切换题量维度，调用 `get_leaderboard` 展示前 10 名。

- □ 

  **T5.2**：实现 Rust 端排行榜查询逻辑（同一用户同一题量只取最佳成绩）。

- □ 

  **T5.3**：实现 `LearningView.vue`，展示单词与选项，点击后立即显示对错及解析，无计时。

## 阶段六：管理员数据导入（增量 JSON）

- □ 

  **T6.1**：实现 `AdminView.vue`，包含文件上传组件和进度条 UI。

- □ 

  **T6.2**：实现 Rust 端 `import_words_json`：

  - 解析新的 JSON 格式（包含 `german_word`, `gender`, `phonetic`, `meaning_zh`, `meaning_en`, `single_format`, `plural_format`）。
  - 查询 `base.words` 和 `main.words` 进行联合幂等校验。
  - 插入新词至 `main.words`（确保主键 ID 从 1,000,000 开始递增）。
  - 通过 `window.emit` 发送进度事件。

- □ 

  **T6.3**：前端监听 `import-progress` 事件，实时更新进度条。

## 阶段七：UI 美化与打包

- □ 

  **T7.1**：优化单词卡片视觉（阴影、圆角），确认 der 红 / die 蓝 / das 绿。

- □ 

  **T7.2**：添加 Vue Transition 切换动画（点击/切换卡片）。

- □ 

  **T7.3**：全局检查 i18n 文本覆盖，确保三语切换无遗漏。

- □ 

  **T7.4**：执行 `tauri build`，在 Windows 环境测试：

  - 安装包运行是否正常。
  - 数据写入 AppData 是否正常。
  - 重装 exe 是否保留用户数据。
  - JSON 导入功能是否正常且幂等。