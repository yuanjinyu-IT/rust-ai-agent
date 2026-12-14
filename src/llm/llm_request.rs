//! 统一构造发送给大模型的 Message 消息
//! 注意啊，是消息！而不是请求！


use async_openai::types::chat::{
    ChatCompletionMessageToolCall, ChatCompletionMessageToolCalls,
    ChatCompletionRequestAssistantMessageArgs,
    ChatCompletionRequestMessage,
    ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestToolMessageArgs,
    ChatCompletionRequestUserMessageArgs, FunctionCall,
};

use crate::{agent::event::ContentItem, tool::Tool};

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
    /// 根据 `LlmRequest` 当中的字段来构建符合 API 要求的 请求消息（使用 `async_openai` crate 来构建）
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
