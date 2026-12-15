//! 模型调用前的回调
//!
//! 召回长期记忆，将检索到的长期记忆注入到提示词当中
//! 修改 LlmRequest
//! 
//! 复用已经写好的 `TaskMemoryManager` 来实现
//! 
//! --- 
//! 
//! ## 注意
//! - 这里只有检索的逻辑，还是没有生成的逻辑（只有 `search`）
//! - 在回调注入的方式当中，是将 `用户的最新提问` 作为 query（输入/查询参数）了
//! 
//! --- 
//! 
//! ## tips
//! 这里有一个缓存的设计，我觉得挺好的。可以学习一手思路。就是为了防止反复调用 embedding 模型。
//! 因为在模型调用前的回调当中，每一次准备模型调用的时候都会执行这个逻辑。如果不设计缓存的话，可能会导致
//! 反复调用 embedding 模型


use std::sync::{Arc, Mutex};

use crate::{
    agent::{callback::before_llm_callback::BeforeLlmCallback, event::ContentItem}, llm::llm_request::LlmRequest, memory::memory_manager::TaskMemoryManager, session::model::Session, tool::memory_tool::RecallMemoryTool,
};



/// 每次注入检索的记录条数
const DEFAULT_TOP_K: usize = 3;


/// 缓存的检查结果
/// 
/// 这个真好啊，我日
type CachedRecall = (String, Option<String>);

/// 在每次调用 LLM 之前,自动检索相关的历史解题记录并注入 instructions。
///
/// 与 RecallMemoryTool(工具式检索)的区别:这里不进 ToolBox,LLM
/// 看不到、也无法主动调用它;它对每一轮 LLM 请求都会运行,
/// 把最近一条用户消息当作查询词去检索。两者共享同一份
/// Arc<TaskMemoryManager>,也复用同一套格式化逻辑
/// (RecallMemoryTool::format_memories)。
///
/// 注入的内容只存在于当次请求里(每一步的 LlmRequest 都是重新构造的),
/// 所以每一步都必须重新注入;但同一个查询词只检索一次,
/// 之后的步骤直接复用缓存,避免重复的 embedding 请求。
pub struct MemoryInjectionCallback {
    memory_manager: Arc<TaskMemoryManager>,
    top_k: usize,
    cache: Mutex<Option<CachedRecall>>,
}

impl MemoryInjectionCallback {
    pub fn new(memory_manager: Arc<TaskMemoryManager>) -> Self {
        Self {
            memory_manager,
            top_k: DEFAULT_TOP_K,
            cache: Mutex::new(None),
        }
    }

    pub fn with_top_k(mut self, top_k: usize) -> Self {
        self.top_k = top_k;
        self
    }

    /// 找到最新的用户消息
    fn latest_user_message(request: &LlmRequest) -> Option<String> {
        request.contents.iter().rev().find_map(|item| match item {
            ContentItem::Message(msg) if msg.role == "user" => Some(msg.content.clone()),
            _ => None,
        })
    }

    /// 缓存命中的时候，返回 Some( “结果” )
    /// “结果” 本身可能是 None（上次没搜到）
    /// 
    /// 看前面 Cached 的定义就明白了
    fn cached(&self, query: &str) -> Option<Option<String>> {
        let guard = self.cache.lock().ok()?;
        match guard.as_ref() {
            Some((q,text)) if q == query => Some(text.clone()),
            _ => None 
        }
    }

    /// 存放到缓存当中
    fn store(&self, query: &str, text: Option<String>) {
        if let Ok(mut guard) = self.cache.lock() {
            *guard = Some((query.to_string(), text))
        }
    }

    /// 取得该查询词对应的记忆文本:先查缓存,未命中再检索。
    /// 
    /// ！！！注意: MutexGuard 不能跨 await 持有,所以查缓存和写缓存是分开的函数！！！
    /// （我丢！确实！我好像看到过）
    async fn recall(&self, query: &str) -> Option<String> {

        // 缓存命中则返回
        if let Some(hit) = self.cached(query) {
            return hit;
        }

        // 未命中，就检索
        match self.memory_manager.search(query, self.top_k).await {
            Ok(memories) if !memories.is_empty() => {
                // 直接使用已有的关联函数得到格式化后的文本
                let text = RecallMemoryTool::format_memories(&memories);
                // 存入缓存
                self.store(query, Some(text.clone()));
                
                Some(text)
            },
            Ok(_) => {
                // 成功检索到，但结果为空

                // 结果为空，依旧存到缓存当中，这样就出现了在 cached 函数当中说的：“结果” 本身可能是 None
                self.store(query, None);
                None
            },
            Err(err) => {
                // 失败不缓存,下一步还会重试
                tracing::warn!("memory injection search failed: {err}");
                None
            }
        }
    }
}


#[async_trait::async_trait]
impl BeforeLlmCallback for MemoryInjectionCallback {
    
    async fn before_llm_call(&self, _session: &mut Session, request: &mut LlmRequest) {
        
        // 找用户的最新发问，如果找不到直接返回
        let Some(query) = Self::latest_user_message(request) else {
            return;
        };

        // 检索历史记忆，如果有结果直接加入到 LlmRequest 当中作为系统提示词
        if let Some(result) = self.recall(&query).await {
            tracing::info!("injected past experiences:\n{result}");
            request.append_instruction(format!(
                "Below are records of similar problems solved in the past.:\n\n<PAST_EXPERIENCES>\n{result}\n</PAST_EXPERIENCES>\n\nPlease refer to successful approaches and avoid repeating failed attempts."
            ));
        }

    }
}