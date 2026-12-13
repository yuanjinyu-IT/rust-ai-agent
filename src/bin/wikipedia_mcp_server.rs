//! 顶！
//! # Wikipedia MCP Server — Stateless Streamable HTTP
//!
//! 本文件是一个可以独立启动的 MCP Server（`src/main.rs`）。
//! 它注册 `wiki_summary` 工具，根据调用者提供的词条标题访问 Wikipedia
//! 的 REST API，并返回摘要、来源链接以及可选的缩略图地址。
//!
//! ## 两条通信链路
//!
//! - 入站：MCP Client -> Axum / rmcp -> WikiServer
//!   使用 Streamable HTTP 和 JSON-RPC，监听 `http://127.0.0.1:8088/mcp`。
//! - 出站：WikiServer -> reqwest -> 本地代理 -> Wikipedia HTTPS API。
//!   代理只用于此处构造的 reqwest Client，不会改变 MCP Server 的监听地址。
//!
//! ## 核心设计
//!
//! 1. **协议无状态**：关闭旧协议的会话模式，并使用 NeverSessionManager。
//!    2026-07-28 版 MCP 本身就是无状态的；旧版客户端仍可按旧协议握手，
//!    但服务器不会为其建立持久的 MCP Session。
//! 2. **请求级 Handler，共享连接池**：rmcp 可以为各请求构建新的 WikiServer。
//!    在 main 中只创建一次 reqwest::Client，闭包通过 clone 共享底层连接池。
//!    不在 WikiServer 中保存必须跨 MCP 请求延续的客户端上下文。
//! 3. **工具注册与业务分离**：使用 #[tool]、#[tool_router]、#[tool_handler]
//!    将 Rust 函数接入 MCP；传输层的 JSON-RPC 解析和分发由 rmcp 负责。
//! 4. **协作式关闭**：Ctrl+C 触发父 CancellationToken，通知 rmcp，
//!    同时让 Axum 进入 graceful shutdown，而不是直接终止进程。
//!
//! ## 运行配置
//!
//! - `WIKIPEDIA_PROXY`：默认 `http://127.0.0.1:7890`，请替换成实际代理端口（我的 Clash 代理端口就是 7890）。
//!   也支持 `socks5h://127.0.0.1:7891` 等地址（需要 reqwest 的 socks feature）。
//! - `WIKIPEDIA_API_URL`：默认 Wikipedia 英文词条摘要 API 地址。
//! - `WIKIPEDIA_USER_AGENT`：需要设置为带真实联系信息的应用 User-Agent，
//!   例如 `study-agent/0.1 (your-email@example.com)`，避免把个人邮箱写进源码。
//!
//! ## 版本与边界
//!
//! 本示例以 rmcp 3.4.0 的 API 为参照，依赖配置和测试步骤见配套 Markdown。
//! 较早版本的 `with_stateful_mode(false)` 对应这里的
//! `with_legacy_session_mode(false)`，不要把两套 API 同时使用。
//! 本程序是本地学习示例：未实现 MCP 身份认证、限流或公网 HTTPS 部署。
//! 
//! 
//! ## 注意
//! 
//! 需要将这个 bin 文件（server）先运行起来，这样 client 才能正常连接
//! 
//! 这里的原理和 expense_mcp_server 的原理不一样！expense 当中是 client 所在进程作为父进程直接将 server 这个子进程给拉起来了！
//! 且那里需要启动的是真正的后端 api 服务。这里不需要启动什么后端 API 服务，只要开启代理并且运行这个 bin 就行（没有进程将它拉起来，而是直接连接的）。


use std::{sync::Arc, time::Duration};

use anyhow::Context;
use rmcp::{
    ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService,
        session::never::NeverSessionManager,
    },
};
use schemars::JsonSchema;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use tracing::Level;

// MCP Client 连接的本地地址。127.0.0.1 是回环地址，不对局域网或公网开放。
const BIND_ADDRESS: &str = "127.0.0.1:8088";

// Axum 精确匹配的 MCP 协议入口。所有 MCP RPC 都使用此入口，而非每个工具一个路由。
const MCP_PATH: &str = "/mcp";

// 我的 Clash 代理端口就是 7890
const DEFAULT_PROXY: &str = "http://127.0.0.1:7890";

// 注意：URL 必须是普通字符串，不能把 Markdown 的 [文字](链接) 写进 URL。
const DEFAULT_WIKI_API: &str = "https://en.wikipedia.org/api/rest_v1/page/summary/";

// ==================== 1. 程序入口与 HTTP Transport ====================

/// 初始化应用依赖、组装 MCP HTTP Service、监听端口并管理服务生命周期。
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // #[tokio::main] 将 async main 包装为 Tokio Runtime 的入口。
    // tracing 用于记录服务启动、工具执行和网络异常。
    // 日志写 stderr，避免污染未来复用 stdio Transport 时的协议输出。
    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(Level::INFO)
        .with_writer(std::io::stderr)
        .init();

    // 在启动阶段创建一次 HTTP Client，代理地址或 TLS 配置无效时提前返回错误。
    // reqwest::Client 的 clone 共享内部连接池，并非重新建立一个独立的连接池。
    let client = build_wiki_client()?;

    // API 地址由服务端配置，而不是 Agent 的工具参数决定。
    let base_url = read_wiki_base_url()?;

    // 创建应用级父取消令牌。new() 只创建信号对象，不会启动或取消任务。
    let ct = CancellationToken::new();

    // 这里配置的是 MCP HTTP Transport，而不是 reqwest 的出站 HTTP 行为。
    let config = StreamableHttpServerConfig::default()
        // 核心：对于旧版协议也不创建持久会话；2026-07-28 本身已经无状态。
        .with_legacy_session_mode(false)
        // 对简单的一问一答工具优先返回 application/json。
        // 这是响应格式的偏好，不是决定无状态的开关；需要流式消息时仍可使用 SSE。
        .with_json_response(true)
        // 不强制旧客户端发送新版协议的逐请求元数据，保留旧版无状态兼容路径。
        // 新版请求仍需满足其自身协议要求。
        .with_stateless_protocol_metadata_required(false)
        // 本地命令行服务默认不接受带 Origin 的浏览器直接请求。
        // 如果将来直接从浏览器连接，按实际来源使用 with_allowed_origins([...])。
        // 此处保留 rmcp 默认的 loopback Host 校验。
        .enforce_origin_validation()
        // 父令牌取消时子令牌会被取消；反过来不会影响父令牌。
        .with_cancellation_token(ct.child_token());

    // StreamableHttpService 是 rmcp 提供的 Tower Service，可直接接入 Axum。
    // 三个参数：Handler 工厂、SessionManager 实现、HTTP Transport 配置。
    let service = StreamableHttpService::new(
        // move 使闭包拥有 client 和 base_url，可随 Service 一起长期存活。
        // 闭包每次被调用时构造新的 Handler；不把 client 或 base_url 移出闭包，
        // 因而工厂可以重复调用。共享的 Client 连接池仍由其内部引用计数管理。
        move || Ok(WikiServer::new(client.clone(), base_url.clone())),
        // 虽然当前采用无状态模式，泛型构造函数仍要求 SessionManager。
        // NeverSessionManager 明确拒绝创建持久会话，比 LocalSessionManager
        // 更直接地表达这里的设计意图。
        Arc::new(NeverSessionManager::default()),
        config,
    );

    // 使用 route_service 将 rmcp 挂到单一的精确路径。
    // Axum 负责 HTTP 路由，rmcp 负责 MCP/JSON-RPC 协议，不需要手写 POST Handler。
    let router = axum::Router::new().route_service(MCP_PATH, service);

    // 创建真正监听 TCP 端口的对象。端口被占用时，bind 会返回错误。
    let listener = tokio::net::TcpListener::bind(BIND_ADDRESS)
        .await
        .context("failed to bind MCP HTTP listener")?;

    tracing::info!("Wikipedia MCP Server listening on http://{BIND_ADDRESS}{MCP_PATH}");

    // serve 返回一个 Future，持续驱动 HTTP Server。
    // graceful shutdown 接收另一个 Future；当它完成，Axum 开始关闭流程。
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            // 异步等待操作系统的 Ctrl+C 信号，不阻塞整个 Tokio Runtime。
            if let Err(err) = tokio::signal::ctrl_c().await {
                tracing::error!(error = %err, "Failed to listen for Ctrl+C; shutting down");
            }

            tracing::info!("Shutdown requested");

            // 发出协作式取消信号，通知 rmcp 相关任务。
            // cancel() 不会强制杀死线程，也不等于等待每个任务完成清理。
            ct.cancel();

            // 此异步块返回后，Axum 停止接受新连接并等待相关连接结束。
            // rmcp 对正在执行的请求如何取消/收尾由其内部实现决定。
        })
        .await
        .context("MCP HTTP server failed")?;

    tracing::info!("Wikipedia MCP Server stopped");

    Ok(())
}


// ==================== 2. Wikipedia 出站 HTTP 配置 ====================

/// 构造专用于 Wikipedia 的 reqwest Client，并配置代理、UA 与超时。
fn build_wiki_client() -> anyhow::Result<reqwest::Client> {
    // 使用独立环境变量，避免把访问本地 MCP Server 的其他 Client 也送进代理。
    // 默认值 7890 只是便于学习；实际端口由用户的代理软件决定。
    let proxy_url = std::env::var("WIKIPEDIA_PROXY")
        .unwrap_or_else(|_| DEFAULT_PROXY.to_owned());

    // Wikimedia 要求自动化客户端使用可识别且包含联系信息的 User-Agent。
    // 通过环境变量配置，而不是把用户的真实邮箱写死在可分享的源码里。
    let user_agent = std::env::var("WIKIPEDIA_USER_AGENT")
        .unwrap_or_else(|_| "Rust-AI-Agent/0.1 (contact: 2834365693@qq.com)".to_owned() );
    
    if user_agent.trim().is_empty() {
        anyhow::bail!("WIKIPEDIA_USER_AGENT must not be empty");
    }

    // all 匹配目标为 HTTP 和 HTTPS 的请求。
    // 代理自身可以使用 http://，同时代理 https://en.wikipedia.org 请求；
    // 对 HTTPS 目标，普通 HTTP 代理通常通过 CONNECT 建立隧道。
    let proxy = reqwest::Proxy::all(proxy_url.as_str())
        .context("invalid WIKIPEDIA_PROXY configuration")?;

    // ClientBuilder 只负责配置 Client，不会在 build 时实际查询 Wikipedia。
    // 显式设置 proxy 后，reqwest 不再自动采用系统/环境中的代理配置。
    let client = reqwest::Client::builder()
        .user_agent(user_agent)
        .proxy(proxy)
        // 连接阶段的超时，防止建立连接长时间挂起。
        .connect_timeout(Duration::from_secs(10))
        // 整个请求及响应体读取的超时上限，避免工具无限等待。
        .timeout(Duration::from_secs(30))
        // 保留默认 TLS 证书校验，不使用 danger_accept_invalid_certs。
        .build()
        .context("failed to build Wikipedia HTTP client")?;

    Ok(client)
}



/// 读取并验证词条摘要 API 的基础 URL。
fn read_wiki_base_url() -> anyhow::Result<String> {
    let raw = std::env::var("WIKIPEDIA_API_URL")
        .unwrap_or_else(|_| DEFAULT_WIKI_API.to_owned());

    // 启动时检查格式，可以提前发现 Markdown 链接误写、缺失 scheme 等问题。
    let parsed = reqwest::Url::parse(&raw).context("invalid WIKIPEDIA_API_URL")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        anyhow::bail!("WIKIPEDIA_API_URL must be an HTTP(S) base URL without credentials, query or fragment");
    }

    // 去掉末尾已有的斜杠，之后统一使用一个 '/' 拼接词条标题。
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}


/// 将普通词条标题转换为 Wikipedia API 的请求 URL。
fn article_url(base_url: &str, title: &str) -> String {
    // Wikipedia 通常用下划线表示标题中的空格。
    let normalized = title.trim().replace(' ', "_");

    // URL 编码防止标题中的中文、问号、井号和斜杠被误解释为 URL 结构。
    let encoded = urlencoding::encode(&normalized);

    format!("{}/{encoded}", base_url.trim_end_matches('/'))
}



// ==================== 3. Wikipedia REST API 响应结构 ====================

/// Wikipedia GET 请求成功后返回的 JSON 数据（响应体，而不是请求体）。
///
/// 这里只声明业务实际使用的字段。Serde 默认忽略上游 JSON 中其他未知字段。
#[derive(Debug, Deserialize)]
struct WikiSummary {
    // Option 允许字段缺失或为 null；显式 default 强调该字段为可选。
    #[serde(default)]
    titles: Option<Titles>,

    #[serde(default)]
    description: Option<String>,

    // 摘要是本工具的主要输出，因此保留为必需字段。
    // 如果它缺失或不是字符串，反序列化会报错，而不是悄悄返回空摘要。
    extract: String,

    #[serde(default)]
    thumbnail: Option<Thumbnail>,

    #[serde(default)]
    content_urls: Option<ContentUrls>,
}

#[derive(Debug, Deserialize)]
struct Titles {
    // API 已处理的显示标题；若外层 titles 缺失，将回退到用户输入的标题。
    display: String,
}

#[derive(Debug, Deserialize)]
struct Thumbnail {
    // 缩略图 URL，而不是图片二进制数据。
    source: String,
}

#[derive(Debug, Deserialize)]
struct ContentUrls {
    desktop: DesktopUrl,
}

#[derive(Debug, Deserialize)]
struct DesktopUrl {
    // Wikipedia 网页地址，作为摘要的来源链接返回给 Agent。
    page: String,
}

/// 上游返回 404 时可能携带的 Problem JSON。
///
/// 只需 detail 字段。若响应不是 JSON，则在业务逻辑中使用默认提示。
#[derive(Debug, Default, Deserialize)]
struct WikiProblem {
    #[serde(default)]
    detail: String,
}




// ==================== 4. MCP 工具输入参数 ====================

/// Agent 调用 wiki_summary 时需要传递的参数。
///
/// Deserialize 将 JSON arguments 解析为 Rust 结构体；JsonSchema 为 rmcp
/// 生成工具的 inputSchema，使 Agent 能发现参数名、类型及必填要求。
#[derive(Debug, Deserialize, JsonSchema)]
struct SummaryRequest {
    /// Wikipedia article title, for example "Rust (programming language)".
    title: String,
}





// ==================== 5. MCP Handler 与工具实现 ====================

/// 一次 MCP 请求可使用的服务 Handler。
///
/// 不保存客户端会话、上次查询内容或依赖上次请求的协议上下文。
/// 允许持有可共享的基础设施（Client）、固定配置以及工具路由表。
struct WikiServer {
    client: reqwest::Client,
    base_url: String,
}




// 过程宏扫描此 impl 中的 #[tool] 方法，生成 Self::tool_router() 等注册逻辑。
#[tool_router]
impl WikiServer {
    /// 使用已初始化的共享 Client 和 API 配置构造 Handler。
    fn new(client: reqwest::Client, base_url: String) -> Self {
        Self {
            client,
            base_url,
        }
    }

    /// 查询 Wikipedia 摘要；每次调用仅依赖当前 title 和固定的服务配置。
    #[tool(description = "Get a short summary and intro extract for a Wikipedia article by title.")]
    async fn wiki_summary(
        &self,
        // Parameters<T> 是 rmcp 的参数提取器。
        // Parameters(req) 使用元组结构体模式解构，把反序列化后的 T 绑定到 req。
        Parameters(req): Parameters<SummaryRequest>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        // JSON Schema 要求 title 是字符串，但字符串仍可能为空，因此再做语义校验。
        let title = req.title.trim();
        if title.is_empty() {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "Wikipedia article title must not be empty.",
            )]));
        }

        let url = article_url(&self.base_url, title);

        tracing::info!(article = %title, "Requesting Wikipedia article");

        // get() 构造 HTTP 请求，send().await 真正发送，并等待响应头。
        // 网络 I/O 等待期间，Tokio 可以调度其他任务。
        let resp = match self.client.get(&url).send().await {
            Ok(resp) => resp,
            Err(err) => {
                // 外部 API 访问失败属于工具执行错误，返回 isError=true，
                // 使 Agent 能够知道调用失败；详细错误保留在服务端日志中。
                tracing::warn!(error = %err.without_url(), "Wikipedia request failed");
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "Wikipedia request failed; check the proxy, network and server logs.",
                )]));
            }
        };

        let status = resp.status();

        // reqwest 的 send() 成功表示拿到了 HTTP 响应，不等于 HTTP status 为 2xx。
        // 404 对搜索工具而言是一种正常的“没有找到结果”，这里保留原先的成功语义。
        if status == reqwest::StatusCode::NOT_FOUND {
            let problem: WikiProblem = resp.json().await.unwrap_or_default();
            let detail = if problem.detail.trim().is_empty() {
                "No matching page."
            } else {
                problem.detail.as_str()
            };

            return Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                "No Wikipedia page found for \"{title}\": {detail}"
            ))]));
        }

        // 403、429、5xx 等不能当作成功摘要。429 时应遵守上游限流，
        // 本学习示例不自动重试，以免在错误情况下连续访问 Wikipedia。
        if !status.is_success() {
            tracing::warn!(%status, "Wikipedia API returned non-success status");
            return Ok(CallToolResult::error(vec![ContentBlock::text(format!(
                "Wikipedia API returned HTTP status {status}."
            ))]));
        }

        // json().await 读取响应体，并通过 Serde 将 JSON 反序列化为 WikiSummary。
        // Response 被消费；因此已在前面先保存 status。
        let summary: WikiSummary = match resp.json().await {
            Ok(summary) => summary,
            Err(err) => {
                tracing::warn!(error = %err.without_url(), "Invalid Wikipedia summary response");
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "Failed to parse Wikipedia summary; check the API response and server logs.",
                )]));
            }
        };

        // Option::map 将 Option<Titles> 转成 Option<String>；
        // unwrap_or_else 只在缺少显示标题时才构造输入标题的副本。
        let display_title = summary
            .titles
            .map(|titles| titles.display)
            .unwrap_or_else(|| title.to_owned());

        // 将上游的 JSON 数据整理成 Agent 更易阅读的 Markdown 文本。
        // 注意这只是工具输出内容，外层的传输协议依然是 MCP/JSON-RPC。
        let mut text = format!("# {display_title}\n\n");
        if let Some(description) = summary.description {
            text.push_str(&format!("_{description}_\n\n"));
        }

        text.push_str(&summary.extract);

        if let Some(urls) = summary.content_urls {
            text.push_str(&format!("\n\nSource: {}", urls.desktop.page));
        }

        // MCP 的 ContentBlock 支持多种内容类型。这里使用 text 类型。
        let mut contents = vec![ContentBlock::text(text)];

        if let Some(thumbnail) = summary.thumbnail {
            // 只返回图片 URL，不额外请求图片，也不声称返回 image 类型的二进制内容。
            contents.push(ContentBlock::text(format!("Thumbnail: {}", thumbnail.source)));
        }

        // success 构造工具成功结果，rmcp 负责将它编码为适用协议版本的 JSON-RPC 响应。
        Ok(CallToolResult::success(contents))
    }
}





// ==================== 6. ServerHandler 与协议层连接 ====================

// #[tool_handler] 默认通过 Self::tool_router() 获取工具路由表。
// Self::tool_router() 由 #[tool_router] 过程宏生成。
//
// 自动实现 ServerHandler 中的工具发现和工具调用逻辑，
// 无需手动实现 list_tools、get_tool 和 call_tool。
#[tool_handler]
impl ServerHandler for WikiServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_instructions(
            "Provides Wikipedia article summary lookup tools."
        )
    }
}
















// ==================== 7. 不依赖网络的单元测试 ====================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_article_title_and_base_url() {
        assert_eq!(
            article_url(DEFAULT_WIKI_API, "  Rust (programming language)  "),
            "https://en.wikipedia.org/api/rest_v1/page/summary/Rust_%28programming_language%29",
        );
    }

    #[test]
    fn encodes_special_characters_in_title() {
        assert_eq!(
            article_url(DEFAULT_WIKI_API, "A/B?C#D"),
            "https://en.wikipedia.org/api/rest_v1/page/summary/A%2FB%3FC%23D",
        );
    }
}
