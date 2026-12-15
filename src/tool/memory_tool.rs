//! 召回历史记忆工具
//!
//! 复用已经写好的 `TaskMemoryManager` 来实现
//!
//! ---
//! 
//! ## 注意
//! - 这里只有 `search` 的逻辑
//! - 模型主动调用长期记忆工具来获取已有的历史记忆/经验，相当于是模型自己构造 query（输入/查询参数）
//! 
//! 
//! 这个工具貌似在 主函数当中加入到工具箱当中更好，因为需要传入 TaskMemoryManager


use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

use crate::{
    agent::ExecutionContext,
    memory::{memory_manager::TaskMemoryManager, task_memory::TaskMemory},
    tool::Tool,
};

/// 每次召回返回的记录条数
const RECALL_TOP_K: usize = 3;

/// 召回历史记忆工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the recall_memory tool (long-term memory lookup).")]
pub struct RecallArgs {
    /// 问题的描述
    /// 通过问题描述来检索长期记忆
    #[schemars(
        description = "A short, neutral description of the question to look up. \
            Describe what the user asked — the problem itself, not the answer or the method used. \
            This query is embedded and matched against stored task summaries, so wording similar to \
            the original question gives the best results."
    )]
    pub query: String,
}

/// 召回长期记忆的工具
pub struct RecallMemoryTool {
    /// 共享一个长期记忆管理器
    memory_manager: Arc<TaskMemoryManager>,
}

impl RecallMemoryTool {
    /// 新建
    pub fn new(memory_manager: Arc<TaskMemoryManager>) -> Self {
        Self { memory_manager }
    }

    /// 格式化已有的长期记忆s
    pub fn format_memories(memries: &[TaskMemory]) -> String {
        memries
            .iter()
            .enumerate()
            .map(|(i, mem)| {
                let status = if mem.is_correct {
                    "correct"
                } else {
                    "incorrect"
                };

                let mut text = format!(
                    "[record {}]\n- problem: {}\n- approach: {}\n- answer: {}\n- outcome: {}",
                    i + 1,
                    mem.task_summary,
                    mem.approach,
                    mem.final_answer,
                    status,
                );

                if !mem.is_correct
                    && let Some(analysis) = &mem.error_analysis
                {
                    text.push_str(&format!("\n- error analysis: {analysis}"));
                }
                text
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[async_trait::async_trait]
impl Tool for RecallMemoryTool {
    fn name(&self) -> &str {
        "recall_memory"
    }


    fn description(&self) -> &str {
        "Search past problem-solving records (long-term memory) by a description of the problem. \
        Returns up to 3 most similar records; each record includes the problem, the approach used, \
        the final answer, and whether it was correct — plus, for incorrect records, an analysis of \
        what went wrong. \
        Call this before solving a new problem to reuse successful approaches and avoid repeating \
        past mistakes."
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(RecallArgs))
            .expect("Failed to serialize RecallArgs schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: RecallArgs = serde_json::from_str(args_json).map_err(|e| {
            anyhow::anyhow!("invalid arguments, expected {{\"query\": string}}: {e}")
        })?;

        // 防御编程
        let query = args.query.trim();
        if query.is_empty() {
            return Err(anyhow::anyhow!("argument `query` must not be empty"));
        }

        // 找到结果
        let memories = self.memory_manager.search(query, RECALL_TOP_K).await?;

        if memories.is_empty() {
            return Ok("No similar past records found.".to_string());
        }

        // 拼接结果返回
        Ok(Self::format_memories(&memories))
    }
}


#[cfg(test)]
mod recall_memory_tests {
    use super::*;

    fn memory(is_correct: bool, error_analysis: Option<&str>) -> TaskMemory {
        TaskMemory {
            task_summary: "圆的面积".to_string(),
            approach: "π r²".to_string(),
            final_answer: "78.5".to_string(),
            is_correct,
            error_analysis: error_analysis.map(str::to_string),
        }
    }

    #[test]
    fn incorrect_record_includes_error_analysis() {
        let text = RecallMemoryTool::format_memories(&[memory(false, Some("把直径当成了半径"))]);

        assert!(text.contains("outcome: incorrect"));
        assert!(text.contains("error analysis: 把直径当成了半径"));
    }

    #[test]
    fn correct_record_omits_error_analysis() {
        let text = RecallMemoryTool::format_memories(&[memory(true, None)]);

        assert!(text.contains("outcome: correct"));
        assert!(!text.contains("error analysis"));
    }

    #[test]
    fn records_are_numbered_and_separated() {
        let text = RecallMemoryTool::format_memories(&[memory(true, None), memory(true, None)]);

        assert!(text.contains("[record 1]"));
        assert!(text.contains("[record 2]"));
    }

    #[test]
    fn args_without_query_fail_to_parse() {
        assert!(serde_json::from_str::<RecallArgs>("{}").is_err());
    }
}