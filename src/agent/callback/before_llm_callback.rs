//! 模型调用前的回调函数
//! 
//! 在这里定义通用 trait


use crate::{llm::llm_request::LlmRequest, session::model::Session};

pub mod context_optimizer;
pub mod memory_injection;


#[async_trait::async_trait]
pub trait BeforeLlmCallback: Send + Sync {
    /// 这里的参数使用的 &mut Session 和 &mut LlmRequest
    /// 使用前者是为了修改 State ，使用后者是为了对于将要发给大模型的请求进行处理（上下文瘦身）
    /// 没有返回值，因为 &mut 直接修改了
    async fn before_llm_call(&self, session: &mut Session, llm_request: &mut LlmRequest);
}
