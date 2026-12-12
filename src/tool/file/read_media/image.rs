//! 调用大模型来理解图片
//!
//! 牵扯到 `base64编码`、`mime` 和使用 `HTTP协议传输这种数据类型的方式`相关知识
//! 这里就不赘述了，可以看看以前的笔记

use std::path::Path;

use async_openai::{
    config::OpenAIConfig,
    types::chat::{
        ChatCompletionRequestMessageContentPartImageArgs,
        ChatCompletionRequestMessageContentPartTextArgs, ChatCompletionRequestUserMessageArgs,
        ChatCompletionRequestUserMessageContentPart,
        CreateChatCompletionRequestArgs, ImageUrl,
    },
};
use base64::Engine;

use crate::constant::{BAILIAN_ALL_MODEL_API_KEY_NAME, BAILIAN_BASE_URL};




pub async fn analyze_image(file_path: &str, query: &str, model: &str) -> anyhow::Result<String> {
    
    // 创建一个编码器，并对读取到的图片内容（字节流）进行编码
    let encoded = base64::engine::general_purpose::STANDARD.encode(std::fs::read(file_path)?);
    // 分析图片的具体 mime 类型
    let mime = image_mime_type(file_path)?;

    // 数据内嵌的 url，直接传递给大模型
    // 属于是 mime 的要求规范：   data:{类型};{编码形式},{编码后的内容}
    let data_url = format!("data:{mime};base64,{encoded}");

    // 构造 UserMessage
    let message = ChatCompletionRequestUserMessageArgs::default()
        // 应该是因为需要传入 ContentPart 
        // 所以使用了 vec![] 吧
        .content(vec![
            // 使用 ChatCompletionRequestUserMessageContentPart 使得可以一次性发送不同类型的数据
            ChatCompletionRequestUserMessageContentPart::Text(
                // ChatCompletionRequestUserMessageContentPart 为枚举
                // ChatCompletionRequestMessageContentPartTextArgs 属于是枚举变体包裹的具体类型
                ChatCompletionRequestMessageContentPartTextArgs::default()
                    .text(query)
                    .build()?,
            ),
            // 同上，只不过这里是 ImageUrl
            ChatCompletionRequestUserMessageContentPart::ImageUrl(
                // 同上
                ChatCompletionRequestMessageContentPartImageArgs::default()
                    .image_url(ImageUrl {
                        url: data_url, // 传入数据内嵌的 url
                        detail: None,
                    })
                    .build()?,
            ),
        ])
        .build()?;
        
    // 构造请求
    let request = CreateChatCompletionRequestArgs::default()
        .model(model)
        .messages(vec![message.into()]) // 这里使用 vec![message.into()] 进行类型转化，主要是转化为 Vec<ChatCompletionRequestMessage>。看官方文档就知道了
        .max_tokens(1024u32)
        .build()?;
    
    // 获取百炼平台的 url 和 api_key
    let base_url = std::env::var(BAILIAN_BASE_URL)?;
    let api_key = std::env::var(BAILIAN_ALL_MODEL_API_KEY_NAME)?;
    
    // 构造 config
    // async_openai 这个库当中构造 Client 的时候，默认使用环境变量当中的 OPENAI_BASE_URL 和 OPENAI_API_KEY
    // 因此这里手动构造 config 来构建 client
    let config = OpenAIConfig::new()
        .with_api_base(base_url)
        .with_api_key(api_key);
    let client = async_openai::Client::with_config(config);
    
    // 获取响应，并解析
    let response = client.chat().create(request).await?;

    response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or_else(|| anyhow::anyhow!("No content in vision response"))
    
}

/// 判断图片的 mime 类型
fn image_mime_type(file_path: &str) -> anyhow::Result<&'static str> {
    let ext = Path::new(file_path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "jpg" | "jpeg" => Ok("image/jpeg"),
        "png" => Ok("image/png"),
        "gif" => Ok("image/gif"),
        "webp" => Ok("image/webp"),
        "bmp" => Ok("image/bmp"),
        "tif" | "tiff" => Ok("image/tiff"),
        _ => anyhow::bail!("Unsupported image type: .{}", ext), // 直接返回错误是对的
    }
}



#[cfg(test)]
mod tests{
    use crate::{constant::QWEN_3_8_OMNI_FLASH, tool::file::read_media::image::analyze_image};


    #[tokio::test]
    async fn test_analyze_image()->anyhow::Result<()> {

        // 一定得加载！不然 GG
        dotenvy::dotenv()?;

        let path = r#"C:\Users\yuanj\Desktop\acc60426e1406b3009a263085ad5b7c4.jpeg"#;
        let query = "这是成龙历险记当中的哪个反派？叫什么？";
        let result = analyze_image(path, query, QWEN_3_8_OMNI_FLASH).await?;
        println!("回答：\n{result}");


        Ok(())
    }
}