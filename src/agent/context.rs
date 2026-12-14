//! Agent 的执行上下文
//! 
//! 执行上下文可以理解为一次对话过程
//! 执行上下文不跨会话，一次会话当中可能存在多个执行上下文
//! 和一个 Agent 对话的时候，只可能存在一个执行上下文
//! 所以可以看到执行上下文当中，拥有当前 Session 的所有权

use uuid::Uuid;

use crate::session::model::Session;

/// 执行上下文结构体
#[derive(Debug, Default)]
pub struct ExecutionContext {
    /// id
    pub execution_id: String,
    /// 记录当前执行到了第几步（经过了多少次迭代）
    pub current_step: usize,
    /// 最终结果
    /// 因为存在 `HITL` 所以可能还未生成
    pub final_result: Option<String>,
    /// 所属的会话 `Session`
    pub session: Session,
}

impl ExecutionContext {
    /// 新建一个上下文
    /// 需要传入 Session
    pub fn new(session: Session) -> Self {
        Self {
            execution_id: Uuid::new_v4().to_string(),
            current_step: 0,
            final_result: None,
            session,
        }
    }

    /// 迭代次数加 1
    pub fn increment_step(&mut self) {
        self.current_step += 1;
    }
}
