//! 工具调用后的回调函数
//! 
//! 在这里定义通用 trait

use async_openai::types::chat::ChatCompletionMessageToolCall;

use crate::agent::context::ExecutionContext;

pub mod search_compressor;

#[async_trait::async_trait]
pub trait AfterToolCallback: Send + Sync {
    /// 和 `BeforeToolCallback` 相比，额外加入了 tool_result: &str
    /// 因为工具调用后的回调函数就是为了修改工具调用的结果的
    /// 因此传入工具执行后的返回值
    async fn call(
        &self,
        context: &ExecutionContext,
        tool_call: &ChatCompletionMessageToolCall,
        tool_result: &str,
    ) -> Option<String>;
}
