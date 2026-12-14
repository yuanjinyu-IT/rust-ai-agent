//! 工具执行后的回调
//! 
//! SearchCompressor -- 工具执行后压缩工具的结果（利用向量检索的方式压缩）

use async_openai::types::chat::ChatCompletionMessageToolCall;

use crate::{
    agent::{callback::after_tool_callback::AfterToolCallback, context::ExecutionContext},
    search::{chunking::fixed_length_chunking, vector_search::vector_search},
    tool::web_search::WebSearchArgs,
};

pub struct SearchCompressor;

#[async_trait::async_trait]
impl AfterToolCallback for SearchCompressor {
    async fn call(
        &self,
        _context: &ExecutionContext,
        tool_call: &ChatCompletionMessageToolCall,
        tool_result: &str,
    ) -> Option<String> {
        // 判断当前工具是否为 web_search 工具
        // 如果不是当前回调不生效
        if tool_call.function.name != "web_search" {
            return None;
        }
        
        // 如果是 web_search 工具
        // 但是长度较小，也不省生效
        if tool_result.len() < 2000 {
            return None;
        }

        // 获取调用工具时的参数
        // 这里就能感受到使用 ChatCompletionMessageToolCall 的方便了！
        let args: WebSearchArgs = serde_json::from_str(&tool_call.function.arguments).ok()?; // 利用 ok() 转为 Option<T> 因为当前函数返回类型为 Option<T>

        // 先分块
        let chunks = fixed_length_chunking(tool_result, 500, 50);
        // 将当时的搜索关键字 和 分块结果 之间进行检索
        let results = vector_search(&args.query, &chunks, 3).await.ok()?;

        let compressed = results
            .iter()
            .map(|sh|sh.text.clone())
            .collect::<Vec<_>>()
            .join("\n\n");

        // 返回修改后的结果
        Some(compressed)
    }
}
