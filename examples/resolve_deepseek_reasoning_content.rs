//! # 这个文件做什么
//!
//! 在测试 ep11 的 example 的时候发现了调用 DeepSeek 的问题，就是开启 think 模式
//! 并且请求当中带有 `tools` 参数的时候，是需要将响应当中 `reasoning_content` 字段的值拼接到
//! 后续请求里面的，否则直接就报错了：`invalid_request`。这个文件就是在尝试如何解决这个问题
//! 
//! 出处：https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/
//!
//! ---
//!
//! # 解释
//!
//! `reasoning_content` 是和 `content` 同级的。是 DeepSeek 的思维链（应该是网页版当中展示的思考过程）
//! 也就是说，需要提取响应当中的 messages[idx]["content"] 和 messages[idx]["reasoning_content"]。
//! 在下一次发送请求的时候将其都作为 Assistant 的消息发给大模型
//!
//! ---
//!
//! # 为什么会暴露出来？
//!
//! `async_openai` 这个库定义的响应类型（响应当中的消息）并没有 `reasoning_content` 字段。再加上 `serde` 这个库
//! 处理未知字段的默认行为是 **忽略** 。因此就暴露出来了这个问题！至于为什么以前的时候没有发现这个问题，这个我是真的不知道
//! 为什么。。。
//!
//! ---
//!
//! # 解决思路
//!
//! 在 `async_openai` 这个库的文档当中是有提到如何解决 `OpenAI Compatible Providers` 的。
//! 也就是如何解决 *兼容 OpenAI API* 可能导致的类型问题。官方给出的答案是：`Bring your own type`
//!
//! - 链接：https://crates.io/crates/async-openai
//!
//! Github 的链接和 docs.rs 当中的内容都可以很方便的在上面的链接当中找到，就不展示了。
//! （在 crates.io 上找库的用法没毛，在 docs.rs 上找就有点费力了，因为是库当中类型/方法的解释，没有什么例子）
//!
//! 
//!
//! ## 针对响应类型
//!
//! 我觉得链接当中说到的比较重要的一点就是：
//!
//! > Extend existing types in this crate with new fields like extra_body (with serde flatten)
//!
//! 利用 #[serde(flatten)] 来扩展已有的类型，这就是核心解决思路之一
//!
//!
//! ## 针对请求
//!
//! 对于请求类型我的想法是：还是利用 `async_openai` 当中的类型。只不过在最后将要发送请求之前，将其系列化为 `serde_json::Value` 类型
//! 然后，手动将 `reasoning_content` 字段插进去。利用 `create_byot()` 方法发出去（这一点在上面的链接当中也是有所展示的）
//!
//!
//! ---
//!
//! # 在本项目当中的改造思路
//!
//! 1. 修改 events.rs 当中的 ToolCall 和 Message 结构体，使其能够承载 reasoning_content
//! 2. Extend 库当中的响应类型，适配 DeepSeek API
//! 3. build_message() 函数 和 think 函数承担的内容再修改，将 build_message() 函数直接变为 build_request() think 函数拿着请求直接发出去   
//!
//! 差不多就是这样了，其余的部分都是适应性地更改一下
//!
//! 

use async_openai::types::chat::{
    ChatCompletionModeration,
    ChatCompletionRequestAssistantMessageArgs,
    ServiceTier,
};
use async_openai::types::{
    Metadata,
    chat::{
        ChatChoiceLogprobs,
        ChatCompletionRequestUserMessageArgs, ChatCompletionResponseMessage,
        ChatCompletionToolChoiceOption, ChatCompletionTools, CompletionUsage,
        CreateChatCompletionRequestArgs, FinishReason, ToolChoiceOptions,
    },
};
use rust_ai_agent::tool::calculator::CalculatorTool;
use rust_ai_agent::{
    constant::DEEPSEEK_FLASH,
    tool::{ToolBox, build_toolbox},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;




// ============================================================
// 自定义响应类型（BYOT）
//
// 关键点：`reasoning_content` 位于 `choices[].message` 中，
// 所以要在 Message 这一层用 `#[serde(flatten)]` + 自定义字段来捕获。
// ============================================================

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Default)]
pub struct DeepSeekResponseMessage {
    /// 把 async-openai 的标准 message 字段（role/content/...）展平进来
    #[serde(flatten)]
    pub inner: ChatCompletionResponseMessage,

    /// DeepSeek 的扩展字段：思考过程
    pub reasoning_content: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Default)]
pub struct DeepSeekChatChoice {
    pub index: u32,

    pub message: DeepSeekResponseMessage,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<FinishReason>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub logprobs: Option<ChatChoiceLogprobs>,
}

#[derive(Debug, Deserialize, Clone, PartialEq, Serialize, Default)]
pub struct DeepSeekResponse {
    pub id: String,

    pub choices: Vec<DeepSeekChatChoice>,

    pub created: u32,

    pub model: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<ServiceTier>,

    #[deprecated]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_fingerprint: Option<String>,

    pub object: String,

    pub usage: Option<CompletionUsage>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub moderation: Option<ChatCompletionModeration>,
}




#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv()?;

    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    let client = async_openai::Client::new();

    // 构建工具箱
    let mut toolbox = build_toolbox().await?;
    toolbox.clear();
    toolbox.insert("calculator".to_owned(), Box::new(CalculatorTool));
    let toolbox = tool_definitions(Arc::new(toolbox));

    // 设置工具选择模式
    let tool_choice = ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Required);

    // 构建消息
    let mut messages = vec![
        ChatCompletionRequestUserMessageArgs::default()
            .content("Rust的 serde 库是干什么的？你知道嘛？能为我讲解嘛？")
            .build()?
            .into(),
    ];

    // 第一次构建请求
    let request = CreateChatCompletionRequestArgs::default()
        .model(DEEPSEEK_FLASH)
        .max_tokens(393216u32)
        .tools(toolbox.clone())
        .tool_choice(tool_choice.clone())
        .messages(messages.clone())
        .build()?;

    // 获得响应
    let response: DeepSeekResponse = client.chat().create_byot(request).await?;

    // 解析得到 content
    let content = response
        .clone()
        .choices
        .into_iter()
        .next()
        .map(|c| c.message.inner.content.unwrap().clone())
        .unwrap();
    // 解析得到 reasoning_content
    let reasoning_content = response
        .clone()
        .choices
        .into_iter()
        .next()
        .map(|c| c.message.reasoning_content.unwrap().clone())
        .unwrap();

    // 追加模型回复
    // 暂时没有加入 reasoning_content
    messages.push(
        ChatCompletionRequestAssistantMessageArgs::default()
            .content(content)
            .build()?
            .into(),
    );

    // 继续追加消息
    messages.push(
        ChatCompletionRequestUserMessageArgs::default()
            .content("能否深入讲解一下其中的零拷贝机制")
            .build()?
            .into(),
    );

    let request = CreateChatCompletionRequestArgs::default()
        .model(DEEPSEEK_FLASH)
        .max_tokens(393216u32)
        .tools(toolbox.clone())
        .tool_choice(tool_choice.clone())
        .messages(messages.clone())
        .build()?;

    let mut request_value = serde_json::to_value(request)?;

    tracing::info!("\n未插入 reasoning_content 时的请求\n{request_value:#?}");

    if let Some(messages) = request_value
        .as_object_mut()
        .and_then(|request| request.get_mut("messages"))
    {
        if let Some(obj) = messages.as_array_mut().and_then(|obj| obj.get_mut(1)) {
            if let Some(obj) = obj.as_object_mut() {
                obj.insert(
                    "reasoning_content".to_string(),
                    serde_json::to_value(reasoning_content)?,
                );
            }
        }
    }

    tracing::info!("\n插入 reasoning_content 时的请求：\n{request_value:#?}");

    // 直接传入 value 类型
    // 得到回复，到这里应该是可以正常回复的
    let response: DeepSeekResponse = client.chat().create_byot(request_value).await?;


    tracing::info!("\n模型第二次回复：\n{:#?}", response);

    Ok(())
}

pub fn tool_definitions(toolbox: Arc<ToolBox>) -> Vec<ChatCompletionTools> {
    toolbox
        .iter()
        .filter_map(|t| t.1.definition().ok())
        .collect()
}
