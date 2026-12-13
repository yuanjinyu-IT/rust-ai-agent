//! expense_mcp_server 对应的 MCP Client
//! 使用 stdio 进行 Transport

use tokio::process::Command;

use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, Tool},
    service::RunningService,
    transport::{ConfigureCommandExt, TokioChildProcess},
};

use crate::tool::mcp::client::McpClient;
use serde_json::Value;

/// ExpenseMcpClient 本体
pub struct ExpenseMcpClient {
    // 存储 service
    service: RunningService<RoleClient, ()>,
}

impl ExpenseMcpClient {
    /// 连接 Server 端
    pub async fn connect() -> anyhow::Result<Self> {
        // 这是仿照 rmcp 官方文档当中的写法

        // 使用 ().serve() 的方式来启动 MCP Server 端，并且返回一个 RunningService<RoleClient, ()>
        // 使用 stdio 的方式通信
        let service = ()
            .serve(TokioChildProcess::new(Command::new("cargo").configure(
                |cmd| {
                    cmd.args(["run", "--quiet", "--bin", "expense_mcp_server"]);
                },
            ))?)
            .await?;

        Ok(Self { service })
    }

    /// 获取工具列表
    /// 返回的 Tool 是 rmcp 当中的 Tool
    pub async fn list_tools(&self) -> anyhow::Result<Vec<Tool>> {
        // 使用 RunningService<RoleClient, ()> 提供的方法来获取工具列表
        let result = self.service.list_tools(Default::default()).await?;

        Ok(result.tools)
    }

    /// 调用 MCP 工具
    pub async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> anyhow::Result<String> {
        // 获取工具所需的参数
        // 使用 rmcp 提供的 CallToolRequestParams::new(工具名称) 的方式得到对应工具所需的参数结构
        // 并利用 .with_arguments() 的方式传入对应参数（应该是会自动完成反序列化，因此只用传入 JsonObject 即可）
        let params = CallToolRequestParams::new(name.to_string())
            .with_arguments(arguments.as_object().cloned().unwrap_or_default());

        // 应该是根据工具参数就能找到对应的工具了
        // 还是 rmcp 当中的 service 提供的方法
        let result = self.service.call_tool(params).await?;

        // rmcp::CallToolResult 当中的 content 是 rmcp::ContentBlock
        // 因此需要进行一下类型转换
        // 这里的 ContentBlock 肯定是和 MCP 协议的设计是有关的！
        let text = result
            .content
            .iter()
            .filter_map(|block| block.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");

        Ok(text)
    }
}



#[async_trait::async_trait]
impl McpClient for ExpenseMcpClient {
    
    fn name(&self) -> &'static str {
        "expense"
    }

    async fn connect() -> anyhow::Result<Self> {
        // 调用原有的 connect() 关联函数。
        // 其内部仍然使用 stdio 启动 MCP Server 子进程。
        ExpenseMcpClient::connect().await
    }

    async fn list_tools(&self) -> anyhow::Result<Vec<Tool>> {
        // 将调用委托给原有的 list_tools() 方法。
        ExpenseMcpClient::list_tools(self).await
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> anyhow::Result<String> {
        // 将调用委托给原有的 call_tool() 方法。
        ExpenseMcpClient::call_tool(self, name, arguments).await
    }

}