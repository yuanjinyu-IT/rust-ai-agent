//! 调用大模型来理解 PDF 文件
//! 
//! 牵扯到了 pdfium 这个项目以及相关知识（包括 pdf 的），需要在 https://github.com/bblanchon/pdfium-binaries 这个链接当中下载
//! 对应系统架构的文件，并将文件夹当中的 `pdfium.dll` 文件移动到项目根目录下！
//! `pdfium_render` 这个库并不是直接操作 PDF 文件，而是通过加载 `pdfium.dll` 的方式来操作的，因此需要提前准备
//! 
//! 这个真得看自己的笔记了


use std::{path::PathBuf, sync::OnceLock};

use async_openai::{config::OpenAIConfig, types::chat::{ChatCompletionRequestMessageContentPartImageArgs, ChatCompletionRequestMessageContentPartTextArgs, ChatCompletionRequestUserMessageArgs, ChatCompletionRequestUserMessageContentPart, CreateChatCompletionRequestArgs, ImageUrl}};
use pdfium_render::prelude::*;
use base64::Engine;


use crate::constant::{BAILIAN_ALL_MODEL_API_KEY_NAME, BAILIAN_BASE_URL};


/// 构造全局唯一实例，因为创建它的开销比较大，需要加载前面说的 dll 文件，因此全局唯一
static PDFIUM: OnceLock<std::result::Result<Pdfium,String>> = OnceLock::new();


fn pdfium() -> anyhow::Result<&'static Pdfium> {
    let initialized = PDFIUM.get_or_init(||{
        
        // 动态链接库的路径
        // 首先尝试从环境变量当中加载，如果没有就从根目录加载
        let library_path = std::env::var("PDFIUM_LIB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_|{
                Pdfium::pdfium_platform_library_name_at_path(env!("CARGO_MANIFEST_DIR"))
            });
        
        // 创建和动态链接库的绑定
        // 依据绑定来创建 Pdfium 实例
        Pdfium::bind_to_library(&library_path)
            .map(Pdfium::new)
            .map_err(|err| format!("Unable to load Pdfium at {}: {err}", library_path.display()))
    });

    // 以静态引用的方式返回
    initialized
        .as_ref()
        .map_err(|err|anyhow::anyhow!(err.clone()))
}



/// 将 PDF 文件当中的前 3000 个字符以及将前五页渲染为图片一起发送给大模型
/// 因为 PDF 文件当中并不都是可以直接读取的字符，渲染为图片相当于一种保底机制了
pub async fn analyze_pdf(file_path: &str, query: &str, model: &str) -> anyhow::Result<String> {
    
    // 利用 Pdfium 加载 PDF 文件
    let document = pdfium()?.load_pdf_from_file(file_path, None)?;

    // 提取 PDF 当中的文本，并构造消息
    let mut text_content = String::new();

    for page in document.pages().iter() {
        // 获得文本
        let text = page.text()?.all();
        text_content.push_str(&text);
    }

    // 只提取前 3000 字符
    let extracted_text: String = text_content.chars().take(3000).collect();
    
    let mut content = vec![ChatCompletionRequestUserMessageContentPart::Text(
        ChatCompletionRequestMessageContentPartTextArgs::default()
            .text(format!("{}\n\nExtracted text:\n{}", query, extracted_text))
            .build()?,
    )];


    // 渲染配置
    // 将 PDF 当中的每一页渲染为 png 类型的图片
    let render_config = PdfRenderConfig::new().set_target_width(1600);

    // 只渲染前五页
    for page in document.pages().iter().take(5) {
        // 获得 DynamicImage 
        let image = page.render_with_config(&render_config)?.as_image()?;
        
        // 获取图片的字节流
        let mut png_bytes = Vec::new();

        {
            use std::io::Cursor;
            // 以 Png 的形式写入到 png_bytes 当中
            // 这是 image 这个库提供的方法，也是 pdfium_render 的一个可以启用的 feature
            image.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)?;
        }
        
        // 对图片的字节流进行 base64 编码
        let encoded = base64::engine::general_purpose::STANDARD.encode(png_bytes);

        // 数据内嵌 url
        let data_url = format!("data:image/png;base64,{encoded}");

        // 加入到消息的 content 当中
        content.push(ChatCompletionRequestUserMessageContentPart::ImageUrl(
            ChatCompletionRequestMessageContentPartImageArgs::default()
                .image_url(ImageUrl {
                    url: data_url,
                    detail: None,
                })
                .build()?,
        ));
    }

    // 构造用户消息
    let message = ChatCompletionRequestUserMessageArgs::default()
        .content(content)
        .build()?;

    // 构造请求
    let request = CreateChatCompletionRequestArgs::default()
        .model(model)
        .messages(vec![message.into()])
        .max_tokens(1024u32)
        .build()?;

    // 手动指定 Client 的配置
    let base_url = std::env::var(BAILIAN_BASE_URL)?;
    let api_key = std::env::var(BAILIAN_ALL_MODEL_API_KEY_NAME)?;
    
    let config = OpenAIConfig::new()
        .with_api_base(base_url)
        .with_api_key(api_key);

    let client = async_openai::Client::with_config(config);

    // 获取响应
    let response = client.chat().create(request).await?;

    // 解析响应当中的内容
    response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or_else(|| anyhow::anyhow!("No content in PDF response"))
}




#[cfg(test)]
mod tests {
    use crate::{constant::QWEN_3_8_OMNI_FLASH, tool::file::read_media::pdf::analyze_pdf};

    #[tokio::test]
    async fn test_analyze_pdf() -> anyhow::Result<()> {

        dotenvy::dotenv()?;
        
        let path = r#"C:\Users\yuanj\Desktop\河大VPN.pdf"#;
        
        // WEB 资源是识图才能发现的，看看是否真的做到了
        let query = "这个文件当中说了什么？可用的 WEB 资源都有哪些？";
        
        let result = analyze_pdf(path, query, QWEN_3_8_OMNI_FLASH).await?;
        
        println!("回答：{result}");

        Ok(())
    }
}