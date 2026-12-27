# 📄 文档 2：技术摘要文档

# YouGerm 技术摘要文档 (Technical Summary)

## 1. 技术栈选型

- **桌面框架**：Tauri 2.0（体积小，性能好）。
- **前端框架**：Vue 3 (Composition API) + Vite + Pinia + Vue Router。
- **UI 组件库**：Element Plus 或 Naive UI（表格、弹窗、进度条、Tabs）。
- **CSS**：Tailwind CSS。
- **国际化 (i18n)**：vue-i18n，支持 zh-CN / en / de。
- **数据库**：SQLite 3。
- **数据库访问层**：Rust 端使用 `sqlx`（异步）或 `rusqlite`（同步）；前端通过 Tauri Commands 调用 Rust 函数。
- **密码哈希**：Rust 端使用 `bcrypt` crate。
- **打包**：Tauri CLI (`tauri build`)，生成 `.msi` / `.exe`。

## 2. 架构设计：内置资源 + 运行时覆盖层 (Base + Overlay)

由于 .exe 所在目录（如 `C:\Program Files`）通常是只读的，且更新版本时不可直接写 exe，必须采用**内置资源 + AppData 覆盖层**的双层架构：

- **Base 数据库（只读）**：放置 `src-tauri/resources/base.db`（SQLite 文件）。打包时嵌入 exe（Tauri 的 `bundle.resources` 配置）。该库仅存放初始单词数据。
- **Overlay 数据库（读写）**：存放在 `app.path().app_data_dir()/yougerm_overlay.db`。存放：所有用户、测试记录、错题本，以及管理员导入的**增量单词**。
- **合并读取**：在 Rust 端初始化 SQLite 连接后，执行 `ATTACH DATABASE 'base.db' AS base;` 和 `ATTACH DATABASE 'overlay.db' AS ov;`。在 `overlay.db` 中创建合并视图 `v_all_words`，前端查询统一走该视图。
- **ID 冲突处理**：增量单词的主键 ID 从 `1,000,000` 开始递增，避免与 Base 库（1~999,999）冲突。

## 3. 关键接口契约 (API Contracts)

### 3.1 用户模块

rust

```
#[tauri::command] fn register_user(username: String, password: String) -> Result<User, String>;
#[tauri::command] fn login_user(username: String, password: String) -> Result<User, String>;
```



### 3.2 单词模块

rust

```
#[tauri::command] fn get_word_count(source: String) -> Result<i64, String>; // source: "db" | "mistake"
#[tauri::command] fn fetch_test_words(user_id: i64, source: String, count: Option<i64>) -> Result<Vec<Word>, String>;
```



### 3.3 测试模块

rust

```
#[tauri::command] fn submit_test(user_id: i64, question_count: i32, details: Vec<TestDetailDto>) -> Result<TestResult, String>;
// TestDetailDto { word_id, user_choice, is_correct }
```



### 3.4 错题本与排行榜

rust

```
#[tauri::command] fn remove_mistake(user_id: i64, word_id: i64) -> Result<(), String>;
#[tauri::command] fn get_leaderboard(question_count: i32) -> Result<Vec<LeaderboardEntry>, String>;
```



### 3.5 管理模块

rust

```
#[tauri::command] fn import_words_json(json_str: String, window: tauri::Window) -> Result<ImportStats, String>;
// 通过 window.emit("import-progress", { processed, total }) 更新前端进度条
```



## 4. 目录结构建议 (Frontend)

text

```
src/
 ├── assets/
 ├── components/
 │    ├── WordCard.vue
 │    ├── GenderOptions.vue
 │    ├── Timer.vue
 │    └── LeaderboardTable.vue
 ├── views/
 │    ├── LoginView.vue
 │    ├── HomeView.vue
 │    ├── LearningView.vue
 │    ├── TestConfigView.vue
 │    ├── TestView.vue
 │    ├── ResultView.vue
 │    ├── MistakeBookView.vue
 │    ├── LeaderboardView.vue
 │    └── AdminView.vue
 ├── stores/
 │    ├── userStore.ts
 │    └── testStore.ts
 ├── i18n/
 │    ├── zh-CN.json
 │    ├── en.json
 │    └── de.json
 ├── router/
 └── App.vue
```



## 5. 性能与安全

- **数据库索引**：`UNIQUE(german_word, gender)`、`INDEX(user_id, question_count, accuracy DESC, duration_seconds ASC)`。
- **WAL 模式**：在 Rust 初始化数据库连接时执行 `PRAGMA journal_mode=WAL;`。
- **数据持久化路径**：使用 Tauri 的 `app.path().app_data_dir()` 获取系统 AppData 目录，存放 `yougerm_overlay.db`。