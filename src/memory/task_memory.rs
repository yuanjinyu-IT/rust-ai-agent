//! 长期记忆相关的结构体
//! 
//! 这里记忆的是解决问题的经验，自己在笔记当中说到过：也可以记忆人物画像/偏好
//! 不过这就取决于系统要实现的目标了
//! 这里以解题经验为例进行学习

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};


/// 任务完成之后，调用大模型输出本次可总结出来结构化记忆内容（经验）
/// 
/// 这里是不需要为了 结构体/字段 加上 description 的
/// 因为在 prompt.rs 当中已经解释过了
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TaskMemory {
    /// 任务描述
    /// 
    /// task_memory 会进行向量化 
    pub task_summary: String,
    /// 解决问题的方法
    pub approach: String,
    /// 最终答案
    pub final_answer: String,
    /// 本次结果是否正确
    pub is_correct: bool,
    /// 发生错误的时候分析
    pub error_analysis: Option<String>,
}

impl TaskMemory {
    
    /// 返回 task_summary 
    /// 会对其向量化然后存储起来
    pub fn to_embedding_text(&self) -> String {
        format!("Task: {}",self.task_summary)
    }
}


/// 记忆决策
/// 
/// 对于生成的一个 `TaskMemory` 进行何种操作
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")] // 重命名，大写形式
pub enum MemoryDesicion {
    Add,
    Skip,
}


/// 查重使用的辅助结构体
/// 
/// 每生成一个 `TaskMemory` 就进行一次检查，看看是跳过还是新增
/// 
/// 这里也不用加上 description 和上面同理
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DuplicateCheckResult {
    pub decision: MemoryDesicion,
    /// Explanation for the decision
    pub reason: String,
}

impl DuplicateCheckResult {
    /// 辅助函数，判断这个新的 `TaskMemory` 是不是重复的
    pub fn is_duplication(&self) -> bool {
        // 若决策为跳过，则代表重复了
        self.decision == MemoryDesicion::Skip
    }
}