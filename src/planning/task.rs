//! 为了实现任务规划，而定义的任务结构体相关内容

use std::fmt::Display;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};


/// 任务结构体
/// 
/// 用于计划任务
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Task {
    /// 任务的内容/描述
    pub content: String,
    /// 任务执行状态
    pub status: TaskStatus,
}


impl Display for Task {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status {
            // 任务未执行的格式化方式
            TaskStatus::Pending => write!(f, "[ ]  {}",self.content),
            // 任务将要/正在执行的格式化方式
            TaskStatus::InProgress => write!(f, "[>] **{}**",self.content),
            // 任务已完成的格式化方式
            TaskStatus::Completed => write!(f, "[x] ~~{}~~",self.content),
        }
    }
}






#[derive(Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// 任务未执行
    Pending,
    /// 任务 将要/正在 执行
    InProgress,
    /// 任务完成
    Completed,
}
