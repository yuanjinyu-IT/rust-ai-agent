//! 工具调用前的回调
//! 
//! ApprovalCallback -- 在工具调用前请求用户批准 

use std::io::{self, Write};

use async_openai::types::chat::ChatCompletionMessageToolCall;

use crate::agent::{callback::before_tool_callback::BeforeToolCallback, context::ExecutionContext};


pub struct ApprovalCallback;

/// 危险工具集合
/// 
/// 杨旭老师这里留出来了可扩展的方案
/// `send_email` 和 `execute_sql`
const DANGEROUS_TOOLS: &[&str] = &["delete_file", "send_email", "execute_sql"];


#[async_trait::async_trait]
impl BeforeToolCallback for ApprovalCallback {
    async fn call(
        &self,
        _context: &ExecutionContext,
        tool_call: &ChatCompletionMessageToolCall,
    ) -> Option<String> {
        
        // 如果当前工具是危险工具，则执行
        if DANGEROUS_TOOLS.contains(&tool_call.function.name.as_str()) {
            println!("\n Dangerous tool execution requested");
            println!("Tool: {}", tool_call.function.name);
            println!("Arguments: {}", tool_call.function.arguments);

            println!("Do you want to execute? (y/n)");

            // 刷一下输出
            io::stdout().flush().ok();
            
            // 读取用户输入
            let mut response = String::new();
            io::stdin().read_line(&mut response).unwrap();
            let response = response.trim().to_lowercase();

            match response.as_str() {
                "y" => {
                    println!("Approved. Executing...\n");
                    // 返回 None 表示不生效，在这里即为继续执行
                    None
                },
                "n" => {
                    println!("Denied. Skipping execution.\n");
                    // 有值，代表不再执行当前工具
                    Some(format!(
                        "User denied execution of {}",
                        tool_call.function.name
                    ))
                },
                _ => {
                    // 有值，代表不再执行当前工具
                    Some(format!(
                        "Tool execution was not approved because the user entered an invalid response: '{}'.",
                        response
                    ))
                }
            }
        } else {
            // 返回 None 表示当前回调不生效！
            None
        }


    }
}
