use anyhow::Result;
use rmcp::model::{CallToolRequestParams,Tool};
use rmcp::service::{RoleClient,RunningService};
use rmcp::{
    ServiceExt,
    transport::{ConfigureCommandExt,TokioChildProcess}
};
use tokio::process::Command;


/// 对一个 MCP Server 连接的封装，内部启动了一个子进程
/// expense_mcp_server，通过 stdio 跟它通信
pub struct McpClient{
    service:RunningService<RoleClient,()>,
}


impl McpClient{
    /// 把 expense_mcp_server 当子进程拉起来，并建立连接
    /// 并得到 McpClient
    pub async fn connect() -> Result<Self>{
        // 使用  ().serve() 的方式创建一个 RunningService<RoleClient,()> 代表的是 MCP Client 这个角色
        // 传入一个子进程就是 expense_mcp_server
        // 在 OS 写内核的训练营当中学到过，当一个进程拉起一个子进程的时候，子进程和父进程之间就创建了通道，可以通过通道进行通信

        // Command 自己刚学过哈哈，代表的就是拉起一个子进程，只不过这里是 tokio 当中的异步版本而已
        let service = ()
            .serve(TokioChildProcess::new(Command::new("cargo").configure(
            |cmd|{
                cmd.args(["run","--quiet","--bin","expense_mcp_server"]);
            },
        ))?)
        .await?;
        
        Ok(Self{service})
    }

    /// 拿到 server 暴露的所有工具
    pub async fn list_tools(&self) -> Result<Vec<Tool>>{
        // list_tools() 是 rmcp 提供的方法，原理应该是 MCP Client 向 MCP Server 发送特定的信息
        // MCP Server 将全部的工具信息返回
        // 前提肯定是两者已经建立连接了，并且符合 MCP 协议规范
        let result = self.service.list_tools(Default::default()).await?;
        Ok(result.tools)
    }
    
    /// 按名字调用某个工具，arguments 是一个 JSON 对象
    pub async fn call_tool(&self,name:&str,arguments:serde_json::Value)->Result<String>{
        
        // CallToolRequestParams（工具调用请求参数）
        // 传入需要调用的工具的名字和工具执行所需的参数
        let params = CallToolRequestParams::new(name.to_string())
            // 这里需要传入的是 JsonObject，rmcp 规定 JsonObject<F = Value> = serde_json::Map<String, F>;
            // 所以直接 as_object()
            .with_arguments(arguments.as_object().cloned().unwrap_or_default()); 

        // 这里的 call_tool(params) 也是 rmcp 提供的方法
        // 原理应该是 MCP Client 向 MCP Server 提供了符合 MCP 协议规范的信息，使得 MCP Server 执行对应工具并且返回对应信息
        // 前提肯定是建立连接了 
        let result = self.service.call_tool(params).await?;

        // 又是 CallToolResult 类型，工具执行结果
        // 这里有 ContentBlock 和 TextContent 这样的类型
        // 这些类型是 rmcp 对于返回结果的封装！
        // 在 expense_mcp_server.rs 当中同样可以见到这样的封装
        // 这里是将封装解开
        let text = result
            .content
            .iter()
            .filter_map(|block| block.as_text().map(|t|t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");

        Ok(text)
    }

}