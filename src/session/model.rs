//! Session 会话数据类型

use std::collections::HashMap;

use chrono::Utc;

use crate::agent::{event::AgentEvent, tool_confirmation::PendingToolCall};

/// 会话结构体
#[derive(Clone, Debug, Default)]
pub struct Session {
    /// 唯一 id
    pub session_id: String,
    /// 所属的用户 id
    pub user_id: Option<String>,
    /// 事件列表
    /// ！放在 Session 当中是合理的！
    pub events: Vec<AgentEvent>,
    /// 共享状态
    /// ！放在 Session 当中是合理的！
    pub state: State,
    /// 创建时间戳
    pub created_at: chrono::DateTime<Utc>,
    /// 更新时间戳
    pub updated_at: chrono::DateTime<Utc>,
    /// 工具调用请求审批
    /// **我觉得放在 Session 当中确实合理**
    /// 因为 `HITL` 是需要跨 run 的
    /// 也就是横跨执行上下文
    pub pending_tool_calls: Vec<PendingToolCall>,
}

impl Session {
    /// 新建一个 Session
    pub fn new(session_id: String, user_id: Option<String>) -> Self {
        let now = Utc::now();
        Session {
            session_id,
            user_id,
            events: Vec::new(),
            state: HashMap::new(),
            created_at: now,
            updated_at: now,
            pending_tool_calls: Vec::new(),
        }
    }

    /// 添加一个事件
    pub fn add_event(&mut self, event: AgentEvent) {
        self.events.push(event);
    }

    /// 添加一个工具调用请求审批
    pub fn add_pending_tool_call(&mut self, pending_tool_call: PendingToolCall) {
        self.pending_tool_calls.push(pending_tool_call);
    }
}

/// 使用 Value 就是为了存放任意类型的数据
pub type State = HashMap<String, serde_json::Value>;
