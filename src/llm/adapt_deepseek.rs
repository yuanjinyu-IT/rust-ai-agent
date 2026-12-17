use serde_json::Value;

use async_openai::types::{
    Metadata,
    chat::{
        ChatChoiceLogprobs, ChatCompletionModeration, ChatCompletionResponseMessage,
        CompletionUsage, FinishReason, ServiceTier,
    },
};
use serde::{Deserialize, Serialize};



// ============================================================
// 解决 请求 问题
// ============================================================

/// 往已经构建好的 request: Value 当中，在 assistant message 里插入 reasoning_content 字段，以满足 DeepSeek API 的 think 模式的调用要求
pub fn insert_reasoning_content_with_deepseek(
    request: &mut Value,
    idxs: Vec<(usize, Option<String>)>,
) -> anyhow::Result<()> {
    // 遍历存在 assistant 消息的消息索引
    for (idx, res_content) in idxs {
        // 首先取出 messages 字段的内容
        if let Some(messages) = request
            .as_object_mut()
            .and_then(|request| request.get_mut("messages"))
        {
            if let Some(obj) = messages
                .as_array_mut()
                .and_then(|messages| messages.get_mut(idx))
            {
                if let Some(obj) = obj.as_object_mut() {
                    obj.insert(
                        "reasoning_content".to_string(),
                        serde_json::to_value(res_content)?,
                    );
                }
            }
        }
    }

    Ok(())
}






// ============================================================
//  解决 响应 问题
// ============================================================


// ============================================================
// 自定义响应类型（BYOT）
//
// 关键点：`reasoning_content` 位于 `choices[0].message` 中，
// 所以要在 Message 这一层用 `#[serde(flatten)]` + 自定义字段来捕获。
// 
// --- 
// 
// 相当于就是将 `async_openai` 当中的已有类型展平（flattern）之后，再加上
// 我们需要的字段，从而做到类型的扩展。序列化 / 反序列化 的行为可以
// 按照以往的样子，正常进行
// 
// --- 
// 
// 我们需要将涉及到的每一层都进行对应的自定义（镜像已有类型）
// 但只用将我们要修改的那一层进行，类型扩展即可。（#[serde(flatten)] 已有类型 + 自定义字段）
// 
// ============================================================



/// Message 层
/// 是需要扩展的
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Default)]
pub struct DeepSeekResponseMessage {
    /// 把 async-openai 的标准 message 字段（role/content/...）展平进来
    #[serde(flatten)]
    pub inner: ChatCompletionResponseMessage,

    /// DeepSeek 的扩展字段：思考过程
    pub reasoning_content: Option<String>,
}

/// Choice 层
/// 直接镜像（使用我们自己的子类型）
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Default)]
pub struct DeepSeekChatChoice {
    pub index: u32,

    pub message: DeepSeekResponseMessage,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<FinishReason>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub logprobs: Option<ChatChoiceLogprobs>,
}


/// Response 层
/// 直接镜像（使用我们自己的子类型）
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
