//! 将 rcmp::Tool 转换为我们自己的 Tool
//!
//! 对于 Agent 来说，一个 MCP Server 当中的函数就是一个工具
//! Agent 不需要也不应该知道具体调用方式
//! 因此我们在这里进行一个封装

use crate::{agent::ExecutionContext, tool::{Tool, mcp::client::McpClient}};
use serde_json::Value;
use std::sync::Arc;



/// 统一的 MCP 工具
pub struct McpTool {
    /// 持有对应的 MCP Client 
    client: Arc<dyn McpClient>,
    /// 工具名称
    name: String,
    /// 工具描述
    description: String,
    /// 工具参数
    parameters: Value,
}

impl McpTool {
    /// 创建一个 McpTool 
    pub fn new(client: Arc<dyn McpClient>, tool: rmcp::model::Tool) -> Self {
        let parameters = serde_json::Value::Object((*tool.input_schema).clone());
        let name = tool.name.to_string();
        let description = tool.description.map(|d|d.to_string()).unwrap_or_default();

        Self {
            client,
            name,
            description,
            parameters,
        }
    }
}


#[async_trait::async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters(&self) -> serde_json::Value {
        self.parameters.clone()
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: serde_json::Value = serde_json::from_str(args_json)?;
        self.client.call_tool(&self.name, args).await
    }
}