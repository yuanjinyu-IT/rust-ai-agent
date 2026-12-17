//! 上下文瘦身 -- 压缩上下文
//! 
//! 目前的逻辑是只要将要发送的请求的估算 token 数大于阈值 且 开启了压缩，
//! 那么就会触发压缩
//! 
//! 压缩的是 `工具调用请求当中的参数` 和 `工具执行结果当中的内容`。且不再有 `keep_recent` 的概念了
//! 只要是存在对应压缩规则的工具调用请求和执行结果，都会被压缩


use std::collections::HashMap;
use std::sync::LazyLock;

use crate::{
    agent::{
        callback::before_llm_callback::context_optimizer::{ContextOptimizer, count_token},
        event::{ContentItem, ToolCall, ToolResult},
    },
    llm::llm_request::LlmRequest,
    session::model::Session,
};


/// `ContentItem::ToolCall` 的压缩规则
/// 压缩的是工具调用请求当中的参数
/// 
/// 使用 LazyLock 创建全局唯一实例，只会创建一次，避免这种固定数据反复创建
static TOOLCALL_COMPACTION_RULES: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| HashMap::from([("create_file", "[Content saved to file]")]));



/// `ContentItem::ToolResult` 压缩规则
/// 压缩的是工具执行结果当中的内容
/// 
/// 使用 LazyLock 创建全局唯一实例，只会创建一次，避免这种固定数据反复创建
static TOOLRESULT_COMPACTION_RULES: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| {
        HashMap::from([
            (
                "read_file",
                "File content from {file_path}. Re-read if needed.",
            ),
            (
                "web_search",
                "Search results processed. Query: {query}. Re-search if needed.",
            ),
        ])
    });



/// 直接为 ContextOptimizer 实现方法
/// 避免重复构造结构体
/// 没毛 
impl ContextOptimizer {
    /// 压缩上下文函数的本体
    /// 没有使用 Session
    /// LlmRequest 肯定要用
    /// 
    /// 不需要返回值，`直接修改LlmRequest` 即可
    pub fn compact(&self, _session: &Session, llm_request: &mut LlmRequest) {
        
        // 首先检查估算的 token
        let token_count_before = count_token(&self.model, llm_request);

        // 小于阈值，直接返回
        if token_count_before < self.token_threshold {
            return;
        }

        tracing::info!(
            "ContextOptimizer: {} token >= threshold {}, compacting",
            token_count_before,
            self.token_threshold
        );

        // 压缩结果
        let mut compacted = Vec::new();

        // 存储工具调用的参数
        let mut tool_call_args = HashMap::new();

        // 遍历每一个 ContentItem 
        // 对其进行压缩操作
        llm_request.contents.iter().for_each(|ci| match ci {
            // 若为 ToolCall 类型
            ContentItem::ToolCall(tc) => {
                
                let tool_call_id = &tc.tool_call_id;

                // 保存工具调用的参数，在 ToolResult 的分支当中需要使用
                tool_call_args.insert(tool_call_id.clone(), tc.arguments.clone());

                // 如果当前工具在压缩规则当中存在（利用名字判断）
                if let Some(rule) = TOOLCALL_COMPACTION_RULES.get(tc.name.as_str()) { // 这里必须是 && 类型，看文档就知道为什么了
                    
                    // 获取原来的参数
                    let mut compressed_args = tc.arguments.clone();

                    // .as_object_mut() 得到其 &mut object
                    // 这一句是一定会执行的，只是为了处理 Option<T> 而已
                    // 因为这里的 参数类型肯定是 Value::Object() 
                    // 定义工具的参数时，使用的都是 struct，那么转为 Value 之后都是 Object
                    if let Some(args) = compressed_args.as_object_mut() {
                        
                        // 这里的 insert() 是替换的逻辑
                        // （如果有，则更新）
                        args.insert(
                            "content".to_owned(),
                            serde_json::Value::String(rule.to_string()), // 进行替换，依旧使用 Value
                        );
                    }

                    // 保存结果
                    compacted.push(ContentItem::ToolCall(ToolCall::new(
                        tool_call_id.clone(),
                        tc.name.clone(),
                        compressed_args,
                        tc.reasoning_content.clone(), // ！！！！！！！！！！！！！！！！！！！！！ 这里直接原样返还就可以了，因为在构造请求副本的逻辑当中，已经将并发工具调用当中存在的重复 ToolCall 的问题解决了 
                    )));
                } else {
                    // 不存在，也保存结果
                    compacted.push(ContentItem::ToolCall(tc.clone()));
                }
            },
            // 若为 ToolResult 类型
            ContentItem::ToolResult(tr) => {

                // 若在压缩规则当中定义了这个工具
                if let Some(rule) = TOOLRESULT_COMPACTION_RULES.get(tr.name.as_str()) {
                    
                    // 首先获取 id
                    let tool_call_id = &tr.tool_call_id;

                    // 根据 id 得到参数
                    if let Some(tool_call_args) = tool_call_args.get(tool_call_id) {
                        // 进行 content 部分的替换（替换 content 的时候需要用到参数）
                        // 这里可以连续两次 .replace() 是因为：
                        // 如果存在匹配的部分，那么就替换
                        // 如果不存在，原样返回一个 String
                        // file_path 和 query 不会同时存在
                        // 所以可以连续两次替换
                        let compressed_content = rule
                            .replace(
                                "{file_path}",
                                tool_call_args
                                    .get("file_path")
                                    .or_else(||tool_call_args.get("path"))
                                    .and_then(|v|v.as_str())
                                    .unwrap_or("unknown"),
                            )
                            .replace(
                                "{query}",
                                tool_call_args
                                    .get("query")
                                    .and_then(|v|v.as_str())
                                    .unwrap_or("unknown")
                            );
                        
                        // 存结果
                        let tool_result = ContentItem::ToolResult(ToolResult::new(
                            tool_call_id.clone(),
                            tr.name.clone(),
                            tr.status.clone(),
                            compressed_content
                        ));

                        compacted.push(tool_result);
                        return;
                    }
                }
                // 不存在对应规则，也存结果
                compacted.push(ContentItem::ToolResult(tr.clone()));
            },
            ContentItem::Message(msg) => {
                compacted.push(ContentItem::Message(msg.clone()));
            }
        });

        // 完整替换
        llm_request.contents = compacted;

        // 替换后的 token 情况
        let token_count_after = count_token(&self.model, llm_request);
        tracing::info!(
            "ContextOptimizer: {} -> {} tokens",
            token_count_before,
            token_count_after
        );

    }
}
