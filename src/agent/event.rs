//! Agent 执行过程当中的事件

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;


/// 事件结构体
#[derive(Debug, Clone)]
pub struct AgentEvent {
    /// 事件 id
    pub id: String,
    /// 所属的执行上下文
    pub execution_id: String,
    /// 时间戳
    /// 
    /// 这里的 Utc 代表时区，即为世界统一时间2
    pub timestamp: chrono::DateTime<Utc>,
    /// 作者
    /// 
    /// 我觉得目前的代码实现当中，关于 `author` 这一块儿的区分做的不好，暂时不管
    pub author: String,
    /// 事件内容
    pub content: Vec<ContentItem>,
}


impl AgentEvent {
    /// 新建一个事件的关联函数
    pub fn new(
        execution_id: impl Into<String>,
        author: impl Into<String>,
        content: Vec<ContentItem>,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            execution_id: execution_id.into(),
            timestamp: chrono::Utc::now(),
            author: author.into(),
            content,
        }
    }
}





/// 会话中的一个内容单元，可能是一条消息、一次工具调用、或一次工具结果。
///
/// # 序列化格式（internally tagged）
///
/// 使用 `#[serde(tag = "type")]`，变体名（经 `rename_all = "snake_case"`
/// 转换后）会作为 JSON 对象内的 `"type"` 字段，变体自身的字段则平铺在同一层：
///
/// ```json
/// // ContentItem::Message(msg)
/// { "type": "message", "role": "user", "content": "hi" }
///
/// // ContentItem::ToolCall(call)
/// { "type": "tool_call", "id": "call_1", "name": "search", "arguments": "..." }
/// ```
///
/// 对比 serde 默认的 externally tagged 风格（`{ "Message": { ... } }`），
/// 这种扁平结构更贴近常见 API 的 `{ "type": "...", ... }` 约定，
/// 也更方便下游按 `type` 分流处理。
/// 
/// --- 
///
/// # 约束
///
/// internally tagged 要求每个变体的负载是 **struct 或 map**（newtype 包裹 struct
/// 亦可）。不能用于 tuple variant（如 `Count(u32)`），否则 derive 时会报错。
/// 
/// --- 
///
/// # 反序列化
///
/// 收到 `{"type": "tool_result", ...}` 时会根据 `"type"` 的值构造
/// `ContentItem::ToolResult`；未知的 `"type"` 值会反序列化失败。
/// 
/// --- 
/// 
/// # 为什么这样做？
/// 
/// 我觉得这么做就是为了便于调试吧，比较直观。因为这个类型也不在网络上传递啊
/// 只是项目当中的辅助类型。不过刚好学习一下 `serde` 和 `Json` 知识
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentItem {
    /// 普通对话消息（user / assistant）。
    Message(Message),

    /// 模型发起的工具调用。
    ToolCall(ToolCall),

    /// 工具执行后回填给模型的结果。
    ToolResult(ToolResult),
}


/// Message 结构体
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
    /// 为了适配 DeepSeek 调用而加上的可选字段
    /// 如果为 None 不进行序列化/反序列化
    /// 这样应该可以适配不同类型的API？
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
}


impl Message {
    pub fn new(role: String, content: String, reasoning_content: Option<String>) -> Self {
        Self { role, content, reasoning_content}
    }
}


/// ToolCall 结构体
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolCall {
    pub tool_call_id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    /// 为了适配 DeepSeek 调用而加上的可选字段
    /// 如果为 None 不进行序列化/反序列化
    /// 这样应该可以适配不同类型的API？
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>, 
}

impl ToolCall {
    pub fn new(tool_call_id: String, name: String, arguments: serde_json::Value, reasoning_content: Option<String>) -> Self {
        Self {
            tool_call_id,
            name,
            arguments,
            reasoning_content,
        }
    }
}


/// ToolResult 结构体
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolResult {
    pub tool_call_id: String,
    pub name: String,
    pub status: ToolResultStatus,
    pub content: String,
}

impl ToolResult {
    pub fn new(
        tool_call_id: String,
        name: String,
        status: ToolResultStatus,
        content: String,
    ) -> Self {
        Self {
            tool_call_id,
            name,
            status,
            content,
        }
    }
}


#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "snake_case")]
pub enum ToolResultStatus {
    Success,
    Error,
}
