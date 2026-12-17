//! 调用大模型

use async_openai::{
    config::OpenAIConfig,
    types::chat::{
        ChatCompletionToolChoiceOption, CreateChatCompletionRequestArgs,
        CreateChatCompletionResponse, ToolChoiceOptions,
    },
};

use crate::{agent::model::Agent, constant::DEEPSEEK_FLASH, llm::{adapt_deepseek::DeepSeekResponse, llm_request::LlmRequest}};

impl Agent {
    /// 调用大模型
    pub async fn think(
        &self,
        client: &async_openai::Client<OpenAIConfig>,
        llm_request: LlmRequest,
    ) -> anyhow::Result<CreateChatCompletionResponse> {

        // 利用 LlmRequest 构造消息列表
        let messages = llm_request.build_message()?;

        // 根据 LlmRequest 的 tool_choice 的值来设置发送给大模型的请求当中的工具选择情况
        // 它的意图其实是，如果存在 final_answer 工具，那么就要求大模型每一轮都必须调用工具
        // 否则的话，就自动抉择
        let tool_choice = match llm_request.tool_choice {
            crate::llm::llm_request::ToolChoice::Auto => {
                ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Auto)
            }
            crate::llm::llm_request::ToolChoice::Required => {
                ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Required)
            }
        };
        
        // 构造请求
        let request = CreateChatCompletionRequestArgs::default()
            .model(DEEPSEEK_FLASH) // ！！！！！！这里最好是 GPT 系列模型！！！！！！
            .max_tokens(2048u32)
            .tools(self.tool_definitions()) // 在 model.rs 当中定义的函数，将 ToolBox 转化为符合 async_openai 要求的工具集合
            .tool_choice(tool_choice) // 设置工具选择情况
            .messages(messages)
            .build()?;

        let response= client.chat().create(request).await?;

        Ok(response)

    }


    /// 适配调用 DeepSeek 大模型
    pub async fn think_adapt_deepseek(
        &self,
        client: &async_openai::Client<OpenAIConfig>,
        llm_request: LlmRequest,
    ) -> anyhow::Result<DeepSeekResponse> {

        // 根据 LlmRequest 的 tool_choice 的值来设置发送给大模型的请求当中的工具选择情况
        // 它的意图其实是，如果存在 final_answer 工具，那么就要求大模型每一轮都必须调用工具
        // 否则的话，就自动抉择
        let tool_choice = match llm_request.tool_choice {
            crate::llm::llm_request::ToolChoice::Auto => {
                ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Auto)
            }
            crate::llm::llm_request::ToolChoice::Required => {
                ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Required)
            }
        };

        // 利用 LlmRequest 构造完整请求
        let request = llm_request.build_request_adapt_deepseek(DEEPSEEK_FLASH, 32192u32, self.tool_definitions(), tool_choice)?;
        
        // 得到响应
        let response = client.chat().create_byot(request).await?;

        Ok(response)

    }

}
