//! 任务完成后的回调函数
//! 
//! 在这里定义通用 trait


use crate::session::model::Session;

pub mod generate_memory;




#[async_trait::async_trait]
pub trait AfterTaskCallback: Send + Sync {
    async fn after_task_call(&self, session: &Session);
}