//! Agent 的运行时
//! 也就是运行 Agent 的相关代码
//! 
//! ## 重构前后不同
//! 
//! ### `final_answer` 工具
//! 
//! 目前启用 `final_answer` 工具需要在 `tool.rs` 当中传递
//! 代码能自动根据有无 `final_answer` 工具来调整
//! 
//! --- 
//! 
//! ### `HITL` 实现逻辑
//! 
//! 在这里写上当前的 `HITL` 逻辑和重构前的不同
//! - 重构前：在 state 当中保存审批请求和审批结果
//! - 重构后：在 session 当中保存审批请求，在 state 当中保存审批结果
//! 
//! --- 
//! 
//! ### context.session.events 当中 ContentItem 当中放置方式
//! 
//! 针对的是**发生并发工具调用**的时候
//! 
//! - 重构前：`ToolCall` 在一起，`ToolResult` 在一起
//! - 重构后：一个 `ToolCall` 一个 `ToolResult`
//! 
//! `prepare_llm_request` 函数可以将发送给大模型的 `ToolCall` 消息正确处理
//! 但 `ToolResult` 还是分开的一条一条的。不过这个应该无所谓。
//! 
//! 但是会影响到滑动窗口的逻辑！


use serde::de::DeserializeOwned;

use crate::agent::{
    context::ExecutionContext,
    event::{AgentEvent, ContentItem, Message},
    model::{Agent, AgentResult, AgentStatus},
    runtime::step::StepResult,
    tool_confirmation::ToolConfirmation,
};

pub mod act;
pub mod step;
pub mod think;

impl Agent {
    /// Agent 运行的主函数！
    /// 
    /// 这里的 `T: DeserializeOwned` 和 `final_answer` 那里的原因是一样的
    /// 返回类型 `AgentResult<T>`
    /// 
    /// 将原来的 `run` 和 `run_structured` 写在一起了
    /// 可以返回 文本 / 结构化数据 
    pub async fn run<T: DeserializeOwned>(
        &self,
        user_prompt: &str,
        session_id: &str,
        tool_confirmations: Option<Vec<ToolConfirmation>>, // 审批结果必须是调用 run 函数的函数 A 来传递进来的，在 run 函数执行期间会产生审批
    ) -> anyhow::Result<AgentResult<T>> {
        
        // 每次执行先 创建 / 得到 对应 Session
        // 暂且没有使用 user_id
        let session = self.session_manager.get_or_create(session_id, None).await?;
        // 创建本次执行的执行上下文
        let mut context = ExecutionContext::new(session);

        // 用户当前输入不为空，代表是首次运行
        // 只有当存在审批结果的时候，才可能什么也不输入
        // （利用空字符串代替了原来的 Option<&str> 逻辑）
        if !user_prompt.is_empty() {

            // 新建事件并加入执行上下文当中
            let user_event = AgentEvent::new(
                context.execution_id.clone(),
                "user".to_owned(),
                vec![ContentItem::Message(Message::new(
                    "user".to_owned(),
                    user_prompt.to_owned(),
                    None,
                ))]
            );

            context.session.add_event(user_event);
        }

        // 如果存在审批结果，那么就加入到 state 当中
        // 后续构造请求副本的时候会处理相关内容
        // 在 `prepare_llm_request` 函数当中
        if let Some(confirmations) = tool_confirmations {
            let value = serde_json::to_value(&confirmations)?;
            context
                .session
                .state
                .insert("tool_confirmations".to_string(), value);
        }

        // 这里直接默认 Client 即可
        let client = async_openai::Client::new();
        
        println!("You> {user_prompt}"); // 直接打印了我丢


        // Agent 循环
        loop {
            // 先检查迭代次数
            if context.current_step >= self.max_steps {
                anyhow::bail!(
                    "Agent exceeded the maximum of {} steps without a final answer",
                    self.max_steps
                );
            }

            // 执行一步 think-act，看当前这一步的执行结果
            match self.step(&client, &mut context).await? {
                // 需要继续执行
                StepResult::Continue => {
                    // 步数加一
                    context.increment_step();
                    
                    // 如果有工具调用审批请求
                    if !context.session.pending_tool_calls.is_empty() {
                        // 保存当前会话
                        self.session_manager.save(context.session.clone()).await?;
                        // 返回结果
                        return Ok(AgentResult::new(
                            None,
                            context,
                            AgentStatus::PendingConfirmation,
                        ));
                    }
                    
                },
                // 执行完毕
                StepResult::Final(final_result) => {
                    
                    // 不论是否有 final_answer 工具，都将其转为 Value 类型
                    let value = if self.has_final_answer_tool() {
                        serde_json::from_str::<serde_json::Value>(&final_result)?
                    } else {
                        serde_json::Value::String(final_result.clone())
                    };

                    // 保存会话
                    self.session_manager.save(context.session.clone()).await?;

                    // 修改执行上下文当中的 final_result 字段！
                    // 否则一直是 None！！！
                    context.final_result = Some(final_result);


                    // run 函数返回前，执行 任务完成后的回调
                    // 直接执行即可，这里的应该是 BroadCast 类型的回调
                    // 也可能是 Pipeline
                    // 但是因为只有一个回调函数，也无法断定
                    for callback in &self.after_task_callbacks {
                        callback.after_task_call(&context.session).await;
                    }

                    
                    // 返回最终结果
                    return Ok(AgentResult::new(
                        serde_json::from_value(value)?, // 将其转为指定类型（可以是一个 struct 也可以是一个 String，若为前者需要使用 final_answer 工具）
                        context,
                        AgentStatus::Complete,
                    ));
                }
            }
        }
    }

    /// DeepSeek 大模型
    /// Agent 运行的主函数！
    /// 
    /// 这里的 `T: DeserializeOwned` 和 `final_answer` 那里的原因是一样的
    /// 返回类型 `AgentResult<T>`
    /// 
    /// 将原来的 `run` 和 `run_structured` 写在一起了
    /// 可以返回 文本 / 结构化数据 
    pub async fn run_adapt_deepseek<T: DeserializeOwned>(
        &self,
        user_prompt: &str,
        session_id: &str,
        tool_confirmations: Option<Vec<ToolConfirmation>>, // 审批结果必须是调用 run 函数的函数 A 来传递进来的，在 run 函数执行期间会产生审批
    ) -> anyhow::Result<AgentResult<T>> {
        

        let session = self.session_manager.get_or_create(session_id, None).await?;

        let mut context = ExecutionContext::new(session);

        if !user_prompt.is_empty() {


            let user_event = AgentEvent::new(
                context.execution_id.clone(),
                "user".to_owned(),
                vec![ContentItem::Message(Message::new(
                    "user".to_owned(),
                    user_prompt.to_owned(),
                    None,
                ))]
            );

            context.session.add_event(user_event);
        }

 
        if let Some(confirmations) = tool_confirmations {
            let value = serde_json::to_value(&confirmations)?;
            context
                .session
                .state
                .insert("tool_confirmations".to_string(), value);
        }


        let client = async_openai::Client::new();
        
        println!("You> {user_prompt}"); 



        loop {

            if context.current_step >= self.max_steps {
                anyhow::bail!(
                    "Agent exceeded the maximum of {} steps without a final answer",
                    self.max_steps
                );
            }


            match self.step_adapt_deepseek(&client, &mut context).await? {

                StepResult::Continue => {

                    context.increment_step();
                    

                    if !context.session.pending_tool_calls.is_empty() {

                        self.session_manager.save(context.session.clone()).await?;

                        return Ok(AgentResult::new(
                            None,
                            context,
                            AgentStatus::PendingConfirmation,
                        ));
                    }
                    
                },

                StepResult::Final(final_result) => {
                    

                    let value = if self.has_final_answer_tool() {
                        serde_json::from_str::<serde_json::Value>(&final_result)?
                    } else {
                        serde_json::Value::String(final_result.clone())
                    };


                    self.session_manager.save(context.session.clone()).await?;


                    context.final_result = Some(final_result);

                    for callback in &self.after_task_callbacks {
                        callback.after_task_call(&context.session).await;
                    }

                
                    return Ok(AgentResult::new(
                        serde_json::from_value(value)?, 
                        context,
                        AgentStatus::Complete,
                    ));
                }
            }
        }
    }
}
