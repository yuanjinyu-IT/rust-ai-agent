#![allow(unused)] // 加上这个过程宏，省的报异常

//! 定义自己的 Tool trait
//! 进行统一

use async_openai::types::chat::{ChatCompletionTool, ChatCompletionTools, FunctionObjectArgs};
use std::collections::HashMap;
use std::sync::Arc;

use crate::{
    agent::ExecutionContext, tool::{
        calculator::CalculatorTool, failing_tools::AlwaysFailingWikipediaTool, file::{
            create::CreateFileTool, delete::DeleteFileTool, list::ListFilesTool, read::ReadFileTool, read_media::ReadMediaTool, unzip::UnzipFileTool,
        }, mcp::{
            expense_client::ExpenseMcpClient, mcp_tool::McpTool,
            wikipedia_client::WikipediaMcpClient,
        }, planning::CreateTasksTool, reflection::ReflectionTool, web_search::WebSearchTool,
    },
};


pub mod calculator;
pub mod file;
pub mod final_answer;
pub mod mcp;
pub mod web_search;
pub mod memory_tool;
pub mod planning;
pub mod reflection;
pub mod failing_tools;


/// 定义工具 trait
/// 异步 trait 可以加载异步方法
///
/// 为了可以将 `trait object` 放置在 `Arc` 当中多线程使用
/// 因此需要其实现 `Send + Sync` trait
///
/// trait 当中的方法和 trait 有一样的的可见性，不能单独为 trait 当中的方法写 pub ...
#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    // =================================
    // 常规工具定义
    // =================================

    /// 工具名称
    fn name(&self) -> &str;

    /// 工具描述
    fn description(&self) -> &str;

    /// 工具参数
    ///
    /// 使用 Value 可以包含任意数据类型
    fn parameters(&self) -> serde_json::Value;

    /// 工具的定义
    /// 返回：ChatCompletionTools 这样才能传入工具定义，让大模型调用
    /// 符合 async_openai 库的使用方式
    fn definition(&self) -> anyhow::Result<ChatCompletionTools> {
        // 函数对象
        let function = FunctionObjectArgs::default()
            .name(self.name())
            .description(self.description())
            .parameters(self.parameters())
            .build()
            .map_err(|e| {
                anyhow::anyhow!("Failed to build tool definition for {} : {e}", self.name())
            })?;

        // ChatCompletionTools 属于是符合 API 规范的外层定义，是一个枚举类型，有 Function 和 Custom 两个变体
        // Function 变体，里面的工具类型是 ChatCompletionTool
        Ok(ChatCompletionTools::Function(ChatCompletionTool {
            function,
        }))
    }

    /// 执行工具
    ///
    /// 需要参数 和 执行上下文
    /// 参数是由大模型发过来的，因此是 &str 字符串
    async fn execute(&self, args_json: &str, context: &ExecutionContext) -> anyhow::Result<String>;

    // =========================================
    // 实现 HITL(异步人工审批) 逻辑，需要的三个方法
    // =========================================

    /// 当前工具是否需要人工审批
    fn requires_confirmation(&self) -> bool;

    /// 请求审批的消息模板
    fn confirmation_message_template(&self) -> &str {
        "The agent wants to execute '{name}' with arguments: {arguments}. Do you approve?"
    }

    /// 得到具体的请求审批消息
    ///
    /// 这里的 arguments 是 Value 类型，是因为拿到大模型请求调用的参数之后，第一件事情就是将其从 String -> Value
    /// 这样的话，就可以承载全部的数据类型
    fn get_confirmation_message(&self, arguments: &serde_json::Value) -> String {
        self.confirmation_message_template()
            .replace("{name}", self.name())
            .replace("{arguments}", &arguments.to_string())
    }
}

// 是可以并发调用的，因为你的 Tool 是能 Send + Sync 的
pub type ToolBox = HashMap<String, Box<dyn Tool>>;

pub async fn build_toolbox() -> anyhow::Result<ToolBox> {
    // 组装工具

    // 计算器、网络搜索、文件相关工具
    let mut tools: Vec<Box<dyn Tool>> = vec![
        Box::new(CalculatorTool),
        Box::new(WebSearchTool),
        Box::new(UnzipFileTool),
        Box::new(ListFilesTool),
        Box::new(DeleteFileTool),
        Box::new(ReadFileTool),
        Box::new(ReadMediaTool),
        Box::new(CreateFileTool),
        Box::new(CreateTasksTool),
        Box::new(ReflectionTool),

        Box::new(AlwaysFailingWikipediaTool), // 一定会失败的工具
    ];


    // ====== MCP 工具，在需要用到的场景再加入吧 ====== 

    // // expense mcp 工具
    // let expense_mcp_client = Arc::new(ExpenseMcpClient::connect().await?);
    // for tool in expense_mcp_client.list_tools().await? {
    //     tools.push(Box::new(McpTool::new(expense_mcp_client.clone(), tool)));
    // }

    // // wikipedia mcp 工具
    // let wikipedia_mcp_client = Arc::new(WikipediaMcpClient::connect().await?);

    // for tool in wikipedia_mcp_client.list_tools().await? {
    //     tools.push(Box::new(McpTool::new(wikipedia_mcp_client.clone(), tool)));
    // }

    Ok(tools
        .into_iter()
        .map(|t| (t.name().to_owned(), t))
        .collect())
}
