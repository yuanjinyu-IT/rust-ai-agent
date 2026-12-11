//! 单次调用大模型，支持 返回文本 / 指定字段的结构体（strict模式）
//! 在 `enforce_strict_json_schema` 函数当中，牵扯到了 Json 的相关知识，看笔记吧（ep-11）
//! 
//! DeepSeek也支持这样的形式，不需要改

use async_openai::types::chat::{
    ChatCompletionRequestMessage, ChatCompletionRequestUserMessageArgs,
    CreateChatCompletionRequestArgs, ResponseFormat, ResponseFormatJsonSchema,
};
use backon::{ExponentialBuilder, Retryable};
use serde::de::DeserializeOwned;
use serde_json::Value;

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

/// 调用大模型返回文本
pub async fn ask_text(model: &str, prompt: &str) -> anyhow::Result<String> {
    let client = async_openai::Client::new();
    let messages: Vec<ChatCompletionRequestMessage> = vec![
        ChatCompletionRequestUserMessageArgs::default()
            .content(prompt)
            .build()?
            .into(),
    ];

    let request = CreateChatCompletionRequestArgs::default()
        .model(model)
        .messages(messages)
        .build()?;

    let response = (|| async { client.chat().create(request.clone()).await })
        .retry(ExponentialBuilder::default().with_max_times(3))
        .await?;

    response
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .ok_or_else(|| anyhow::anyhow!("No content in response"))
}



/// 调用大模型返回结构化数据（Key）
/// 
/// 这个泛型设计我是真的觉得有说法
pub async fn ask_structured<T>(model: &str, prompt: &str) -> anyhow::Result<T>
where
    T: schemars::JsonSchema + DeserializeOwned,
{
    let client = async_openai::Client::new();
    let schema = schemars::schema_for!(T);
    let mut schema_json = serde_json::to_value(&schema)?;
    enforce_strict_json_schema(&mut schema_json);


    // tracing::info!("修改后符合 strict 模式的 JsonSchema {:#?}", schema_json);


    let messages: Vec<ChatCompletionRequestMessage> = vec![
        ChatCompletionRequestUserMessageArgs::default()
            .content(prompt)
            .build()?
            .into(),
    ];

    // 这里的构造请求是关键
    // 就是 .response_format() 的参数传递
    let request = CreateChatCompletionRequestArgs::default()
        .model(model)
        .messages(messages)
        .response_format(ResponseFormat::JsonSchema {
            json_schema: ResponseFormatJsonSchema {
                name: "structured_output".to_string(),
                description: None,
                schema: schema_json,
                strict: Some(true),
            },
        })
        .build()?;

    let response = (|| async { client.chat().create(request.clone()).await })
        .retry(ExponentialBuilder::default().with_max_times(3))
        .await?;

    // tracing::info!("大模型响应：{:#?}", response);

    let content = response
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .ok_or_else(|| anyhow::anyhow!("No content in response"))?;

    Ok(serde_json::from_str(&content)?)
}




#[cfg(test)]
mod tests {

    use crate::{constant::DEEPSEEK_FLASH, llm::ask::ask_structured};
    use schemars::JsonSchema;
    use serde::Deserialize;
    use tracing::Level;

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
        // 涡轮鱼写法指定泛型类型
        let result =
            ask_structured::<TestOutputStruct>(DEEPSEEK_FLASH, "把大象装进冰箱需要几步？").await?;

        println!("最终结果 {:#?}", result);

        Ok(())
    }
}