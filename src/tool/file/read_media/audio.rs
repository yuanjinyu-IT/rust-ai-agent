//! 调用大模型来理解音频
//!
//! 整体思路和图片理解类似，牵扯到 `base64编码` 和使用 `HTTP协议传输这种数据类型的方式` 相关知识
//! 但没有牵扯到 `mime` 的知识！
//! 
//! 音频的传输，我认为比图片的传输还要好理解一点
//! 直接利用 `async_openai` 库当中的内容来 构造/传递 即可
//! 
//! 下面的代码和杨旭老师的代码略有不同，因为调用的是百炼平台上的 qwen3.8-omni-flash，因此需要符合 API 规范
//! 再次放出参考的文档链接吧：https://docs.bailian.console.aliyun.com/zh/model-studio/qwen-omni#%E5%AA%92%E4%BD%93%E6%96%87%E4%BB%B6%E4%BC%A0%E5%85%A5%E6%96%B9%E5%BC%8F
//! 我原本是想问问大模型音频数据传输原理的，现在我觉得也不需要了，直接看官方文档就行，其实原理还是类似的




use std::path::Path;

use async_openai::{
    config::OpenAIConfig,
    types::chat::{
        ChatCompletionRequestMessageContentPartAudioArgs,
        ChatCompletionRequestMessageContentPartTextArgs, ChatCompletionRequestUserMessageArgs,
        ChatCompletionRequestUserMessageContentPart, CreateChatCompletionRequestArgs, InputAudio,
        InputAudioFormat,
    },
};

use base64::Engine;

use crate::constant::{BAILIAN_ALL_MODEL_API_KEY_NAME, BAILIAN_BASE_URL};

pub async fn analyze_audio(file_path: &str, query: &str, model: &str) -> anyhow::Result<String> {
    // 创建一个编码器，并对读取到的音频内容（字节流）进行编码
    let encoded = base64::engine::general_purpose::STANDARD.encode(std::fs::read(file_path)?);

    // 判断音频文件的格式
    let ext = Path::new(file_path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();

    let format = match ext.as_str() {
        "wav" => InputAudioFormat::Wav,
        "mp3" => InputAudioFormat::Mp3,
        _ => anyhow::bail!("Unsupported audio format: .{ext}"),
    };

    // =============================================
    // 核心差异
    // 这里这样做是为了符合百炼上面的 API 调用规范
    // =============================================
    let data = format!("data:;base64,{encoded}");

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
            // 同上，只不过这里为 InputAudio
            ChatCompletionRequestUserMessageContentPart::InputAudio(
                // 同上，传入 InputAudio 结构体
                ChatCompletionRequestMessageContentPartAudioArgs::default()
                    .input_audio(InputAudio {
                        data,   // 传入数据
                        format, // 指定格式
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
        .ok_or_else(|| anyhow::anyhow!("No content in audio response"))
}

#[cfg(test)]
mod tests {

    use crate::{constant::QWEN_3_8_OMNI_FLASH, tool::file::read_media::audio::analyze_audio};

    #[tokio::test]
    async fn test_analyze_audio() -> anyhow::Result<()> {
        // 一定得加载！不然 GG
        dotenvy::dotenv()?;

        let path = r#"C:\Users\yuanj\Desktop\soundreality-cinematic-trailer-impact-643545.mp3"#;
        let query = "这段音效用到恐怖片当中合适嘛？";
        let result = analyze_audio(path, query, QWEN_3_8_OMNI_FLASH).await?;
        println!("回答：\n{result}");

        Ok(())
    }
}
