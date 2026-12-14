//! 上下文瘦身 -- 总结上下文
//!
//! 调用大模型对已有的部分 ContentItem 进行总结
//! 
//! 重构之后发生的代码变动：
//! 对于需要保留的后半部分进行了检查，如果存在 ToolResult 但是不存在对应的 ToolCall
//! 那么就将其补上
//! 
//! --- 
//! 
//! 其实还是和以前一样的逻辑！找到一个地方可以满足，在这个位置之后的内容 ToolCall 和 ToolResult 可以对应上！！！
//! 核心逻辑其实和以前一样的！！！只不过是实现方式变了
//! 
//! --- 
//! 
//! 我在 `act.rs` 当中说了，收集 ContentItem 的方式发生改变了，即便是发生了并发工具调用，依旧是一个 ToolCall 一个 ToolResult 的形式。
//! 相当于 Vec<ContentItem> 当中只有一个元素。不过带来的好处就是，当发生并发工具调用的时候，不管是 总结 还是 滑动窗口，都可以发挥作用了！




use std::collections::HashSet;
use async_openai::types::chat::{
    ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestUserMessageArgs,
    CreateChatCompletionRequestArgs,
};
use serde_json::Value;

use crate::{
    agent::{
        callback::before_llm_callback::context_optimizer::{ContextOptimizer, count_token},
        event::ContentItem,
    },
    llm::llm_request::LlmRequest,
    session::model::Session,
};

const SUMMARIZATION_PROMPT: &str = "You are summarizing an AI agent's work-in-progress \
history. Given the execution history below, write a short, structured summary covering: \
1) key findings so far, 2) tools that were called, 3) what remains to be done. \
Be concise — a few sentences is enough.\n\nExecution history:\n{history}";

/// 直接为 ContextOptimizer 实现方法
/// 避免重复构造结构体
/// 没毛
impl ContextOptimizer {
    /// 总结上下文函数的本体
    ///
    /// 需要利用 State 来存储和 总结 有关的数据
    /// 分别是 `last_summary_idx` 和 `context_summary`
    /// 因此使用了 Session
    pub async fn summarize(
        &self,
        session: &mut Session,
        llm_request: &mut LlmRequest,
    ) -> anyhow::Result<()> {
        let token_count_before = count_token(&self.model, llm_request);

        if token_count_before < self.token_threshold {
            return Ok(());
        }

        tracing::info!(
            "ContextOptimizer: {} tokens >= threshold {}, summarizing",
            token_count_before,
            self.token_threshold
        );

        // 当前的内容数小于等于需要保留的数目
        // 因此不总结
        if llm_request.contents.len() <= self.summarization_keep_recent {
            return Ok(());
        }

        // 找到用户第一次发话的地方
        let user_message_idx = llm_request
            .contents
            .iter()
            .enumerate()
            .find_map(|(i, c)| {
                if let ContentItem::Message(msg) = c
                    && msg.role == "user"
                {
                    Some(i)
                } else {
                    None
                }
            })
            .unwrap_or(0); // 找不到就是 0

        // 必须要保留的部分
        let preserved_start = llm_request.contents[..=user_message_idx].to_vec();

        // 从剩下的部分进行总结
        let remaining = &llm_request.contents[user_message_idx + 1..];
        // 剩下的部分大于需要保留的条目数
        if remaining.len() > self.summarization_keep_recent {
            // 拿到上一次总结到的地方
            // 注意，这里是 Option
            let last_summary_idx = session
                .state
                .get("last_summary_idx")
                .and_then(Value::as_u64) // 先转为 u64
                .and_then(|v| usize::try_from(v).ok()); // 再转为 uszie（可能是 serde_json 当中没有 usize）

            // 计算本次需要总结到的地方
            // 这个 end 索引对应的位置不总结，因为索引是从 0 开始的
            let summarization_end = llm_request.contents.len() - self.summarization_keep_recent;

            // 计算本次总结开始的地方
            // 要么是 user_message_idx + 1
            // 要么是上一次总结到的地方 + 1
            // 使用 map_or() 方便处理 last_summary_idx 这个 Option
            let summarization_start = last_summary_idx.map_or(user_message_idx + 1, |idx| idx + 1);

            // 防御性处理
            if summarization_end <= summarization_start {
                return Ok(());
            }

            // 得到本次需要总结的序列和文本
            let to_summarize = &llm_request.contents[summarization_start..summarization_end];
            let history_text = format_history(to_summarize);

            tracing::info!(
                "ContextOptimizer: summarizing {} items (indexes {}..={})",
                to_summarize.len(),
                summarization_start,
                summarization_end - 1 // 这里我觉得减一，在打印日志的时候，就左闭右闭了
            );

            // 总结后的内容
            let new_summary_chunk = self.generate_summary(&history_text).await?;

            tracing::info!(
                "ContextOptimizer: summarization completed, generated {} chars",
                new_summary_chunk.len()
            );

            // 将以往总结的内容和当前总结的内容拼接
            let existing_summary = session
                .state
                .get("context_summary")
                .and_then(Value::as_str)
                .map(str::to_string);

            let full_summary = match existing_summary {
                Some(prev) => format!("{prev}\n\n{new_summary_chunk}"),
                None => new_summary_chunk,
            };

            // 将全部的总结内容加入 LlmRequest 当中
            // 作为系统提示词
            llm_request
                .append_instruction(format!("[Summary of earlier progress]\n\n{full_summary}"));

            // 修改 State
            session.state.insert(
                "last_summary_idx".to_owned(),
                Value::from((summarization_end - 1) as u64),
            );
            session.state.insert(
                "context_summary".to_owned(),
                Value::String(full_summary.clone()),
            );

            tracing::info!(
                "ContextOptimizer: summary stored, last_summary_idx={}, total_summary_chars={}",
                summarization_end - 1,
                full_summary.len()
            );

            // ======================================
            // 接下来是本次重构修改的代码
            //
            // 判断：需要保留下来的后半部分当中的 ToolCall 有没有对应的 ToolResult
            // 如果没有的话，就从完整的记录当中取出来
            // 如果有，就不用动了！
            //
            // 滑窗当中是同样的逻辑！
            // ======================================

            // 需要保留的后半部分
            let preserved_end = llm_request.contents[summarization_end..].to_vec();

            // 收集后半部分当中的 ToolCall 的 id
            let tool_call_ids: HashSet<&str> = preserved_end
                .iter()
                .filter_map(|ci| {
                    if let ContentItem::ToolCall(tc) = ci {
                        Some(tc.tool_call_id.as_str())
                    } else {
                        None
                    }
                })
                .collect();

            // 后半部分当中没有对应 ToolCall 的 ToolResult 的 id！
            let orphan_tool_result_ids: Vec<&str> = preserved_end
                .iter()
                .filter_map(|ci| {
                    if let ContentItem::ToolResult(tr) = ci
                        && !tool_call_ids.contains(&tr.tool_call_id.as_str())
                    {
                        Some(tr.tool_call_id.as_str())
                    } else {
                        None
                    }
                })
                .collect();

            // 从 session 当中收集缺失的 ToolCall
            let tool_calls: Vec<ContentItem> = session
                .events
                .iter()
                .flat_map(|ev|ev.content.iter())
                .filter(|&ci| {
                    // 是 ToolCall 且 id 存在于前面的 orphan_tool_result_ids 当中（也就是缺失的 ToolCall 集合）
                    matches!(ci, ContentItem::ToolCall(tc) if orphan_tool_result_ids.contains(&tc.tool_call_id.as_str()))
                })
                .cloned() // 对一个迭代器的克隆（克隆迭代器当中的每个元素）
                .collect();

            // 将 preserved_start、tool_calls、preserved_end 链起来返回
            llm_request.contents = preserved_start
                .into_iter()
                .chain(tool_calls)
                .chain(preserved_end)
                .collect();
        }

        // 剩下的部分小于需要保留的部分，直接返回
        Ok(())
    }

    /// 调用大模型进行总结
    async fn generate_summary(&self, history: &str) -> anyhow::Result<String> {
        let client = async_openai::Client::new();
        let request = CreateChatCompletionRequestArgs::default()
            .model(self.model.clone())
            .messages(vec![
                ChatCompletionRequestSystemMessageArgs::default()
                    .content(SUMMARIZATION_PROMPT.replace("{history}", history))
                    .build()?
                    .into(),
                ChatCompletionRequestUserMessageArgs::default()
                    .content("Please summarize.")
                    .build()?
                    .into(),
            ])
            .max_tokens(512u32)
            .build()?;

        let response = client.chat().create(request).await?;

        Ok(response
            .choices
            .into_iter()
            .next()
            .and_then(|choice| choice.message.content)
            .unwrap_or_default())
    }
}

/// 有损预处理
fn format_history(items: &[ContentItem]) -> String {
    items
        .iter()
        .map(|item| match item {
            ContentItem::Message(msg) => {
                let preview: String = msg.content.chars().take(500).collect();
                format!("[{}]: {preview}", msg.role)
            }
            ContentItem::ToolCall(tc) => {
                format!("[tool call]: {}({})", tc.name, tc.arguments)
            }
            ContentItem::ToolResult(tr) => {
                let preview: String = tr.content.chars().take(200).collect();
                format!("[tool result]: {} -> {preview}", tr.name)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
