//! 任务计划工具
//! 
//! 
//! ---
//! 
//! 这个工具本质上是在强制要求大模型在符合工具描述的节点上进行思考！
//! 思考当前任务应该如何执行，执行完之后修改任务的状态。我觉得可以将其理解为一种
//! 辅助机制，就是通过工具调用这种形式，将计划如何完成任务、任务状态的修改变为大模型在面对
//! 复杂任务的时候，必须执行的一套流程！
//! 
//! 因此，能够看到在这个工具当中几乎没有什么复杂的代码，最核心的其实就是任务的描述
//! 
//! --- 
//! 
//! 此外呢，关于 “记住已经执行的任务，执行到了哪一步” 这一点。其实就是上下文拼接，这一点我们已经
//! 实现了

use crate::{agent::ExecutionContext, planning::task::Task, tool::Tool};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;


/// 任务计划工具的参数
/// 
/// 创建任务s / 修改任务s 状态
/// 因为每次都要**全量替换**，所以参数比较简单吧，就是传入完整的内容
/// 
/// 
/// 很重要！
/// 因为记录了模型的思考结果
/// 参数本身的内容就是要记录到上下文当中的内容
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreateTasksArgs {
    pub tasks: Vec<Task>,
}

/// 任务计划工具
/// 
/// 创建任务s / 修改任务s的状态
pub struct CreateTasksTool;

#[async_trait::async_trait]
impl Tool for CreateTasksTool {
    
    /// 这个名字我感觉还能更好一点
    /// 因为还要修改任务状态
    fn name(&self) -> &str {
        "create_tasks"
    }

    /// 这个描述是关键中的关键！
    /// 
    /// 其中指定了：
    /// - 简单描述
    /// - 何时需要使用
    /// - 何时不使用
    /// - 如何使用
    /// 
    /// 像是 final_answer 工具、任务计划工具和反思工具，实际上都是以工具调用形式呈现的提示词约束
    fn description(&self) -> &str {
        r"Create or update a task plan.

    WHEN TO USE:
    - Complex queries requiring multiple steps of research
    - Questions that need to combine information from different sources

    WHEN NOT TO USE:
    - Simple questions answerable with a single search
    - Tasks with obvious, straightforward procedures

    HOW TO USE:
    - Regenerate the entire task list with updated statuses
    - Mark completed tasks as 'completed'
    - Mark the next task to work on as 'in_progress'
    - Keep future tasks as 'pending'"
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(CreateTasksArgs))
            .expect("Failed to serialize planning parameters schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext
    ) -> anyhow::Result<String> {
        // 获取到参数之后，其实就代表了模型已经经过了思考
        // 给出了一个任务清单，我们要做的只是将结果以 String 的形式返回！
        // 符合定义，保存在上下文当中
        
        let args: CreateTasksArgs = serde_json::from_str(args_json)?;
        let result = create_tasks(&args.tasks);

        Ok(result)
    }



}


pub fn create_tasks(tasks: &[Task]) -> String {
    tasks
        .iter()
        .map(|t|t.to_string()) // 已经实现了 Display trait 了
        .collect::<Vec<_>>()
        .join("\n")
}





#[cfg(test)]
mod create_tasks_tool_tests {
    use super::*;
    use crate::planning::task::{Task, TaskStatus};

    #[test]
    fn create_tasks_renders_status_markers() {
        let tasks = vec![
            Task {
                content: "A".into(),
                status: TaskStatus::Completed,
            },
            Task {
                content: "B".into(),
                status: TaskStatus::InProgress,
            },
            Task {
                content: "C".into(),
                status: TaskStatus::Pending,
            },
        ];
        assert_eq!(create_tasks(&tasks), "[x] ~~A~~\n[>] **B**\n[ ] C");
    }

    #[test]
    fn args_reject_invalid_status() {
        let json = r#"{"tasks":[{"content":"A","status":"done"}]}"#;
        assert!(serde_json::from_str::<CreateTasksArgs>(json).is_err());
    }
}
