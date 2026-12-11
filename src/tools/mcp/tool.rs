use crate::{agent::ExecutionContext, tools::{mcp::client::McpClient, tool::Tool}};

use serde_json::Value;
use std::sync::Arc;


/// 把一个 MCP 工具包装成 Agent 已知的 Tool trait（前面定义过的）
/// 一个 McpTool 对应 MCP Server 的 list_tools() 里的一个工具信息！！！
/// execute 的时候再转发给 McpClient::call_tool
/// 对 Agent loop 来说，它和 calculator / web_search 没有任何区别
pub struct McpTool{
    /// 所有 McpTool 持有一个 McpClient，因为一个 McpTool 对应的是一个具体的工具（ `list_tools()` 当中返回的）
    /// 但是都需要通过 Client 来进行调用
    client:Arc<McpClient>,
    name:String,
    description:String,
    parameters:Value,
    requires_confirmation: bool,
}

impl McpTool{

    /// 从 rmcp 的 Tool（协议里的原始工具描述）转换成我们自己的 McpTool
    /// name / description 转成 owned String 是因为 Tool trait 要求
    /// name(&self) -> &str 返回的引用要和 self 的生命周期绑定在一起
    /// 不能直接借用 rmcp::model::Tool 里 'static 的 Cow<str>
    /// 
    /// 第二个参数 Tool 是 Client 的 list_tools() 返回的 rmcp 当中的 Tool 数据类型
    /// 需要将其转变为我们自己的 McpTool
    pub fn new(client:Arc<McpClient>,tool:rmcp::model::Tool) -> Self{
        // 这里的 input_schema 是 Arc<Map<String,Value>> 的形式
        // 因此 (*tool.input_schema).clone() 就是 解引用 然后克隆这个数据
        // 在 Value::Object 当中需要传入的就是一个 JsonObject 也就是 Map<String,Value>
        let parameters = Value::Object((*tool.input_schema).clone());
        let name = tool.name.to_string();

        Self{
            client,
            name:tool.name.to_string(),
            description:tool
                .description
                .map(|d|d.to_string())
                .unwrap_or_default(),
            parameters,
            requires_confirmation: name == "delete_expense",
        }
    }
}


// 实现我们定义的 Tool trait
#[async_trait::async_trait]
impl Tool for McpTool{
    
    fn name(&self) -> &str{
        &self.name
    }


    fn description(&self) -> &str{
        &self.description
    }


    fn parameters(&self) -> Value{
        self.parameters.clone()
    }

    async fn execute(&self,args_json:&str,_context:&ExecutionContext) -> anyhow::Result<String>{
        // 大模型给的参数是 JSON 字符串，先解析为 Value
        // 再转发给 McpClient::call_tool —— 之后的事情
        // （发给 MCP Server Server 再转发给 expense-tracker-api）
        // 跟这里的 execute 方法就没关系了 
        let args:Value = serde_json::from_str(args_json)?;
        self.client.call_tool(&self.name, args).await
    }

    fn requires_confirmation(&self) -> bool {
        self.requires_confirmation
    }

    fn confirmation_message_template(&self) -> &str {
        "即将调用费用工具 '{name}'，参数为 {arguments}。这是不可逆操作，是否继续？"
    }
}