//! 长期记忆管理器

use crate::{agent::event::{AgentEvent, ContentItem}, llm::ask::ask, memory::{prompt::{DUPLICATE_CHECK_PROMPT, TASK_MEMORY_EXTRACTION_PROMPT}, store::TaskMemoryStore, task_memory::{DuplicateCheckResult, TaskMemory}}, search::embedding::embed_text};



/// 相似度低于此值时,直接认定不重复,跳过 LLM 查重(需要用真实数据调)
const DUPLICATE_CANDIDATE_THRESHOLD: f32 = 0.8;
/// search() 只返回相似度不低于此值的记忆,避免无关记忆污染上下文
const SEARCH_MIN_SIMILARITY: f32 = 0.5;

/// 查重时最多取多少条近邻
const DUPLICATE_CHECK_TOP_K: usize = 3;
/// 工具结果在执行历史里最多保留的字符数
const TOOL_RESULT_PREVIEW_CHARS: usize = 500;


/// 长期记忆管理器
pub struct TaskMemoryManager {
    /// 记忆存储器
    store: TaskMemoryStore,
    /// 总结记忆的模型
    chat_model: String,
    /// 进行向量化的模型
    embedding_model: String,
}


impl TaskMemoryManager {

    /// 新建
    pub fn new(
        db_path: &str,
        chat_model: impl Into<String>,
        embedding_model: impl Into<String>,
    ) -> anyhow::Result<Self> {
        Ok(Self{
            store: TaskMemoryStore::open(db_path)?,
            chat_model: chat_model.into(),
            embedding_model: embedding_model.into()
        })
    }


    /// 提取并保存记忆。返回 Some(id) 表示已保存，返回 None 表示被跳过
    /// （提取失败、嵌入失败或重复）。记忆是辅助功能，这些情况不报错（不影响主流程）
    /// 
    /// 在这其中需要判重，也就是新生成的记忆是否和已有的记忆重复了！
    pub async fn save(&self, events: &[AgentEvent]) -> anyhow::Result<Option<String>>{
        
        // 首先得到执行历史
        let execution_history = Self::format_execution_history(events);

        // 调用大模型进行 提炼/总结
        // 得到新记忆
        let memory = match self.extract_memory(&execution_history).await {
            Ok(memory) => memory,
            Err(err) => {
                // 这里是 warn
                tracing::warn!("memory extraction failed: {err}");
                // 返回 Ok(None) 表示跳过保存这个环节了
                // 这个长期记忆保存只是辅助函数，不应该导致程序不再运行/报错
                return Ok(None);
            }
        };

        // 将 TaskMemory 进行向量化操作
        let embedding = match embed_text(&memory.to_embedding_text(), &self.embedding_model).await {
            Ok(embedding) => embedding,
            // 和前面逻辑一样
            Err(err) => {
                tracing::warn!("memory embedding failed: {err}");
                return Ok(None);
            }
        };


        // ====== 下面开始查重的逻辑 ====== 
        // 
        // 当前新记忆和以往的记忆计算相似度
        // 
        // 只取 TOP_K 个结果，返回的是最相似的结果
        // 如果最相似的结果都不那么相似，肯定是新记忆。这也是为什么采用 TOP_K 个结果的原因！
        // 
        // 如果相似度 >= 0.8 就让大模型再次判断是否重复
        // 如果相似度 < 0.8 那么就是新记忆，直接加入
        // ================================

        // 只有足够的相似度才值调用 LLM 
        // 让 LLM 判断是否重复了
        let candidates: Vec<TaskMemory> = self
            .store
            .query(&embedding, DUPLICATE_CHECK_TOP_K)?
            .into_iter()
            .filter(|(score,_)| *score >= DUPLICATE_CANDIDATE_THRESHOLD )
            .map(|(_,mem)| mem )
            .collect();

        // 有重复的，直接返回
        if !candidates.is_empty() && self.is_duplicate(&memory, &candidates).await {
            return Ok(None);
        }

        // 没有的话，就是有效的新记忆，入库
        let memory_id = uuid::Uuid::new_v4().to_string();
        self.store.add(&memory_id, &memory, &embedding)?;


        // 返回 id
        Ok(Some(memory_id))
    }


    /// 检索和当前 查询/输入 相似的 top_k 个结果
    /// 
    /// 再强调一次，查询 / 查重 的时候用的都是以 `task_summary` 为依据的
    /// 向量化的也是 `task_summary`
    /// 也就是根据 问题的描述 来判断是否存在相似记忆
    pub async fn search(&self, query: &str, top_k: usize) -> anyhow::Result<Vec<TaskMemory>> {
        let embedding = embed_text(query, &self.embedding_model).await?;
        Ok(
            self
                .store
                .query(&embedding, top_k)?
                .into_iter()
                .filter(|(score,_)| *score >= SEARCH_MIN_SIMILARITY ) // 只收集相似度得分得到大于 0.5 的结果 
                .map(|(_,mem)| mem)
                .collect()
        )
    }



    /// 调用大模型进行任务经验的 提炼/总结 
    /// 从而能够形成长期记忆
    /// 
    /// 也就是得到 TaskMemory
    async fn extract_memory(&self, execution_history: &str) -> anyhow::Result<TaskMemory> {
        let prompt = 
            TASK_MEMORY_EXTRACTION_PROMPT.replace("{execution_history}", execution_history);

        // 指定返回类型
        ask::<TaskMemory>(&self.chat_model, &prompt).await
    }

    /// 调用大模型检查是否重复
    /// 
    /// 得到 DuplicateCheckResult
    async fn is_duplicate(&self, new_memory: &TaskMemory, existing: &[TaskMemory]) -> bool {
        let existing_text = existing
            .iter()
            .map(Self::format_task_memory)
            .collect::<Vec<_>>()
            .join("\n");


        let prompt = DUPLICATE_CHECK_PROMPT
            .replace("{existing_memories}", &existing_text)
            .replace("{new_memory}", &Self::format_task_memory(new_memory));

        match ask::<DuplicateCheckResult>(&self.chat_model, &prompt).await {
            Ok(result) => result.is_duplication(),
            Err(err) => {
                tracing::warn!("duplicate check failed, proceeding to store: {err}");
                false
            }
        }

    }

    /// 将 TaskMemory 当中的内容格式化为字符串
    /// 方便模型阅读
    fn format_task_memory(mem: &TaskMemory) -> String {
        format!(
            "task_summary: {}, approach: {}, final_answer: {}, is_correct: {}",
            mem.task_summary, mem.approach, mem.final_answer, mem.is_correct
        )
    }


    /// 格式化执行历史的辅助函数
    /// 就是为了让大模型知道以前发生了什么，好让他能够进行 提炼/总结 经验/记忆
    /// 
    /// 在 执行上下文瘦身--总结 当中有类似的 有损预处理函数
    /// 
    /// 
    /// 这里我的想法是先不处理 reasoning_content 了，也就是不再将执行历史当中的思考链发给大模型了（因为这里的逻辑本来就是执行一次模型调用）
    fn format_execution_history(events: &[AgentEvent]) -> String {
        let mut lines = Vec::new();
        for event in events {
            for item in &event.content {
                match item {
                    ContentItem::Message(msg) => {
                        lines.push(format!("[{}]:{}",msg.role,msg.content))
                    },
                    ContentItem::ToolCall(tc) => {
                        lines.push(format!("[Tool Call]: {}({})",tc.name,tc.arguments));
                    },
                    ContentItem::ToolResult(tr)=>{
                        let preview: String = tr.content.chars().take(TOOL_RESULT_PREVIEW_CHARS).collect(); 
                        lines.push(format!("[Tool Result]: {} -> {preview}",tr.name));
                    }
                }
            }
        }

        lines.join("\n")
    }

}


#[cfg(test)]
mod memory_manager_tests {
    use crate::agent::event::{Message, ToolCall, ToolResult, ToolResultStatus};

    use super::*;

    #[test]
    fn format_execution_history_renders_all_content_kinds() {
        let events = vec![AgentEvent::new(
            "exec-1",
            "user",
            vec![
                ContentItem::Message(Message::new("user".to_string(), "帮我算一下".to_string(),None)),
                ContentItem::ToolCall(ToolCall {
                    tool_call_id: "call-1".to_string(),
                    name: "calculator".to_string(),
                    arguments: serde_json::json!({"expr": "1+1"}),
                    reasoning_content: Some("需要调用计算器来计算".to_string()),
                }),
                ContentItem::ToolResult(ToolResult::new(
                    "call-1".to_string(),
                    "calculator".to_string(),
                    ToolResultStatus::Success,
                    "2".to_string(),
                )),
            ],
        )];

        let text = TaskMemoryManager::format_execution_history(&events);

        assert!(text.contains("[user]: 帮我算一下"));
        assert!(text.contains("[Tool Call]: calculator("));
        assert!(text.contains("[Tool Result]: calculator -> 2"));
    }

    #[test]
    fn render_for_dedup_includes_final_answer() {
        let mem = TaskMemory {
            task_summary: "圆的面积".to_string(),
            approach: "π r²".to_string(),
            final_answer: "78.5".to_string(),
            is_correct: true,
            error_analysis: None,
        };
        let text = TaskMemoryManager::format_task_memory(&mem);
        assert!(text.contains("final_answer: 78.5"));
    }
}
