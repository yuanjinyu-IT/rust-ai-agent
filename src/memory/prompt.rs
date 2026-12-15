//! 和长期记忆相关的提示词
//! 
//! 实现 长期记忆的 思路其实和 上下文瘦身--总结 的思路是类似的
//! 都是调用大模型进行总结，给出一段文本。只不过是前者还需要使用数据库的方式来存储生成的记忆，后者只是作为系统提示词存在于对话当中了



/// 用于让大模型给出 `TaskMemory` 的提示词模板
/// 也就是让模型对本次任务执行给出结构化的总结结果
pub const TASK_MEMORY_EXTRACTION_PROMPT: &str = r#"You are analyzing an agent's problem-solving record to extract a learning record.

Analyze the following execution history:

<execution_history>
{execution_history}
</execution_history>

Fill in each field precisely:
- task_summary: a short, neutral description of what the user asked — the problem itself, not the outcome.
- approach: only the method/formula/tool the agent actually used to attempt the problem. Do not describe your own analysis process, and do not mention whether it succeeded or failed here.
- final_answer: the answer the agent actually gave (or the corrected answer, if the user provided one).
- is_correct: true only if the agent's answer was correct; false if the agent made a mistake, even if it was later corrected.
- error_analysis: if is_correct is false, explain concretely what went wrong (e.g. used the wrong formula, misread the input) — this field must not be empty when is_correct is false. If is_correct is true, leave this field null.
"#;

/// 让模型判断是否重复的提示词模板
/// 本轮新生成的 `TaskMemory` 是否和已有的重复？为什么？
pub const DUPLICATE_CHECK_PROMPT: &str = r#"Compare the new memory against existing memories to determine if it's a duplicate.

Existing memories:
{existing_memories}

New memory:
{new_memory}

Decide:
- ADD: This is new information that should be stored
- SKIP: Similar information already exists, no need to store

Judgment criteria:
- Same problem with different approach or different result counts as new information
- Same problem with same approach and same result is a duplicate

Give your decision and a brief reason.
"#;