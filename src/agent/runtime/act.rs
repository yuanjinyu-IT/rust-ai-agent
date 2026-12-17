//! 执行工具调用
//! 
//! 通过下面的代码能够发现，这次在记录事件的时候，并没有将并发调用当中的 `ToolCall` 一起记录，且没有将 `ToolResult` 一起记录
//! 其实 `ToolCall` 倒是无所谓的，因为在 `LlmRequest` 的 `build_messages()` 函数当中会重新整理 `ToolCall` 发给大模型
//! 大模型看到的 `ToolResult` 也不是一个整体，而是一个一个的结果（其实重构前的代码亦是如此，也是一个一个的结果，而不是将并发工具调用的结果都放在一个列表当中）
//! 
//! # ！！！我觉得这样做的优点在于滑动窗口更方便了！！！
//! 因为现在是一个 ToolCall 一个 ToolResult！
//! 牛逼，细
//! 
//! --- 
//! 
//! 还有一点吧，就是请求审批写到 Session 当中，没有在 State 当中（请求审批要跨会话）
//! 审批的结果写到了 State 当中（结果不需要跨会话，因为会带着结果传递）

use async_openai::types::chat::{
    ChatCompletionMessageToolCall, ChatCompletionMessageToolCalls, ChatCompletionRequestMessage,
    ChatCompletionRequestToolMessageArgs,
};

use crate::agent::{
    context::ExecutionContext,
    event::{AgentEvent, ContentItem, ToolCall, ToolResult, ToolResultStatus},
    model::Agent,
    tool_confirmation::PendingToolCall,
};

impl Agent {

    /// 执行全部工具调用的函数
    /// 
    /// ## 注意点
    /// 1. 在这里需要加入回调逻辑（工具相关的两个节点）
    /// 2. 若工具的调用当中如果需要人工审批，那么就要写入会话当中并保存（和之前不同，之前是写入 state 当中）
    pub async fn act_all(
        &self,
        tool_calls: &[ChatCompletionMessageToolCalls],
        context: &mut ExecutionContext,
    ) -> anyhow::Result<()> {
        
        // 遍历工具调用请求
        for toolcall in tool_calls {
            match toolcall {
                ChatCompletionMessageToolCalls::Function(tool_call) => {
                    // 当前工具存在 且 需要审批
                    if let Some(tool) = self.toolbox.get(&tool_call.function.name) 
                        && tool.requires_confirmation()
                    {

                        let arguments = serde_json::from_str(&tool_call.function.arguments).unwrap_or(serde_json::Value::Null);

                        // 记录这个事件
                        // 这里对于需要审批类型的工具调用是分开记录了！！！
                        // 也就是说，如果大模型的并发工具调用请求当中有多个需要审批的工具调用
                        // 那么在记录 ContentItem 的时候，是分开记录的
                        // （其实无所谓，因为在 prepare_llm_request 函数当中，对于这一点还是处理了。因为工具调用请求只能是大模型发来的。哦~~~ 那确实没毛）
                        context.session.add_event(AgentEvent::new(
                            context.execution_id.clone(),
                            "assistant",
                            vec![ContentItem::ToolCall(ToolCall::new(
                                tool_call.id.clone(),
                                tool_call.function.name.clone(),
                                arguments.clone(),
                                None,
                            ))]
                        ));

                        // 将当前审批写入到会话当中
                        context.session.add_pending_tool_call(PendingToolCall::new(
                            tool_call.clone(),
                            tool.get_confirmation_message(&arguments),
                        ));
                        continue;
                    }
                    // 否则就执行工具调用
                    self.act(tool_call, context).await?;
                },
                // Custom 类型工具调用
                // 因为没有实现，所以直接 打印日志、记录事件
                ChatCompletionMessageToolCalls::Custom(custom_tool_call) => {
                    tracing::info!("Custom tool call not implemented");
                    context.session.add_event(AgentEvent::new(
                        context.execution_id.clone(),
                        "agent", // 没有 tool 了，只有 agent 了
                        vec![ContentItem::ToolResult(ToolResult::new(
                            custom_tool_call.id.clone(),
                            custom_tool_call.custom_tool.name.clone(),
                            ToolResultStatus::Error,
                            "Custom tool call not implemented".to_owned(),
                        ))],
                    ));
                }
            }
        }

        Ok(())
    }

    /// 执行单个工具调用
    /// 
    /// 直接执行就可以了，因为 `HITL` 的逻辑不是在这个函数当中
    /// 不过需要加入回调的逻辑了
    async fn act(
        &self,
        tool_call: &ChatCompletionMessageToolCall,
        context: &mut ExecutionContext,
    ) -> anyhow::Result<ChatCompletionRequestMessage> {
        
        let tool_call_id = tool_call.id.clone();
        let tool_name = tool_call.function.name.clone();
        let args_json = tool_call.function.arguments.clone();

        // 记录事件
        context.session.add_event(AgentEvent::new(
            context.execution_id.clone(),
            "assistant",
            vec![ContentItem::ToolCall(ToolCall::new(
                tool_call_id.clone(),
                tool_name.clone(),
                serde_json::from_str(&args_json)?,
                None,
            ))],
        ));

        tracing::info!("Tool call request ({tool_call_id}): {tool_name} with args: {args_json}");

        
        let tool = self.toolbox.get(&tool_name);

        // 工具执行前的回调
        // 短链路式

        let mut before_callback_result = None;
        for callback in self.before_tool_callbacks.iter() {
            before_callback_result = callback.call(context, tool_call).await;
            if before_callback_result.is_some() {
                break;
            }
        }

        // 如果工具执行前的回调有值
        // 那么不再执行当前工具，直接记录事件
        if let Some(before_callback_result) = before_callback_result {
            // 记录当前事件
            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent", // 只有 agent 了
                vec![ContentItem::ToolResult(ToolResult::new(
                    tool_call_id.clone(),
                    tool_name.clone(),
                    ToolResultStatus::Success,
                    before_callback_result.clone(),
                ))]
            ));

            // 这里返回结果当中构造的结构体
            // 其实并没有被使用上！
            // 哪怕返回类型为 () 都可以
            Ok(
                ChatCompletionRequestToolMessageArgs::default()
                    .tool_call_id(tool_call_id.clone())
                    .content(before_callback_result)
                    .build()?
                    .into() // 将 ChatCompletionRequestToolMessage 转化为 ChatCompletionRequestMessage
            )
        } else {

            // 工具执行前的回调没有值
            // 也就是当前工具继续执行

            // 判断是否存在对应工具，若有就执行，没有就返回错误
            let tool_result = match tool {
                Some(tool) => tool.execute(&args_json, context).await,
                None => Err(anyhow::anyhow!( // 我感觉这里需要是 Err！
                    "Tool error: unable to get tool: {tool_name} from ToolBox."
                )),
            };

            // 根据 tool_result 构造 status 和 content（工具执行状态， 工具返回结果）
            let (status, content) = match tool_result {
                Ok(result) => {
                    tracing::info!("Tool call result ({tool_call_id}): {result}");
                    (ToolResultStatus::Success, result)
                },
                // 上面那里就得是 Err
                Err(err) => {
                    let msg = format!("Tool call failed ({tool_call_id}): {}", err);
                    tracing::info!("{msg}");
                    (ToolResultStatus::Error, msg)
                }
            };

            // 工具执行后的回调
            // 也改为短链路式了
            let mut after_callback_result = None;
            for callback in self.after_tool_callbacks.iter() {
                after_callback_result = callback.call(context, tool_call, &content).await;
                if after_callback_result.is_some() {
                    break;
                }
            }

            // 获得回调执行后的结果 或者是 原来的工具调用结果
            // 这里使用了 `unwrap_or()` 很方便的
            // 如果 after_callback_result 有值，那么就是修改后的结果
            // 如果没有值，就用原来的工具执行结果 content
            let result = after_callback_result.unwrap_or(content);

            // 记录事件
            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent", // 只有 agent 了
                vec![ContentItem::ToolResult(ToolResult::new(
                    tool_call_id.clone(),
                    tool_name.clone(),
                    status,
                    result.clone(), // 存储修改后的结果
                ))],
            ));


            // 和前面一样，这里的返回类型其实没什么用
            Ok(
                ChatCompletionRequestToolMessageArgs::default()
                    .tool_call_id(tool_call_id.clone())
                    .content(result.clone())
                    .build()?
                    .into() // 将 ChatCompletionRequestToolMessage 转化为 ChatCompletionRequestMessage
            )
        }
    }





    /// 适配 DeepSeek 大模型
    /// 
    /// 执行全部工具调用的函数
    /// 
    /// ## 注意点
    /// 1. 在这里需要加入回调逻辑（工具相关的两个节点）
    /// 2. 若工具的调用当中如果需要人工审批，那么就要写入会话当中并保存（和之前不同，之前是写入 state 当中）
    pub async fn act_all_adapt_deepseek(
        &self,
        tool_calls: &[ChatCompletionMessageToolCalls],
        context: &mut ExecutionContext,
        reasoning_content: Option<String>,
    ) -> anyhow::Result<()> {
        

        for toolcall in tool_calls {
            match toolcall {
                ChatCompletionMessageToolCalls::Function(tool_call) => {

                    if let Some(tool) = self.toolbox.get(&tool_call.function.name) 
                        && tool.requires_confirmation()
                    {

                        let arguments = serde_json::from_str(&tool_call.function.arguments).unwrap_or(serde_json::Value::Null);

                        // 工具调用请求的 Event 
                        // 需要审批的工具调用请求
                        // 这里必须要注意，面对并发工具调用请求的时候，一个工具调用是一个 Event 进行存储了！
                        // 每次我都将 reasoning_content 克隆进去了
                        // 但是在构建请求副本的时候，可以自动解决这个问题，就是模型看到的仍然只有一个 reasoning_content
                        // 即便是并发工具调用请求
                        context.session.add_event(AgentEvent::new(
                            context.execution_id.clone(),
                            "assistant",
                            vec![ContentItem::ToolCall(ToolCall::new(
                                tool_call.id.clone(),
                                tool_call.function.name.clone(),
                                arguments.clone(),
                                reasoning_content.clone(),
                            ))]
                        ));


                        context.session.add_pending_tool_call(PendingToolCall::new(
                            tool_call.clone(),
                            tool.get_confirmation_message(&arguments),
                        ));
                        continue;
                    }

                    self.act_adapt_deepseek(tool_call, context, reasoning_content.clone()).await?;
                },

                ChatCompletionMessageToolCalls::Custom(custom_tool_call) => {
                    tracing::info!("Custom tool call not implemented");
                    context.session.add_event(AgentEvent::new(
                        context.execution_id.clone(),
                        "agent", 
                        vec![ContentItem::ToolResult(ToolResult::new(
                            custom_tool_call.id.clone(),
                            custom_tool_call.custom_tool.name.clone(),
                            ToolResultStatus::Error,
                            "Custom tool call not implemented".to_owned(),
                        ))],
                    ));
                }
            }
        }

        Ok(())
    }

    /// 执行单个工具调用
    /// 
    /// 直接执行就可以了，因为 `HITL` 的逻辑不是在这个函数当中
    /// 不过需要加入回调的逻辑了
    async fn act_adapt_deepseek(
        &self,
        tool_call: &ChatCompletionMessageToolCall,
        context: &mut ExecutionContext,
        reasoning_content: Option<String>,
    ) -> anyhow::Result<ChatCompletionRequestMessage> {
        
        let tool_call_id = tool_call.id.clone();
        let tool_name = tool_call.function.name.clone();
        let args_json = tool_call.function.arguments.clone();


        context.session.add_event(AgentEvent::new(
            context.execution_id.clone(),
            "assistant",
            vec![ContentItem::ToolCall(ToolCall::new(
                tool_call_id.clone(),
                tool_name.clone(),
                serde_json::from_str(&args_json)?,
                reasoning_content,
            ))],
        ));

        tracing::info!("Tool call request ({tool_call_id}): {tool_name} with args: {args_json}");

        
        let tool = self.toolbox.get(&tool_name);



        let mut before_callback_result = None;
        for callback in self.before_tool_callbacks.iter() {
            before_callback_result = callback.call(context, tool_call).await;
            if before_callback_result.is_some() {
                break;
            }
        }

        if let Some(before_callback_result) = before_callback_result {
            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent", 
                vec![ContentItem::ToolResult(ToolResult::new(
                    tool_call_id.clone(),
                    tool_name.clone(),
                    ToolResultStatus::Success,
                    before_callback_result.clone(),
                ))]
            ));

            Ok(
                ChatCompletionRequestToolMessageArgs::default()
                    .tool_call_id(tool_call_id.clone())
                    .content(before_callback_result)
                    .build()?
                    .into() 
            )
        } else {



            let tool_result = match tool {
                Some(tool) => tool.execute(&args_json, context).await,
                None => Err(anyhow::anyhow!( 
                    "Tool error: unable to get tool: {tool_name} from ToolBox."
                )),
            };


            let (status, content) = match tool_result {
                Ok(result) => {
                    tracing::info!("Tool call result ({tool_call_id}): {result}");
                    (ToolResultStatus::Success, result)
                },

                Err(err) => {
                    let msg = format!("Tool call failed ({tool_call_id}): {}", err);
                    tracing::info!("{msg}");
                    (ToolResultStatus::Error, msg)
                }
            };


            let mut after_callback_result = None;
            for callback in self.after_tool_callbacks.iter() {
                after_callback_result = callback.call(context, tool_call, &content).await;
                if after_callback_result.is_some() {
                    break;
                }
            }


            let result = after_callback_result.unwrap_or(content);


            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent",
                vec![ContentItem::ToolResult(ToolResult::new(
                    tool_call_id.clone(),
                    tool_name.clone(),
                    status,
                    result.clone(), 
                ))],
            ));



            Ok(
                ChatCompletionRequestToolMessageArgs::default()
                    .tool_call_id(tool_call_id.clone())
                    .content(result.clone())
                    .build()?
                    .into() 
            )
        }
    }
}
