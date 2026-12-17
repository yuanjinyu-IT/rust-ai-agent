//! 统一构造发送给大模型的 Message 消息
//! 注意啊，是消息！而不是请求！


use async_openai::types::chat::{
    ChatCompletionMessageToolCall, ChatCompletionMessageToolCalls, ChatCompletionRequestAssistantMessageArgs, ChatCompletionRequestMessage, ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestToolMessageArgs, ChatCompletionRequestUserMessageArgs, ChatCompletionToolChoiceOption, ChatCompletionTools, CreateChatCompletionRequestArgs, FunctionCall,
};

use crate::{agent::event::ContentItem, llm::adapt_deepseek::insert_reasoning_content_with_deepseek, tool::Tool};

/// 发送给大模型的请求消息
pub struct LlmRequest {
    /// 系统提示词（指令）
    pub instructions: Vec<String>,
    /// 执行上下文当中的内容（来自于事件）
    pub contents: Vec<ContentItem>,
    /// 工具列表
    pub tools: Option<Vec<Box<dyn Tool>>>,
    /// 工具选择（针对 final_answer 工具）
    pub tool_choice: ToolChoice,
}

impl LlmRequest {
    /// 新建一个 LlmRequest
    pub fn new(instructions: Vec<String>, contents: Vec<ContentItem>) -> Self {
        Self {
            instructions,
            contents,
            tools: None,
            tool_choice: ToolChoice::default(),
        }
    }

    /// 设置工具集
    /// 方式链式调用
    pub fn with_tools(mut self, tools: Vec<Box<dyn Tool>>) -> Self {
        self.tools = Some(tools);
        self
    }

    /// 设置 final_answer工具的选择
    pub fn with_tool_choice(mut self, tool_choice: ToolChoice) -> Self {
        self.tool_choice = tool_choice;
        self
    }

    /// 添加系统指令
    pub fn append_instruction(&mut self, instruction: String) {
        self.instructions.push(instruction);
    }

    /// 添加一个 content
    pub fn append_content(&mut self, content_item: ContentItem) {
        self.contents.push(content_item);
    }

    /// 关键函数！
    /// 根据 `LlmRequest` 当中的字段来构建符合 API 要求的 **请求消息**（使用 `async_openai` crate 来构建）
    pub fn build_message(&self) -> anyhow::Result<Vec<ChatCompletionRequestMessage>> {
        let mut messages: Vec<ChatCompletionRequestMessage> = Vec::new();

        // 加入系统提示词
        for instruction in self.instructions.iter() {
            messages.push(
                ChatCompletionRequestSystemMessageArgs::default()
                    .content(instruction.to_owned())
                    .build()?
                    .into(),
            )
        }

        // 根据 ContentItem 构造对应消息
        for item in self.contents.iter() {
            match item {
                // 若为 消息 类型
                ContentItem::Message(message) => {
                    if message.role == "user" {
                        messages.push(
                            ChatCompletionRequestUserMessageArgs::default()
                                .content(message.content.to_owned())
                                .build()?
                                .into(),
                        );
                    } else {
                        messages.push(
                            ChatCompletionRequestAssistantMessageArgs::default()
                                .content(message.content.to_owned())
                                .build()?
                                .into(),
                        );
                    }
                }
                // 若为 工具调用请求
                ContentItem::ToolCall(tool_call) => {
                    // 先转为 async_openai 当中定义的 ToolCalls
                    let tool_call =
                        ChatCompletionMessageToolCalls::Function(ChatCompletionMessageToolCall {
                            id: tool_call.tool_call_id.clone(),
                            function: FunctionCall {
                                name: tool_call.name.clone(),
                                arguments: tool_call.arguments.to_string(),
                            },
                        });
                    

                    // =======================================================
                    // 这里我想说一下 async_openai 这个库设计的比较好的地方，或者是说
                    // 在 Agent 编程当中需要知道的地方。发送给大模型的请求肯定包含大模型以前发过来的消息
                    // 这样才能创造完整的对话历史（LLM API 无状态）。因此构造对话历史的时候需要传入
                    // ChatCompletionRequestAssistantMessage 也就代表了以前大模型发回来的内容
                    // =======================================================

                    

                    // ！关键点！
                    // 当前这个工具调用请求，可能是大模型发来的多个工具调用请求当中的其中一个
                    // 如果是的话，需要将这个工具调用请求的消息和已经保存的大模型工具调用请求的消息拼到一起
                    // 这样才是完整的对话历史！
                    if let Some(ChatCompletionRequestMessage::Assistant(last)) = messages.last_mut()
                    {
                        // 当前 messages 的最后一条是大模型的消息
                        // 那么就需要将这个工具调用请求加入到当前最后一条消息的 tool_calls 当中
                        // 这里的 get_or_insert_with 也有点防御性编程的意思
                        last.tool_calls.get_or_insert_with(Vec::new).push(tool_call);
                    } else {

                        // 最后一条不是大模型的消息
                        // 那么就新建一条大模型的消息
                        messages.push(
                            ChatCompletionRequestAssistantMessageArgs::default()
                                .tool_calls(vec![tool_call])
                                .build()?
                                .into(),
                        );
                    }
                },
                // 若为工具调用结果
                ContentItem::ToolResult(tool_result) => {
                    messages.push(
                        // 额外说一点：工具调用结果需要发给大模型，对于大模型来说仍然算是请求
                        // 因此 `async_openai` 这个库的设计就是 工具执行结果 == ChatCompletionRequestToolMessage
                        ChatCompletionRequestToolMessageArgs::default()
                            .tool_call_id(tool_result.tool_call_id.clone())
                            .content(tool_result.content.to_owned())
                            .build()?
                            .into(),
                    );
                }
            }
        }

        Ok(messages)
    }


    /// 根据 LlmRequest 当中的内容来构造满足 DeepSeek API 要求的 **请求**
    /// 主要是为了解决 `reasoning_content` 字段的问题
    /// 
    /// 思路是先利用 `async_openai` 当中已有的请求类型构造一个完整的请求之后再插入 `reasoning_content` 字段
    /// 直接返回 Value 类型
    pub fn build_request_adapt_deepseek(&self, model: impl Into<String>, max_tokens: u32, tools: Vec<ChatCompletionTools>, tool_choice: ChatCompletionToolChoiceOption) -> anyhow::Result<serde_json::Value> {

        let mut messages: Vec<ChatCompletionRequestMessage> = Vec::new();

        // 辅助变量，记录索引
        let mut idx = 0usize;
        // 存储 assistant 消息的索引和内容
        let mut assistant_message_idx: Vec<(usize, Option<String>)> = Vec::new();


        for instruction in self.instructions.iter() {
            messages.push(
                ChatCompletionRequestSystemMessageArgs::default()
                    .content(instruction.to_owned())
                    .build()?
                    .into(),
            );
            
            idx += 1;
        }

        for item in self.contents.iter() {
            match item {
                ContentItem::Message(message) => {
                    if message.role == "user" {
                        messages.push(
                            ChatCompletionRequestUserMessageArgs::default()
                                .content(message.content.to_owned())
                                .build()?
                                .into(),
                        );
                    } else {
                        messages.push(
                            ChatCompletionRequestAssistantMessageArgs::default()
                                .content(message.content.to_owned())
                                .build()?
                                .into(),
                        );
                        
                        let reasoning_content = message.reasoning_content.clone();
                        assistant_message_idx.push((idx,reasoning_content));
                    }
                }
                ContentItem::ToolCall(tool_call) => {
                    // ToolCall 这里的逻辑是尤其需要处理的！
                    // 因为目前在保存并发工具调用的时候，一个工具调用就是一个 Event，并没有将全部的并发工具调用拼到一个 event 当中！！！
                    // 是在 build 副本的逻辑当中，将其正确拼到一起了（即为再合并到 “一个 Event <---> 一个 Assistant 消息”
                    // 
                    // 为了方便实现，我在保存 reasoning_content 的时候，每一个 ToolCall 即便是并发的 ToolCall 都保存了一个 reasoning_content 
                    // 那么这里就需要着重处理了 


                    // 记录内容
                    let reasoning_content = tool_call.reasoning_content.clone();

                    let tool_call =
                        ChatCompletionMessageToolCalls::Function(ChatCompletionMessageToolCall {
                            id: tool_call.tool_call_id.clone(),
                            function: FunctionCall {
                                name: tool_call.name.clone(),
                                arguments: tool_call.arguments.to_string(),
                            },
                        });
                    

                    if let Some(ChatCompletionRequestMessage::Assistant(last)) = messages.last_mut()
                    {
                        last.tool_calls.get_or_insert_with(Vec::new).push(tool_call);
                    } else {
                        messages.push(
                            ChatCompletionRequestAssistantMessageArgs::default()
                                .tool_calls(vec![tool_call])
                                .build()?
                                .into(),
                        );

                        // 在第一次构造这个 assistant 消息的时候，就保存这个 reasoning_content 
                        // 那么，即便是后续并发调用的工具来了，也不会重复保存或者说记录同样的 reasoning_content 
                        assistant_message_idx.push((idx,reasoning_content));
                    }

                },
                ContentItem::ToolResult(tool_result) => {
                    messages.push(
                        ChatCompletionRequestToolMessageArgs::default()
                            .tool_call_id(tool_result.tool_call_id.clone())
                            .content(tool_result.content.to_owned())
                            .build()?
                            .into(),
                    );
                }
            }
            idx += 1;
        }

        // 利用 async_openai 构造完整请求
        let request = CreateChatCompletionRequestArgs::default()
            .model(model)
            .max_tokens(max_tokens)
            .tools(tools) 
            .tool_choice(tool_choice) 
            .messages(messages)
            .build()?;

        let mut request_value = serde_json::to_value(&request)?;

        // request_value 中插入 reasoning_content 字段
        insert_reasoning_content_with_deepseek(&mut request_value, assistant_message_idx)?;


        Ok(request_value)
        
    }

}




/// final_answer 工具的选择
/// 派生 Default
#[derive(Debug, Default)]
pub enum ToolChoice {
    /// 默认为 Auto
    /// （其实代码当中代表了不需要，或者说没有 final_answer 工具）
    #[default]
    Auto,
    /// 需要 final_answer 工具
    /// 大模型通过 final_anwer 工具来输出最终的结果
    Required,
}




#[cfg(test)]
mod tests {
    use async_openai::types::chat::{ChatCompletionToolChoiceOption, ToolChoiceOptions};

    use crate::{agent::event::{ContentItem, Message, ToolCall}, llm::llm_request::LlmRequest};



    #[test]
    fn test_build_request_adapt_deepseek() -> anyhow::Result<()> {

        let contents = vec![
            ContentItem::Message(Message{
                role: "user".to_owned(),
                content: "你好啊，DeepSeek".to_owned(),
                reasoning_content: None,
            }),
            ContentItem::Message(Message { 
                role: "assistant".to_owned(), 
                content: "你好，我是你的私人助手，今天开心嘛？".to_owned(), 
                reasoning_content: Some("用户向我打招呼，我要礼貌回应".to_string()), 
            }),
            ContentItem::ToolCall(ToolCall{
                tool_call_id: "测试工具调用 id 会不会触发收集 reasoning_content".to_string(),
                name: "测试工具".to_string(),
                arguments: serde_json::Value::String("参数".to_string()),
                reasoning_content: Some("用户需要测试在工具调用的时候，是否触发了 reasoning_content".to_owned())
            })
        ];

        let instructions = vec![
            String::from("系统提示词1"),
            String::from("系统提示词2"),
        ];

        let llm_request = LlmRequest::new(instructions, contents);

        let request_value = llm_request.build_request_adapt_deepseek("deepseek/flash", 2048, vec![], ChatCompletionToolChoiceOption::Mode(ToolChoiceOptions::Required))?;


        println!("\n看看 Value:\n{request_value}");


        Ok(())
    }


}

