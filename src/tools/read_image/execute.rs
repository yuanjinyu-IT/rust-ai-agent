use std::{fs, path::Path};

use async_openai::{config::OpenAIConfig, types::chat::{
    ChatCompletionRequestMessageContentPartImageArgs, ChatCompletionRequestMessageContentPartTextArgs, ChatCompletionRequestUserMessageArgs, ChatCompletionRequestUserMessageContentPart::{self}, CreateChatCompletionRequestArgs, ImageUrl,
}};
use base64::Engine;


/// 利用视觉模型来分析图片
/// 
/// 我认为很有必要补充一些 mime image_url 和 base64 编码的知识
/// 这些内容在笔记上看吧
pub async fn analyze_image(file_path: &str, query: &str, model: &str) -> anyhow::Result<String>{
    
    // 获取图片文件的路径
    let path = Path::new(file_path);
    
    // 将图片内容读取为字节序列
    let bytes = fs::read(path)?;


    // 判断图片的 mime 类型
    // 这里的 .extension() 得到的是 Option<&OsStr> 类型 
    // 利用 and_then() &OsStr 转为 &str
    // 避免使用 Os... 这种 平台 类型
    let mime = match path.extension().and_then(|ext|ext.to_str()){
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };

    // 将图片的字节序列转化为 base64 编码的字符串
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    // 数据的 URL
    let data_url = format!("data:{mime};base64,{encoded}");
    

    // 构造消息列表（这里挺有意思的，解释一下吧）

    // ChatCompletionRequestUserMessageArgs 比较常见了，构造用户的 请求消息（一个 “大” 的消息，可以理解为包裹用户请求消息的最外层结构体）
    let message = ChatCompletionRequestUserMessageArgs::default()
        // ChatCompletionRequestUserMessageContentPart 第一次见到
        // 意思就是说，这里往 .content() 传入的内容有多个部分
        // 在网页端和大模型对话的时候可以一次传入图片和文字，将图片和文字作为用户的一次消息发出去
        // 这里应该是同理的  
        .content(vec![
            // content 当中的文本类型数据
            ChatCompletionRequestUserMessageContentPart::Text(
                // 根据 async_openai 的要求传入具体的结构体
                ChatCompletionRequestMessageContentPartTextArgs::default()
                    .text(query)
                    .build()?,
            ),
            // content 当中的图片类型数据
            ChatCompletionRequestUserMessageContentPart::ImageUrl(
                // 根据 async_openai 的要求传入具体的结构体
                ChatCompletionRequestMessageContentPartImageArgs::default()
                    .image_url(ImageUrl{
                        url: data_url,
                        detail:None
                    })
                    .build()?,
            ),
        ])
        .build()?;
        
    // 构造请求（这里的 CreateChatCompletionRequestArgs 就很常见了，就是一个最完整的请求）
    let request = CreateChatCompletionRequestArgs::default()
            .model(model)
            .messages(vec![message.into()]) // 传入构造好的消息列表
            .max_tokens(1024u32)
            .build()?;
    
    
    // 使用百炼平台上提供的视觉模型
    // 因此利用 config 构造结结构体
    let base_url = std::env::var("BAILIAN_VISION_BASE_URL")?;
    let api_key = std::env::var("BAILIAN_VISION_API_KEY")?;
    
    let config = OpenAIConfig::new()
        .with_api_key(api_key)
        .with_api_base(base_url);
        
    
    // 构造客户端
    let client = async_openai::Client::with_config(config);
    

    // 获取响应和具体的内容
    let response = client.chat().create(request).await?;

    response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or_else(||anyhow::anyhow!("No content in response"))

}


#[cfg(test)]
mod tests{

    use crate::constant::QWEN_3_8_FLASH;
    use super::analyze_image;

    #[tokio::test]
    async fn test_analyze_image(){

        // 加载一下环境遍历
        dotenvy::dotenv().expect("环境变量加载出错");

        let file_path = r"D:\AAA\test.png";
        let query = "图片当中的主要内容是什么？是哪个编程语言的Logo了？";
        
        let result = match analyze_image(file_path, query, QWEN_3_8_FLASH).await{
            Ok(result)=>result,
            Err(err)=>panic!("发生问题了：{err}"),
        };

        println!("=== 回答 ===\n{result}");
    }

}