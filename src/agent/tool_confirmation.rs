//! 工具调用请求 审批 和 审批结果


use async_openai::types::chat::ChatCompletionMessageToolCall;
use serde::{Deserialize, Serialize};

/// 工具调用请求审批
#[derive(Debug, Deserialize, Clone)]
pub struct PendingToolCall {
    /// 工具调用请求
    /// 这里直接使用了 `async_openai` 当中的 `ChatCompletionMessageToolCall` 
    /// 其实也还行，比较方便只能说
    /// 有 id、name、arguments
    /// 构造的时候也方便 
    pub tool_call: ChatCompletionMessageToolCall,
    /// 确认消息
    pub confirmation_message: String,
}

impl PendingToolCall {
    /// 新建
    pub fn new(tool_call: ChatCompletionMessageToolCall, confirmation_message: String) -> Self {
        Self {
            tool_call,
            confirmation_message,
        }
    }
}

/// 工具调用请求审批结果
#[derive(Debug, Serialize, Deserialize)]
pub struct ToolConfirmation {
    /// 工具调用 id
    pub tool_call_id: String,
    /// 拒绝原因
    pub reason: Option<String>,
    /// 是否批准
    pub approved: bool,
    /// 修改参数
    pub modified_arguments: Option<ToolArguments>,
}

/// 这里的 Value 也是为了存放任意类型数据
pub type ToolArguments = serde_json::Map<String, serde_json::Value>;
