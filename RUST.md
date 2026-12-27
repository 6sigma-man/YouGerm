**AI 开发生产级 Rust 后端项目技能文档**

> 本文件是 AI 辅助开发 Rust 后端项目时的强制规范。所有代码生成、审查与重构必须遵循本文档。  
> 适用范围：Rust 2021 edition 及以上。

---

## 1. 项目结构

### 规则

- 单团队单系统优先采用**模块化单体**，不提前拆分 workspace crate。
    
- `main.rs` 只做启动引导，业务逻辑全部放在 `lib.rs` 及子模块中，确保可被 `cargo test` 导入。
    
- 分层边界：`transport`（HTTP 处理）→ `application`（用例编排）→ `domain`（纯业务规则）→ `ports`（trait 接口）→ `adapters`（sqlx/reqwest 实现）。
    
- Domain 层**不得**包含 `async`、数据库调用、网络请求。Domain 错误只建模业务失败，不暴露技术细节。
    
- 可见性默认 `pub(crate)`，仅当外部 crate 需要时才提升为 `pub`。
    

### 推荐目录

text

src/
├── main.rs           # ≤ 50 行，仅 config + lib::run()
├── lib.rs
├── config/
├── transport/        # axum routes + extractors
├── application/      # use cases / workflows
├── domain/           # entities + business rules
├── ports/            # trait definitions
└── adapters/         # sqlx, reqwest, redis 实现

---

## 2. 依赖管理

### 规则

- 使用 `Cargo.lock` 提交到版本控制，确保构建可复现。
    
- 工作区（workspace）必须设置 `resolver = "2"`，共享依赖统一在 `[workspace.dependencies]` 声明。
    
- 禁止在 domain 层引入 `sqlx`、`axum`、`reqwest` 等基础设施依赖。
    
- 定期运行 `cargo audit` 检查安全漏洞。
    

### 推荐依赖

|用途|Crate|说明|
|---|---|---|
|Web 框架|`axum`|基于 tower 生态，类型安全|
|异步运行时|`tokio`|生产标准，`features = ["full"]`|
|数据库|`sqlx`|编译期 SQL 校验，异步优先|
|错误处理|`thiserror`（库/领域）+ `anyhow`（应用入口）|分层使用|
|日志追踪|`tracing` + `tracing-subscriber`|结构化日志|
|序列化|`serde` + `serde_json`||
|配置|`config` crate（分层配置）|环境变量最终覆盖|
|校验|`validator`|DTO 校验|
|测试 Mock|`mockall`|trait 打桩|

---

## 3. 错误处理

### 规则

- **禁止在生产路径使用 `unwrap()` / `expect()`**。仅允许在测试和启动初始化（且需附带 `expect("invariant reason")`）中使用。
    
- 库代码和 domain 层使用 `thiserror` 定义错误枚举，按**恢复策略**设计变体，而非按调用位置。
    
- 应用层使用 `anyhow::Context` 添加上下文，保留错误链。
    
- Transport 层统一实现 `IntoResponse`，将 `AppError` 一次性映射为 HTTP 状态码和安全的 JSON 响应。
    
- **禁止**将错误 `.to_string()` 后返回，这会丢失类型信息和 source chain。
    

### 代码示例

rust

// domain/error.rs
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("order must contain at least one item")]
    EmptyOrder,
    #[error("insufficient stock for product {product_id}")]
    InsufficientStock { product_id: i32 },
}
// transport/error.rs
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self.0 {
            AppErrorKind::Domain(DomainError::EmptyOrder) =>
                (StatusCode::BAD_REQUEST, "order is empty"),
            AppErrorKind::Infra(_) =>
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
        };
        (status, Json(json!({"error": msg}))).into_response()
    }
}

---

## 4. 日志与可观测性

### 规则

- 使用 `tracing` 进行结构化日志，禁止 `println!` / `eprintln!`。
    
- 每个请求创建 span，包含 `request_id`、`method`、`path`、`status`、`latency_ms`。
    
- 使用 `tracing-opentelemetry` 桥接 OpenTelemetry，导出 trace 到 Jaeger/Tempo，metrics 到 Prometheus。
    
- 错误日志使用 `tracing::error!(err = %e, "message")`，保留错误链。
    
- 敏感字段（密码、token）必须 redact，不得出现在日志中。
    

### 代码示例

rust

use tracing::instrument;
#[instrument(skip(state), fields(order_id = %id))]
async fn get_order(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Json<Order>, AppError> {
    let order = state.order_service.find(id).await?;
    Ok(Json(order))
}

---

## 5. 配置管理

### 规则

- 使用分层配置：**默认值 → 配置文件 → 环境变量**，环境变量最终覆盖。
    
- 配置必须为强类型 struct，启动时加载失败即 `panic`（这是唯一允许 `expect` 的场景）。
    
- 敏感值（数据库密码、JWT secret）只从环境变量读取，**绝不**写入配置文件或代码。
    

### 代码示例

rust

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
}
impl AppConfig {
    pub fn load() -> Result<Self, ConfigError> {
        Config::builder()
            .set_default("database.max_connections", 10)?
            .add_source(File::with_name("config/default").required(false))
            .add_source(Environment::with_prefix("APP").separator("__"))
            .build()?
            .try_deserialize()
    }
}

---

## 6. 数据库与事务

### 规则

- 使用 `sqlx`，启用编译期查询校验（`query!` / `query_as!`）。需设置 `DATABASE_URL`，或提交 `.sqlx` 离线缓存并在 CI 中使用 `SQLX_OFFLINE=true`，否则编译期校验会失败。
    
- 所有连接通过 `PgPool` 管理，禁止手动创建连接。
    
- 多写操作必须在事务中执行，保证原子性。
    
- 数据库错误**不得**用 `unwrap_or` 静默降级为默认值，必须传播到调用方。
    
- 迁移脚本放在 `migrations/` 目录，启动时自动执行或由 CI 执行。
    

### 代码示例

rust

pub async fn transfer(pool: &PgPool, from: i32, to: i32, amount: i64) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("UPDATE accounts SET balance = balance - $1 WHERE id = $2", amount, from)
        .execute(&mut *tx).await?;
    sqlx::query!("UPDATE accounts SET balance = balance + $1 WHERE id = $2", amount, to)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

---

## 7. API 设计

### 规则

- 使用 `axum`，路由分组到 `transport/routes/`，handler 只做参数提取、调用 application service、返回响应，**不包含业务逻辑**。
    
- 请求/响应使用独立的 DTO struct，不与 domain entity 混用。
    
- 所有输入通过 `validator` 校验，校验失败返回 422 或 400。
    
- 统一错误响应格式：`{"error": "safe message"}`，不泄露内部细节。
    
- 健康检查端点：`/health/live`（存活）和 `/health/ready`（就绪，检查数据库连通性）。
    

### Handler 示例

rust

async fn create_order(
    State(state): State<AppState>,
    Json(req): Json<CreateOrderRequest>,
) -> Result<(StatusCode, Json<OrderResponse>), AppError> {
    req.validate().map_err(|e| AppError::Validation(e.to_string()))?;
    let order = state.order_workflow.create(req.into()).await?;
    Ok((StatusCode::CREATED, Json(order.into())))
}

---

## 8. 并发与异步

### 规则

- **禁止在 async 上下文中执行阻塞操作**（文件 I/O、CPU 密集计算）。必须使用 `tokio::task::spawn_blocking`。
    
- 共享状态使用 `Arc<T>`；可变状态使用 `Arc<RwLock<T>>`（读多写少）或 `Arc<Mutex<T>>`（写多）。
    
- 异步锁使用 `tokio::sync::Mutex`，**不要**在 async 代码中使用 `std::sync::Mutex` 跨 `.await` 持锁。
    
- 所有出站调用（HTTP、数据库）必须设置超时。
    
- 任务生成必须有明确的 owner 和取消策略。
    
- 并发数控制使用 `Semaphore` 或有界 channel，禁止无限制 `spawn`。
    

### 代码示例

rust

// 阻塞任务卸载
let result = tokio::task::spawn_blocking(move || heavy_cpu_work(data)).await??;
// 并发限流
let sem = Arc::new(Semaphore::new(10));
for item in items {
    let permit = sem.clone().acquire_owned().await?;
    tokio::spawn(async move {
        process(item).await;
        drop(permit);
    });
}

---

## 9. 安全

### 规则

- 所有入站请求经过输入校验（`validator`），禁止直接信任用户输入。
    
- 认证使用 JWT，secret 从环境变量读取，**不得**硬编码。
    
- 授权在 application 层执行（检查用户是否有权执行该操作），不在 transport 层。
    
- 密码使用 `argon2` 或 `bcrypt` 哈希存储。
    
- 设置 CORS 白名单，禁止 `*` 在生产环境使用。
    
- 限流：对登录、注册等敏感端点实施基于 IP 或用户的速率限制。
    
- 所有出站 HTTP 调用必须校验 TLS，**禁止**关闭证书验证。
    
- 依赖定期 `cargo audit`。
    

---

## 10. 测试

### 规则

- 单元测试放在源文件内的 `#[cfg(test)]` 模块中，测试 domain 纯逻辑。
    
- 集成测试放在 `tests/` 目录，测试完整的 HTTP 请求-响应流程。
    
- 使用 `sqlx::test` 进行数据库集成测试，每个测试自动回滚。
    
- 外部依赖使用 `mockall` 生成 trait mock。
    
- CI 中运行 `cargo test` + `cargo clippy -- -D warnings`。
    

### 分层测试策略

|层级|工具|目标|
|---|---|---|
|Domain 单元|`#[test]`|业务规则、不变量|
|Application|`mockall`|用例编排逻辑|
|Transport|`tower::ServiceExt` / `axum-test`|路由、状态码|
|数据库|`sqlx::test`|真实 SQL|
|端到端|`reqwest` + 测试容器|完整流程|

---

## 11. CI/CD

### 流水线阶段

yaml

1. fmt:      cargo fmt --check
2. clippy:   cargo clippy --all-targets -- -D warnings
3. test:     cargo test --all-features
4. audit:    cargo audit
5. build:    cargo build --release
6. docker:   多阶段构建，推送镜像

### 规则

- 所有 PR 必须通过 fmt + clippy + test。
    
- Release 构建启用 LTO 和优化（见性能章节）。
    
- Docker 使用多阶段构建：`rust:stable-slim` 编译 → `debian:bookworm-slim` 运行，非 root 用户。
    
- CI 中如需 sqlx 编译期校验，设置 `SQLX_OFFLINE=true` 并使用已提交的 `.sqlx` 缓存。
    

---

## 12. 性能与部署

### 编译优化

toml

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
panic = "abort"

> `panic = "abort"` 仅用于 release 构建；测试配置保持默认 `unwind`，避免影响 `catch_unwind` 和测试框架的 panic 传播。

### 运行时优化

- 考虑使用 `mimalloc` 作为全局分配器，提升高并发场景吞吐。
    
- Tokio 运行时 `worker_threads` 设置为 CPU 核心数（I/O 密集型可适当增加）。
    
- 连接池大小：`max_connections` 常用经验值为 `CPU 核心数 × 2 + 有效磁盘数`，**需根据实际压测调整**，不是绝对规则。
    

### 部署

- 健康检查端点供 Kubernetes liveness/readiness probe 使用。
    
- 优雅关闭：监听 SIGTERM，停止接受新请求，等待进行中请求完成，刷新 telemetry，然后退出。axum 使用 `with_graceful_shutdown` 实现：
    

rust

let listener = tokio::net::TcpListener::bind(addr).await?;
axum::serve(listener, app)
    .with_graceful_shutdown(shutdown_signal())
    .await?;
async fn shutdown_signal() {
    tokio::signal::ctrl_c().await.expect("failed to install signal handler");
}

- 容器镜像基于 `debian:bookworm-slim`，仅安装 `ca-certificates`，以非 root 运行。
    

### 监控指标

必须暴露：

- 请求延迟（P50/P95/P99）
    
- 请求速率和错误率
    
- 数据库连接池使用率
    
- Tokio 运行时指标（任务数、阻塞线程数）
    

---

## 13. 技术栈选型速查

|场景|推荐|备选|理由|
|---|---|---|---|
|Web 框架|**axum**|actix-web|tower 生态、类型安全、社区活跃|
|异步运行时|**tokio**|async-std|事实标准，生态最全|
|数据库|**sqlx**|sea-orm / diesel|编译期校验，SQL 透明|
|错误处理|**thiserror + anyhow**|—|分层清晰，行业标准|
|配置|**config**|figment|分层覆盖，环境变量优先|
|可观测性|**tracing + OpenTelemetry**|—|结构化、分布式追踪|
|测试 Mock|**mockall**|—|trait 打桩成熟|
|校验|**validator**|—|derive 宏简洁|

---

_本规范适用于所有由 AI 辅助生成的 Rust 后端代码。偏离规范必须附带明确理由。_