//! 反思 工具
//! 
//! 原理和任务计划类似

use anyhow::Context;
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};

use crate::{agent::ExecutionContext, tool::Tool};




/// 反思工具的参数
/// 
/// 很重要！
/// 因为记录了模型的思考结果
/// 参数本身的内容就是要记录到上下文当中的内容
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReflectionArgs {
    /// 对当前所处节点的分析情况（四个节点）
    pub analysis: String,
    /// 是否需要重新规划（调用任务计划工具）
    pub need_replan: bool,
}


pub struct ReflectionTool;


#[async_trait::async_trait]
impl Tool for ReflectionTool {

    fn name(&self) -> &str {
        "reflection"
    }


    /// 这个工具描述很重要
    /// 因为指定了何时需要调用工具来完成反思，以及什么时候不用反思
    /// 
    /// 像是 final_answer 工具、任务计划工具和反思工具，实际上都是以工具调用形式呈现的提示词约束
    fn description(&self) -> &str {
        r#"Pause and analyze progress before continuing.

WHEN TO USE:
1. PROGRESS REVIEW - After completing a meaningful step
   "Kipchoge's record found: 2:01:09. Moving to moon distance research."
2. ERROR ANALYSIS - When a tool fails or returns unexpected results
   "Wikipedia tool failed. Cause: service unavailable. Alternative: use web search."
3. RESULT SYNTHESIS - When combining information from multiple sources
   "Two different moon distances found. Problem asks for closest approach, so using perigee: 356,500km."
4. SELF CHECK - Before providing final answer
   "Have all required data: marathon pace 20.81km/h, moon distance 356,500km. Ready to calculate."

WHEN NOT TO USE:
- After every single tool call (excessive overhead)
- During simple, straightforward operations
- When everything is proceeding as expected"#
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schema_for!(ReflectionArgs))
            .expect("Failed to serialize reflection parameters schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _content: &ExecutionContext,
    ) -> anyhow::Result<String> {

        let args: ReflectionArgs = 
            serde_json::from_str(args_json).context("invalid reflection arguments")?;
        
        let result = reflection(&args.analysis, args.need_replan);

        Ok(result)
    }

}


/// reflection 的结果
/// 
/// 转为字符串形式表述
pub fn reflection(analysis: &str, need_replan: bool) -> String {
    if need_replan {
        format!("Reflection recorded (REPLAN NEEDED): {analysis}")
    } else {
        format!("Reflection recorded: {analysis}")
    }
}



#[cfg(test)]
mod reflection_tool_tests {
    use super::*;

    #[test]
    fn need_replan_defaults_to_false() {
        let args: ReflectionArgs = serde_json::from_str(r#"{"analysis":"ok"}"#).unwrap();
        assert!(!args.need_replan);
    }

    #[test]
    fn schema_does_not_require_need_replan() {
        let schema = ReflectionTool.parameters();
        let required = schema["required"].as_array().unwrap();
        assert!(required.iter().all(|v| v != "need_replan"));
    }
}
