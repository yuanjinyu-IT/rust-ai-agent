//! 模型调用前的回调
//! 
//! ContextOptimizer -- 对将要发给大模型的请求进行瘦身（执行上下文瘦身）
//! 
//! 这里的核心理念是：
//! 
//! **完整存档 + 少量映射**
//! ExecutionContext / Session 当中存储的是完整上下文
//! 发给大模型的是修改后的副本！
//! 
//! 这样不仅可以完整记录，也可以提高模型解决问题的能力（减缓上下文过长导致的模型能力下降，或者是 lost in middle 问题）


use crate::{
    agent::{
        callback::before_llm_callback::BeforeLlmCallback,
        event::{ContentItem, ToolCall},
    },
    llm::llm_request::LlmRequest,
    session::model::Session,
};

pub mod compaction;
pub mod sliding_window;
pub mod summarization;

/// 上下文优化器结构体
pub struct ContextOptimizer {
    /// 进行总结时调用的大模型
    pub model: String,
    /// token 阈值
    pub token_threshold: usize,
    /// 是否启用 compaction
    pub enable_compaction: bool,
    /// 是否启用 summarization
    pub enbale_summarization: bool,
    /// 启用 summarization 时的保留条目
    pub summarization_keep_recent: usize,
}


impl ContextOptimizer {
    /// 新建
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            token_threshold: 20_000,
            enable_compaction: false,
            enbale_summarization: true,
            summarization_keep_recent: 5,
        }
    }

    /// 修改上下文阈值的辅助函数
    /// 方便链式调用
    pub fn with_token_threshold(mut self, token_threshold: usize) -> Self {
        self.token_threshold = token_threshold;
        self
    }

    /// 修改保留条目的辅助函数
    pub fn with_summarization_keep_recent(mut self, summarization_keep_recent: usize) -> Self {
        self.summarization_keep_recent = summarization_keep_recent;
        self
    }
}


#[async_trait::async_trait]
impl BeforeLlmCallback for ContextOptimizer {
    /// 实现 trait
    async fn before_llm_call(&self, session: &mut Session, llm_request: &mut LlmRequest) {

        // 估算 token 
        let token_usage = count_token(&self.model, llm_request);

        // 启用了压缩，且估算的 token 数超过了上限
        if self.enable_compaction && token_usage > self.token_threshold {
            // 执行压缩
            self.compact(session, llm_request);
        } 

        let token_usage = count_token(&self.model, llm_request);

        // 如果 token 还是超过上限，且启用了总结
        // 那么就进行总结
        if self.enbale_summarization
            && token_usage > self.token_threshold 
                && let Err(err) = self.summarize(session, llm_request).await 
        {
            tracing::warn!("Summarization skipped: {err}");
        }
    }
}






/// 估算 token 用量
pub fn count_token(_model: &str, llm_request: &LlmRequest) -> usize {
    // 创建编码器
    let bpe = match tiktoken_rs::o200k_base() {
        Ok(bpe) => bpe,
        Err(err) => {
            tracing::warn!("Failed to initialize tokenizer: {err}");
            return 0; // 返回 0 是对的，0 是一个很小的值，肯定比 token_threshold 小，因此就不再执行上下文瘦身了
        }
    };

    // 我只说一下 + 4 吧
    // 这里的 4 表示的是在发给大模型的 Json 字符串当中修饰符的 token 数，比如 "role":"user" 当中的 "role": 
    // 所以它是一个经验值
    
    let mut total = 0usize;

    for instruction in &llm_request.instructions {
        total += 4 + bpe.encode_ordinary(instruction).len();
    }

    for item in &llm_request.contents {
        total += 4;
        total += match item {
            ContentItem::Message(msg) => bpe.encode_ordinary(&msg.content).len(),
            ContentItem::ToolCall(ToolCall {
                name, arguments, ..
            }) => {
                bpe.encode_ordinary(name).len() + bpe.encode_ordinary(&arguments.to_string()).len()
            }
            ContentItem::ToolResult(tool_result) => bpe.encode_ordinary(&tool_result.content).len(),
        }
    }

    total
}
