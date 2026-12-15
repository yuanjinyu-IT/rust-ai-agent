//! 任务完成后的回调函数
//! 
//! GenerateMemory --- 生成长期记忆

use crate::{agent::callback::after_task_callback::AfterTaskCallback, memory::memory_manager::TaskMemoryManager, session::model::Session};
use std::sync::Arc;


pub struct GenerateMemory {
    /// 依旧 Arc<Manager>
    memory_manager: Arc<TaskMemoryManager>,
}

impl GenerateMemory {
    
    pub fn new(memory_manager: Arc<TaskMemoryManager>) -> Self {
        Self { memory_manager }
    }
}

#[async_trait::async_trait]
impl AfterTaskCallback for GenerateMemory {
    async fn after_task_call(&self, session: &Session) {

        let events = &session.events;
        
        // save 返回的 id 貌似没用 🤔
        match self.memory_manager.save(events).await {
            Ok(res) => {
                match res {
                    Some(id) => tracing::info!("The long-term memory has been saved, the id is {id}"),
                    None => {} , // 为 None 的时候，不需要打印日志，因为已经在 save 函数打印过了
                }
            },
            Err(err) => {
                tracing::warn!("Generate long-term memory skippied caused by error: {err}");
            }
        };

    }
}