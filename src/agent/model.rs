//! `agent` 模块的核心数据类型定义
//! 定义 Agent 结构体，以及相关辅助方法


use std::{collections::HashMap, fmt, sync::Arc};

use async_openai::types::chat::ChatCompletionTools;

use crate::{
    agent::{
        callback::{
            after_task_callback::AfterTaskCallback, after_tool_callback::AfterToolCallback, before_llm_callback::BeforeLlmCallback, before_tool_callback::BeforeToolCallback,
        }, context::ExecutionContext, event::{AgentEvent, ContentItem, ToolResult, ToolResultStatus}, tool_confirmation::ToolConfirmation,
    }, constant::{AGENT_NAME, FINAL_ANSWER_TOOL_NAME}, llm::llm_request::{LlmRequest, ToolChoice}, session::session_manager::{InMemorySessionManager, SessionManager}, tool::ToolBox,
};


/// Agent 结构体
pub struct Agent {
    /// Agent 名称
    pub name: String,
    /// 调用的大模型
    pub model: String,
    /// 指令（系统提示词）
    pub instructions: Vec<String>,
    /// 工具箱
    /// 必须是 Arc<T> 的，这样才能共用
    pub toolbox: Arc<ToolBox>,
    /// 最大执行步数（迭代次数）
    /// 这里的 step 并不是调用一次大模型才算一个步骤
    /// Agent Loop 当中的每一次循环，就算一步
    pub max_steps: usize,
    /// 工具调用前的回调函数列表
    pub before_tool_callbacks: Vec<Arc<dyn BeforeToolCallback>>,
    /// 工具调用后的回调函数列表
    pub after_tool_callbacks: Vec<Arc<dyn AfterToolCallback>>,
    /// 模型调用前的回调函数列表
    pub before_llm_callbacks: Vec<Arc<dyn BeforeLlmCallback>>,
    /// 任务完成后的回调函数列表
    pub after_task_callbacks: Vec<Arc<dyn AfterTaskCallback>>,
    /// 会话管理器
    /// 这里也重构了，使用了 trait 对象的方式
    pub session_manager: Box<dyn SessionManager>,
}

impl Agent {
    /// 新建一个 Agent 
    pub fn new(model: impl Into<String>, instructions: Vec<String>, toolbox: Arc<ToolBox>) -> Self {
        Self {
            model: model.into(),
            instructions,
            toolbox,
            max_steps: 10,
            name: AGENT_NAME.to_owned(),
            before_tool_callbacks: Vec::new(),
            after_tool_callbacks: Vec::new(),
            before_llm_callbacks: Vec::new(),
            after_task_callbacks: Vec::new(),
            // 这样的实现针对于当前只有 InMemorySessionManager 的情况
            // 否则的话，还是应该传递进来 
            session_manager: Box::new(InMemorySessionManager::new()),
        }
    }

    /// 辅助函数
    /// 修改 Agent 的名字，方便链式调用
    pub fn with_name(mut self, name: String) -> Self {
        self.name = name;
        self
    }

    /// 修改最大步数
    pub fn with_max_steps(mut self, max_steps: usize) -> Self {
        self.max_steps = max_steps;
        self
    }

    /// 添加工具调用前的回调函数
    pub fn with_before_tool_callbacks(mut self, callback: Arc<dyn BeforeToolCallback>) -> Self {
        self.before_tool_callbacks.push(callback);
        self
    }

    /// 添加工具调用后的回调函数
    pub fn with_after_tool_callbacks(mut self, callback: Arc<dyn AfterToolCallback>) -> Self {
        self.after_tool_callbacks.push(callback);
        self
    }

    /// 添加模型调用前的回调函数
    pub fn with_before_llm_callbacks(mut self, callback: Arc<dyn BeforeLlmCallback>) -> Self {
        self.before_llm_callbacks.push(callback);
        self
    }


    /// 添加任务完成后的回调函数
    pub fn with_after_task_callbacks(mut self, callback: Arc<dyn AfterTaskCallback>) -> Self {
        self.after_task_callbacks.push(callback);
        self
    }


    /// 添加会话管理器
    /// 这里的 `impl SessionMaagner + 'static` 是有说法的
    /// 相当于是预留了可扩展的类型，如果传入数据库连接的话，也应该是 'static 的
    pub fn with_session_manager(mut self, session_manager: impl SessionManager + 'static) -> Self {
        self.session_manager = Box::new(session_manager);
        self
    }


    /// # 制作请求副本函数
    /// 调用大模型前，从执行上下文当中制作请求副本
    /// 
    /// ## 注意点：
    /// 1. 需要对请求副本进行瘦身操作（利用回调函数）
    /// 2. 检查是否存在工具调用请求的审批结果，如果有就需要处理审批结果！然后加入到请求副本当中
    pub async fn prepare_llm_request(
        &self,
        context: &mut ExecutionContext,
    ) -> anyhow::Result<LlmRequest> {

        // 这里就是在检查工具调用请求的审批结果
        // 有审批结果 且 审批请求非空！
        // 那么就对其进行处理！
        if !context.session.pending_tool_calls.is_empty() 
            && context.session.state.contains_key("tool_confirmations") 
        {   
            // 获得处理后的结果
            let process_confirmation_results = self.process_confirmations(context).await?;

            // 防御编程
            // 处理结果非空
            if !process_confirmation_results.is_empty() {
                // 那么就添加一个事件
                // 代表获得了结果
                context.session.add_event(AgentEvent::new(
                    context.execution_id.clone(),
                    "tool",
                    process_confirmation_results
                ));
            }

            // 从执行上下文当中移除对应标记
            context.session.pending_tool_calls.clear();
            context.session.state.remove("tool_confirmations");
        }

        // 新增的逻辑
        // 检查工具箱当中是否有 final_answer 工具
        // 并保存这个工具选择
        // 这会影响后续构造的请求
        let tool_choice = if self.has_final_answer_tool() {
            ToolChoice::Required
        } else {
            ToolChoice::Auto
        };

        // 从上下文当中收集 ContentItem
        let content_items = context
            .session
            .events
            .iter()
            .flat_map(|ev|ev.content.iter().cloned())
            .collect();

        // 构造请求消息 LlmRequest
        // 系统提示词 和 Vec<ContentItem>
        let mut llm_request = 
            LlmRequest::new(self.instructions.clone(),content_items).with_tool_choice(tool_choice);
        
        // 对构造好的请求执行回调函数（模型调用前的回调）
        // 进行 执行上下文的瘦身 和 记忆注入
        // 这里的回调逻辑是 Pipeline 类型的
        for before_llm_callback in &self.before_llm_callbacks {
            before_llm_callback
                .before_llm_call(&mut context.session, &mut llm_request)
                .await
        }

        Ok(llm_request)


    }

    /// 处理工具调用请求的审批结果
    /// 其实只有两种情况
    /// 
    /// 1. 执行工具调用
    /// 2. 因为用户拒绝从而不执行
    async fn process_confirmations(
        &self,
        context: &ExecutionContext,
    ) -> anyhow::Result<Vec<ContentItem>> {

        // 先从执行上下文当中得到工具调用请求的审批
        let pending_calls = &context.session.pending_tool_calls;
        // 从 state 当中得到审批结果
        // 肯定是已经存入过 state 了
        // 因而才能执行到当前函数
        let confirmations: Vec<ToolConfirmation> = serde_json::from_value(
            context
                .session
                .state
                .get("tool_confirmations")
                .unwrap() // 所以才敢 unwrap()
                .clone()
        )?;

        // 利用 HashMap 存储这个结果，方便后续使用
        let confirmation_map: HashMap<String, ToolConfirmation> = confirmations
            .into_iter()
            .map(|c|(c.tool_call_id.clone(),c))
            .collect();

        let mut results = Vec::with_capacity(pending_calls.len());

        // 遍历请求审批
        for pending_call in pending_calls {
            // 获取工具调用请求相关参数
            let tool_call_id = pending_call.tool_call.id.clone();
            let name = pending_call.tool_call.function.name.clone();
            // 得到对应的审批结果（利用 工具调用id）
            let confirmation = confirmation_map.get(&tool_call_id);

            let (status, content) = match confirmation {
                // 存在对应审批结果且运行执行
                Some(c) if c.approved => {
                    // 获取参数
                    let mut arguments: serde_json::Map<String, serde_json::Value> = 
                        serde_json::from_str(&pending_call.tool_call.function.arguments)?;
                    
                    // 如果存在参数修改，就进行覆盖
                    if let Some(overrides) = &c.modified_arguments {
                        // 这里 extend 的逻辑是
                        // 如果没有 Key 则插入
                        // 有 Key 则更新   
                        arguments.extend(overrides.clone());
                    }

                    // 先转为 Value::Object() 再转为字符串
                    // Obejct 可以包裹任意类型
                    let args_json = serde_json::Value::Object(arguments).to_string();

                    // 执行工具
                    match self.toolbox.get(&name) {
                        Some(tool) => match tool.execute(&args_json, context).await {
                            Ok(result) => (ToolResultStatus::Success, result),
                            // ！我们在工具调用当中修改了工具返回结果！
                            // 这样当执行失败的时候，返回的就是 ToolResultStatus::Error 了！
                            Err(err) => (
                                ToolResultStatus::Error,
                                format!("Tool execution error: {err}")
                            ),
                        },
                        None => (
                            ToolResultStatus::Error,
                            format!("Tool execution error: unknown tool {name}"),
                        )
                    }
                },
                // 存在但不允许执行
                Some(c) => {
                    let reason = c
                        .reason
                        .clone()
                        .unwrap_or_else(|| "Tool execution was rejected by user.".to_string());
                    (ToolResultStatus::Error, reason)
                },
                // 不存在，默认代表不允许执行
                None => (
                    ToolResultStatus::Error,
                    "Tool execution was not approved".to_string()
                )
            };

            // 收集 ContentItem
            results.push(ContentItem::ToolResult(ToolResult::new(
                tool_call_id, 
                name, 
                status, 
                content
            )));

        }

        Ok(results)
        
    }

    /// 获取符合 async_openai 要求的工具定义
    /// 
    /// 更方便了，直接在这里就转换了
    pub fn tool_definitions(&self) -> Vec<ChatCompletionTools> {
        self.toolbox
            .iter()
            .filter_map(|t| t.1.definition().ok())
            .collect()
    }

    /// 判断是否有 `final_answer` 工具
    pub fn has_final_answer_tool(&self) -> bool {
        self.toolbox.contains_key(FINAL_ANSWER_TOOL_NAME)
    }

}


/// Agent 执行结果
#[derive(Debug)]
pub struct AgentResult<T> {
    /// 最终输出，因为存在 `HITL` 所以为 Option
    pub output: Option<T>,
    /// 完整执行上下文，是为了方便调式
    pub context: ExecutionContext,
    /// Agent 状态
    pub status: AgentStatus,
}

impl<T> AgentResult<T> {
    pub fn new(output: Option<T>, context: ExecutionContext, status: AgentStatus) -> Self {
        Self {
            output,
            context,
            status,
        }
    }
}


/// 实现 Display 
/// 仅输出 output
impl<T: fmt::Display> fmt::Display for AgentResult<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.output {
            Some(output) => write!(f, "{output}"),
            None => write!(f, "Agent no output"),
        }
    }
}


/// Agent 状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    /// 完成（成功）
    Complete,
    /// 等待审批
    PendingConfirmation,
    /// 出错
    Error,
}
