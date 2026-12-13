//! MCP Client 的统一抽象层
//!
//! 通过 McpClient trait 统一管理不同类型的 MCP Client，
//! 屏蔽底层 Transport 的实现差异。
//!
//! 目前支持：
//! - ExpenseMcpClient：stdio
//! - WikiMcpClient：Streamable HTTP
//!
//! 不修改原有 Client 的实现，而是通过方法委托的方式，
//! 将已有的 Client 接入统一接口。


use rmcp::model::Tool;
use serde_json::Value;


// ==================== 公共 Trait ====================


/// 所有 MCP Client 需要遵守的统一接口
///
/// Send：允许 Client 的所有权在线程之间转移。
/// Sync：允许多个线程安全地共享 Client 的不可变引用。
///
/// 这两个约束便于之后在 Tokio 多线程异步环境中使用。
#[async_trait::async_trait]
pub trait McpClient: Send + Sync {
    /// 获取 Client 的标识名称
    ///
    /// 用于 Agent 区分不同的 MCP Client。
    /// 这是应用层定义的名称，不是 MCP 协议中的工具名称。
    fn name(&self) -> &'static str;

    /// 建立与 MCP Server 的连接
    ///
    /// Self 表示具体实现该 trait 的类型。
    ///
    /// Self: Sized 表示该方法只能通过具体类型调用，
    /// 不参与 Trait Object 的动态分发。
    async fn connect() -> anyhow::Result<Self>
    where
        Self: Sized;

    
    /// 获取 MCP Server 提供的工具列表
    async fn list_tools(&self) -> anyhow::Result<Vec<Tool>>;


    /// 根据工具名称和 JSON 参数调用对应的 MCP 工具
    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> anyhow::Result<String>;
}