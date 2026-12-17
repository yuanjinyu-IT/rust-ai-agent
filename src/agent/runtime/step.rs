//! Agent 执行 **一步** 的相关代码
//! 这里的一步指的是 `ReAct` 循环当中的 `think-act`
//! think-act 执行完了之后代表一步



use anyhow::Ok;
use async_openai::config::OpenAIConfig;

use crate::{
    agent::{
        context::ExecutionContext,
        event::{AgentEvent, ContentItem, Message, ToolResultStatus},
        model::Agent,
    },
    constant::FINAL_ANSWER_TOOL_NAME,
};


impl Agent {
    /// Agent 执行**一步**的函数
    /// 
    /// 传入 client 和 执行上下文
    pub async fn step(
        &self,
        client: &async_openai::Client<OpenAIConfig>,
        context: &mut ExecutionContext,
    ) -> anyhow::Result<StepResult> {
        
        // 首先制作请求副本
        // 在请求副本制作当中已经进行了审批结果的检查和模型调用前的 callback
        let llm_request = self.prepare_llm_request(context).await?;
        
        // 调用大模型
        let response = self.think(client, llm_request).await?;

        let choice = response
            .choices
            .into_iter()
            .next()
            .ok_or_else(||anyhow::anyhow!("Model returned no choices"))?;

        // 得到结束原因
        let finish_reason = choice.finish_reason;
        // 得到回复消息
        let response_message = choice.message;

        if let Some(tool_calls) = response_message.tool_calls {
            // 如果存在工具调用

            // 就执行工具
            self.act_all(&tool_calls, context).await?;

            // 如果存在 final_answer 工具的输出
            // 那么就代表本次执行结束了
            if let Some(output) = self.final_answer_output(context) {
                return Ok(StepResult::Final(output));
            }
        } else if let Some(content) = response_message.content {
            // 不存在工具调用，但是模型有回复

            println!(" AI> {content}"); // 直接打印
            
            // 记录事件
            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent",
                vec![ContentItem::Message(Message::new(
                    "assistant".to_owned(),
                    content.clone(),
                    None,
                ))]
            ));

            // ====================================
            // 这里的修改也是比较大的改动。不再分开写两个
            // 执行函数，而是在运行的过程当中判断是否有
            // final_answer 工具
            // ====================================

            // 如果有 final_answer 工具
            // 那么本次模型输出的内容不代表结束了，需要继续执行
            if self.has_final_answer_tool() {
                return Ok(StepResult::Continue)
            }

            // 走到这里，代表没有 final_answer 工具
            // 没有 final_answer 工具，模型却输出文本了，代表结束
            return Ok(StepResult::Final(content))

        } else {
            // 模型没有输出内容，也没有工具调用

            // 检查是否有拒绝原因，并打印日志
            if let Some(refusal) = &response_message.refusal {
                tracing::warn!("Model refused: {refusal}");
            }

            // 返回一个错误，只展示结束原因和 response_message
            anyhow::bail!(
                "Empty response from model: finish_reason={:?}, message={:?}",
                finish_reason,
                response_message
            );
        }

        // 如果能走到这里，说明存在工具调用，但是不存在 final_answer 工具调用
        // 因此需要继续执行
        Ok(StepResult::Continue)
        
    }


    /// 适配调用 DeepSeek 大模型的 Agent 
    /// 执行**一步**的函数
    /// 
    /// 传入 client 和 执行上下文
    pub async fn step_adapt_deepseek(
        &self,
        client: &async_openai::Client<OpenAIConfig>,
        context: &mut ExecutionContext,
    ) -> anyhow::Result<StepResult> {
        
        let llm_request = self.prepare_llm_request(context).await?;
        
        // 调用 DeepSeek 大模型
        let response = self.think_adapt_deepseek(client, llm_request).await?;

        let choice = response
            .choices
            .into_iter()
            .next()
            .ok_or_else(||anyhow::anyhow!("Model returned no choices"))?;

        let finish_reason = choice.finish_reason;
        let response_message = choice.message;

        if let Some(tool_calls) = response_message.inner.tool_calls {
            // 存在工具调用的时候也会有 思维链
            
            let reasoning_content = response_message.reasoning_content.clone().unwrap_or_default();
            
            println!(" AI(reasoning_content)> {reasoning_content}"); // 打印思维链


            self.act_all_adapt_deepseek(&tool_calls, context, response_message.reasoning_content.clone()).await?;

            if let Some(output) = self.final_answer_output(context) {
                return Ok(StepResult::Final(output));
            }

        } else if let Some(content) = response_message.inner.content {
            // 没有工具调用，但是存在回答的化，肯定有思维链条


            let reasoning_content = response_message.reasoning_content.unwrap_or_default();

            println!(" AI(reasoning_content)> {reasoning_content}"); // 打印思维链
            println!(" AI(content)> {content}"); // 打印结果
            
            // 记录事件
            context.session.add_event(AgentEvent::new(
                context.execution_id.clone(),
                "agent",
                vec![ContentItem::Message(Message::new(
                    "assistant".to_owned(),
                    content.clone(),
                    Some(reasoning_content),
                ))]
            ));


            if self.has_final_answer_tool() {
                return Ok(StepResult::Continue)
            }

            return Ok(StepResult::Final(content))

        } else {

            if let Some(refusal) = &response_message.inner.refusal {
                tracing::warn!("Model refused: {refusal}");
            }

            anyhow::bail!(
                "Empty response from model: finish_reason={:?}, message={:?}",
                finish_reason,
                response_message
            );
        }


        Ok(StepResult::Continue)
        
    }

    /// 获取 `final_answer` 工具的输出
    /// 可以为空
    pub fn final_answer_output(&self, context: &ExecutionContext) -> Option<String> {
        
        // 根本没有 final_answer 工具
        if !self.has_final_answer_tool() {
            return None;
        }

        // 查找 final_answer 工具的结果
        context
            .session
            .events
            .iter()
            .flat_map(|ev|ev.content.iter())
            .rev() // 倒着查，更快
            .find_map(|item| match item {
                // ToolResult 类型
                // 名字匹配
                // 且结果成功，直接返回
                ContentItem::ToolResult(r)
                    if r.name == FINAL_ANSWER_TOOL_NAME 
                        && matches!(r.status, ToolResultStatus::Success) => 
                {
                    Some(r.content.clone())
                },
                _ => None
            })
    }
}



/// 执行一步的结果
pub enum StepResult {
    /// 需要继续执行
    Continue,
    /// 产生最终结果
    Final(String),
}
