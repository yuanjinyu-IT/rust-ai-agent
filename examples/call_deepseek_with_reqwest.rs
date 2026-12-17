//! 利用 `reqwest` 调用一下 DeepSeek 的 API 看看原始返回结构是什么
//! 
//! 用到的官方文档：https://api-docs.deepseek.com/zh-cn/



use rust_ai_agent::constant::{DEEPSEEK_FLASH, OPENAI_API_KEY, OPENAI_BASE_URL};




#[tokio::main]
async fn main() -> anyhow::Result<()> {

    
    dotenvy::dotenv()?;

    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    let client = reqwest::Client::new();

    let base = std::env::var(OPENAI_BASE_URL)?;
    let api_key = std::env::var(OPENAI_API_KEY)?;


    // 需要拼出来完整路径，见：https://api-docs.deepseek.com/zh-cn/
    // async_openai 干了不少事啊
    let url = format!("{}/chat/completions",base);

    let body = serde_json::json!({
        "model":DEEPSEEK_FLASH,
        "messages":[
            {"role": "user", "content": "一个圆的直径是 10 厘米,它的面积是多少?(π 取 3.14)"},
        ]
    });

    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body) 
        .send()
        .await?;

    // 转成 Value 类型，看看响应体的原始内容吧
    let body = response.json::<serde_json::Value>().await?;


    tracing::info!("模型原始回复：\n{body:#?}");

    Ok(())
}