//! 工具调用前的回调函数
//! 
//! 在这里定义通用 trait

use async_openai::types::chat::ChatCompletionMessageToolCall;

use crate::agent::context::ExecutionContext;

pub mod approval_callback;


#[async_trait::async_trait]
pub trait BeforeToolCallback: Send + Sync {
    /// 执行工具调用前的回调
    /// 
    /// tool_call 参数直接用 &ChatCompletionMessageToolCall
    /// 方便一点，有 id 有 function:FunctionCall
    /// 返回类型为 Option<String>
    /// 
    /// Some(String) 表示回调函数返回的信息
    /// None 则表示回调函数未生效
    async fn call(
        &self,
        context: &ExecutionContext,
        tool_call: &ChatCompletionMessageToolCall,
    ) -> Option<String>;
}
