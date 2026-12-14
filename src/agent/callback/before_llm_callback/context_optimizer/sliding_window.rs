//! 上下文瘦身 -- 滑动窗口
//! 
//! 核心逻辑和总结那里的一样！！！
//! 注意看 `summarization.rs` 当中的模块注释
//! 不同之处只是在于 滑窗 直接丢弃了在 总结 当中需要被总结的那些 ContentItem

use std::collections::HashSet;

use crate::{
    agent::{
        callback::before_llm_callback::context_optimizer::{ContextOptimizer, count_token},
        context::ExecutionContext,
        event::ContentItem,
    },
    llm::llm_request::LlmRequest,
};


/// 直接为 ContextOptimizer 实现方法
/// 避免重复构造结构体
/// 没毛
impl ContextOptimizer {
    
    /// 滑窗的逻辑实现了，但是没有使用这个函数
    pub fn slide_window(
        &self,
        context: &ExecutionContext,
        llm_request: &mut LlmRequest,
        window_size: usize,
    ) {
        let token_count_before = count_token(&self.model, llm_request);
        if token_count_before < self.token_threshold {
            return;
        }

        let contents: &[ContentItem] = &llm_request.contents;
        if contents.len() <= window_size {
            return;
        }

        // ========================================
        // 下面的逻辑和 总结 当中的逻辑一摸一样
        // ========================================


        // 找到用户发话的索引
        let user_message_idx = contents.iter().enumerate().find_map(|(i, c)| {
            if let ContentItem::Message(msg) = c
                && msg.role == "user"
            {
                Some(i)
            } else {
                None
            }
        });

        if let Some(user_message_idx) = user_message_idx {

            // 必须保留的开头部分
            let preserved = &contents[..=user_message_idx];
            
            // 处理余下部分
            let mut remaining = &contents[user_message_idx + 1..];
            
            // 余下部分大于 window_size 
            if remaining.len() > window_size {
                // 直接丢弃窗口以外的
                remaining = &remaining[remaining.len() - window_size..];
            }

            // 收集余下部分当中 ToolCall 的 id 
            let tool_call_ids: HashSet<&str> = remaining
                .iter()
                .filter_map(|ci| {
                    if let ContentItem::ToolCall(tc) = ci {
                        Some(tc.tool_call_id.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            
            // 没有对应 ToolCall 的 ToolResult 的 id
            let orphan_tool_result_ids: Vec<&str> = remaining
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
            
            // 收集缺失的 ToolCall
            let tool_calls: Vec<ContentItem> =
                context.session.events.iter().flat_map(|ev| ev.content.iter()).filter(|&ci| {
                    matches!(ci, ContentItem::ToolCall(tc) if orphan_tool_result_ids.contains(&tc.tool_call_id.as_str()))
                }).cloned().collect();
            
            // 将结果拼起来
            llm_request.contents = preserved
                .iter()
                .chain(tool_calls.iter())
                .chain(remaining.iter())
                .cloned() // .cloned() 是迭代器的方法（克隆迭代器当中每个元素）
                .collect();

            tracing::info!(
                "SlidingWindow: {token_count_before} tokens >= threshold {}, trimming to last {} items",
                self.token_threshold,
                window_size
            );
        }
    }
}
