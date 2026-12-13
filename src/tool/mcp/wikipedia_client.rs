//! 顶！
//! wiki_mcp_server 对应的 MCP Client
//! 使用 Streamable HTTP 进行 Transport
//! 
//! 注意：MCP Server 需要提前独立启动。
//! MCP Client 不再负责启动 Server 子进程。

use anyhow::Context;
use rmcp::{RoleClient, ServiceExt, model::{CallToolRequestParams, Tool}, service::RunningService, transport::StreamableHttpClientTransport};
use serde_json::Value;

use crate::tool::mcp::client::McpClient;


/// Wikipedia MCP Server 的默认 HTTP Endpoint
const MCP_SERVER_URL: &str = "http://127.0.0.1:8088/mcp";



/// WikiMcpClient 本体
pub struct WikipediaMcpClient {
    // 和 ExpenseMcpClient 使用相同的类型。
    //
    // RoleClient：表示当前 Service 扮演 MCP Client 角色。
    // ()：表示使用 rmcp 提供的默认 ClientHandler，
    //     不需要自己实现额外的客户端协议处理逻辑。
    //
    // RunningService 封装了已经启动的 MCP Service，
    // 包括协议通信、请求管理以及相关任务的生命周期。
    service: RunningService<RoleClient, ()>,
}

impl WikipediaMcpClient {
    
    /// 连接默认的 Wikipedia MCP Server
    pub async fn connect() -> anyhow::Result<Self> {
        Self::connect_to(MCP_SERVER_URL).await
    
    }


    /// 连接指定地址的 MCP Server
    pub async fn connect_to(url: &str) -> anyhow::Result<Self> {
        // 1. 创建 Streamable HTTP Transport。
        //
        // from_uri() 是 rmcp 提供的便捷方法，
        // 内部会构造基于 reqwest 的 HTTP Client Transport。
        //
        // 此处不需要手动创建 HTTP 请求，
        // 也不需要自己处理 JSON-RPC 或 SSE。
        let transport =
            StreamableHttpClientTransport::from_uri(url);

        // 2. 使用默认 ClientHandler 启动 MCP Client Service。
        //
        // () 实现了 rmcp 的 ClientHandler trait。
        //
        // serve() 使用传统的 MCP 初始化握手机制，
        // 由 rmcp 自动完成相关协议消息的发送与接收。
        //
        // 与 stdio 不同，这里不会启动新的 Server 进程，
        // 而是通过 HTTP 与已经运行的 Server 进行通信。
        let service = ()
            .serve(transport)
            .await
            .context("Failed to connect to Wikipedia MCP Server")?;

        // 3. 保存 RunningService，供后续工具调用使用。
        Ok(Self { service })
    }

    
    /// 获取 MCP Server 提供的工具列表
    pub async fn list_tools(&self) -> anyhow::Result<Vec<Tool>> {
        // rmcp 自动构造 tools/list JSON-RPC 请求，
        // 并通过 Streamable HTTP 发送给 MCP Server。
        //
        // list_all_tools() 会自动处理工具列表分页。
        // 对目前只有一个工具的 WikiServer 来说，
        // 使用 list_tools(Default::default()) 也可以。
        let tools = self.service.list_all_tools().await?;

        Ok(tools)
    }


    /// 调用指定名称的 MCP 工具
    pub async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> anyhow::Result<String> {
        // 1. 将 serde_json::Value 转换为 JsonObject。
        //
        // rmcp 中的 JsonObject 实际上是：
        // serde_json::Map<String, serde_json::Value>
        //
        // MCP 工具的 arguments 必须是 JSON Object。
        //
        // 不使用 unwrap_or_default()，
        // 避免错误的参数类型被悄悄转换为空对象。
        let arguments = match arguments {
            Value::Object(map) => map,
            _ => anyhow::bail!("MCP tool arguments must be a JSON object"),
        };

        // 2. 构造 tools/call 请求的 params 部分。
        //
        // new() 设置工具名称。
        // with_arguments() 设置工具调用所需的 JSON 参数。
        //
        // 注意：这里仅仅是构造请求参数，
        // 并没有执行网络请求，也没有反序列化为
        // Server 端的 SummaryRequest。
        let params = CallToolRequestParams::new(name.to_owned())
            .with_arguments(arguments);

        // 3. 发送 MCP 工具调用请求。
        //
        // rmcp 负责：
        // - 构造 JSON-RPC 消息；
        // - 分配请求 ID；
        // - 通过 Streamable HTTP Transport 发送请求；
        // - 处理 JSON 或 SSE 响应；
        // - 将响应解析为 CallToolResult。
        //
        // 如果发生传输层错误、协议错误等，
        // ? 会将错误传播给调用者。
        let result = self.service.call_tool(params).await?;

        // 4. 提取 CallToolResult 中的文本内容。
        //
        // content 是 Vec<ContentBlock>。
        //
        // ContentBlock 不仅支持文本，还可以表示
        // 图片、音频、资源等不同形式的内容。
        //
        // 当前 WikiServer 返回的摘要、来源链接、
        // 缩略图 URL 都是文本，因此只提取文本即可。
        let text = result
            .content
            .iter()
            .filter_map(|block| {
                block.as_text().map(|t| t.text.as_str())
            })
            .collect::<Vec<_>>()
            .join("\n");

        // 5. 判断工具本身是否执行失败。
        //
        // 收到合法的 JSON-RPC result，
        // 并不意味着工具业务逻辑一定执行成功。
        //
        // 例如 Wikipedia 请求超时、代理连接失败时，
        // Server 可能返回 CallToolResult::error()。
        //
        // 这种情况下 is_error 为 Some(true)。
        if result.is_error.unwrap_or(false) {
            anyhow::bail!("MCP tool '{name}' failed: {text}");
        }

        Ok(text)
    }

    /// 主动关闭 MCP Client Service
    pub async fn close(self) -> anyhow::Result<()> {
        // cancel() 取消客户端 Service 的相关任务，
        // 并等待 Service 结束。
        //
        // self 按值传入，意味着该方法会消耗 WikiMcpClient。
        //
        // 注意：关闭客户端 Service 并不会关闭
        // 独立运行的 Wikipedia MCP Server 进程。
        self.service.cancel().await?;

        Ok(())
    }
    
}



#[async_trait::async_trait]
impl McpClient for WikipediaMcpClient {
    
    fn name(&self) -> &'static str {
        "wikipedia"
    }

    async fn connect() -> anyhow::Result<Self> {
        // 调用原有的 connect() 关联函数。
        // 其内部仍然使用 stdio 启动 MCP Server 子进程。
        WikipediaMcpClient::connect().await
    }

    async fn list_tools(&self) -> anyhow::Result<Vec<Tool>> {
        // 将调用委托给原有的 list_tools() 方法。
        WikipediaMcpClient::list_tools(self).await
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> anyhow::Result<String> {
        // 将调用委托给原有的 call_tool() 方法。
        WikipediaMcpClient::call_tool(self, name, arguments).await
    }

}