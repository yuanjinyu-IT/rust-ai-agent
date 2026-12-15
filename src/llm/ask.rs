//! 单次调用大模型，支持 返回文本/指定字段的结构体（strict模式）
//! 
//! --- 
//! 
//! 对于文本类型的回答，也定义了对应的结构体在 `llm_answer.rs` 当中。这样做的目的还是为了只编写一个函数
//! 不需要分别编写函数，使得可以共用一套逻辑
//! 
//! --- 
//! 
//! 在 `enforce_strict_json_schema` 函数当中，牵扯到了 Json 的相关知识，看笔记吧（ep-11）
//! 
//! --- 
//! 
//! DeepSeek也支持这样的形式，不需要改代码


use anyhow::Context;
use async_openai::{
    error::OpenAIError,
    types::chat::{
        ChatCompletionRequestMessage, ChatCompletionRequestUserMessageArgs,
        CreateChatCompletionRequestArgs, ResponseFormat, ResponseFormatJsonSchema,
    },
};
use backon::{ExponentialBuilder, Retryable};
use serde::de::DeserializeOwned;
use serde_json::Value;


/// 调用大模型 
/// 这里的逻辑实际没改变的
/// 
/// 使用泛型参数 T 的形式，避免分别编写两个函数来指定模型输出文本/结构化数据
/// 
/// 这里的 T 要实现 DeserializeOwned 的原因和 `final_answer.rs` 那里的原因是一样的，可以看看（serde 的零拷贝实现）
pub async fn ask<T>(model: &str, prompt: &str) -> anyhow::Result<T>
where
    T: schemars::JsonSchema + DeserializeOwned,
{
    let client = async_openai::Client::new();

    let mut schema = serde_json::to_value(schemars::schema_for!(T))?;
    enforce_strict_json_schema(&mut schema);

    let messages: Vec<ChatCompletionRequestMessage> = vec![
        ChatCompletionRequestUserMessageArgs::default()
            .content(prompt)
            .build()?
            .into(),
    ];

    let request = CreateChatCompletionRequestArgs::default()
        .model(model)
        .messages(messages)
        .response_format(ResponseFormat::JsonSchema {
            json_schema: ResponseFormatJsonSchema {
                name: "response".to_string(),
                description: None,
                schema,
                strict: Some(true),
            },
        })
        .build()?;

    let response = (|| async { client.chat().create(request.clone()).await })
        .retry(ExponentialBuilder::default().with_max_times(3))
        .when(is_retryable) // 返回值为 true 的时候，才重试
        .await
        .context("LLM request failed")?;

    let message = response
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("LLM returned no choices"))?
        .message;

    // 如果拒绝回答，输出拒绝原因（可能是模型厂商 API 服务触发的，也可能是大模型本身回复的）
    if let Some(refusal) = message.refusal {
        return Err(anyhow::anyhow!("LLM refused to answer: {refusal}"));
    }

    let content = message
        .content
        .ok_or_else(|| anyhow::anyhow!("LLM returned empty content"))?;

    // 利用 from_str(&content) 的形式将模型输出返回为指定类型（文本/结构化数据）
    serde_json::from_str(&content).with_context(|| format!("failed to parse LLM output: {content}"))
}



/// OpenAI 的 strict JSON Schema 模式对 object 节点有两条额外要求，
/// `schemars::schema_for!()` 默认都不满足，需要在发请求前手动修补：
///
/// 1. 必须显式声明 `"additionalProperties": false`。
/// 2. `"required"` 必须包含 `properties` 里的每一个键——strict 模式
///    没有“可选属性”的概念；`Option<T>` 字段本该用
///    `"type": ["T", "null"]`（nullable）来表达“可能为空”，而不是
///    把它从 required 里去掉。schemars 默认走的是后一种写法，
///    所以这里连带把 required 也强制补全。
///
/// 在 `ep02` 当中的 `structured_openai.rs` 里面，我们实际上也是使用了 openai API 的 strict 模式
/// 来要求大模型输出指定的 Json 字段。但是！当时并没有完全符合规定，API 是可能会直接拒绝的，因为当时的结构体类型没有 Option<T> 且调用的也不是 openai 的大模型
/// 所以没有看到错误。这里呢就仿照着杨旭老师的代码来理解一遍，再看看 ds 当中的实现是什么
/// 
/// 需要这样做最主要的一个原因是 schemars::schema_for!() 生成的 JsonSchema 不满足 API 规范当中 strict JsonSchema 的要求
fn enforce_strict_json_schema(schema: &mut Value) {
    match schema {
        // 如果顶层类型为 Object 的话，直接进行处理
        Value::Object(map) => {

            // 只要能进入到这个分支当中，这里的 if 语句一定会执行
            // 我觉得还是算防御编程的东西
            if map.get("type").and_then(Value::as_str) == Some("object") {
                
                // 修复点一：加入 "additionalProperties":"false" 
                map.insert("additionalProperties".to_string(), Value::Bool(false));

                // 修复点二：
                // 如果这个 properties 为 Object
                // 那么就加上 "required":["","",""...]
                if let Some(Value::Object(properties)) = map.get("properties") {
                    let all_keys: Vec<Value> = properties
                        .keys()
                        .map(|k| Value::String(k.clone()))
                        .collect();
                    map.insert("required".to_string(), Value::Array(all_keys));
                }
            }

            // 上面的代码是在处理顶层类型，这里就是在处理 Value 当中 键对应的每一个 值
            // 使其也能完整符合 strict JsonSchema 要求  
            for value in map.values_mut() {
                enforce_strict_json_schema(value);
            }

        },
        // 顶层类型为数组，那么就挨个处理        
        Value::Array(items) => {
            for item in items {
                enforce_strict_json_schema(item);
            }
        }
        _ => {}
    }

}


// 根据返回的错误来判断是否进行重试
// 这个不赖，看看 async_openai 当中的错误
fn is_retryable(e: &OpenAIError) -> bool {
    match e {
        OpenAIError::Reqwest(_) => true,
        OpenAIError::ApiError(api) => matches!(
            api.api_error.r#type.as_deref(),
            Some("rate_limit_exceeded" | "server_error")
        ),
        _ => false,
    }
}






#[cfg(test)]
mod tests {

    use super::ask;
    use schemars::JsonSchema;
    use serde::Deserialize;
    use tracing::Level;
    use crate::{constant::DEEPSEEK_FLASH, llm::llm_answer::TextAnswer};

    #[allow(unused)]
    #[derive(Debug, JsonSchema, Deserialize, Clone)]
    // 利用 schemars 当中的过程宏，为其加上 Attribute，这样生成 JsonSchema 的时候就会带上
    #[schemars(description = "Use the three steps to solve the problem,and give this struct")]
    struct TestOutputStruct {
        #[schemars(description = "what should do in first")]
        first_step: String,
        #[schemars(description = "after first_step, what should do in the next")]
        second_step: String,
        #[schemars(description = "the final step to slove the problem")]
        third_step: String,
    }

    #[tokio::test]
    async fn test_ask_structured() -> anyhow::Result<()> {
        // 是可以加上返回值（返回类型）的


        // 加载环境变量
        dotenvy::dotenv()?;

        // 初始化日志
        tracing_subscriber::fmt()
            .with_max_level(Level::INFO)
            .with_target(false)
            .init();

        // 获取结果
        
        // ====== 涡轮鱼写法指定泛型类型 ======

        // 文本结果
        let result_text = 
            ask::<TextAnswer>(DEEPSEEK_FLASH,"把大象装进冰箱需要几步？").await?;

        // 结构化结果
        let result_structured =
            ask::<TestOutputStruct>(DEEPSEEK_FLASH, "把大象装进冰箱需要几步？").await?;

        println!("文本结果 {}", result_text);

        println!("结构化结果 {:#?}", result_structured);

        Ok(())
    }
}