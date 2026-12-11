use schemars::schema_for;
use serde_json::Value;

use crate::{agent::ExecutionContext, tools::{calculator::execute::{CalculatorArgs, calculator}, tool::Tool}};


pub struct CalculatorTool;


#[async_trait::async_trait]
impl Tool for CalculatorTool{
    
    fn name(&self)->&str{
        "calculator"
    }


    fn description(&self)->&str{
        "Perfrom basic arithmetic operations."
    }

    /// 返回类型 Value 是 serde_json 库当中定义的 Rust 当中的 Json 类型数据！
    fn parameters(&self)->Value{
        // 利用 schema_for!() 得到 CalculatorArgs 的 JsonSchema 类型
        // 转为 Value 类型返回
        // 在 definition 方法当中，`.parameters()`需要传进去的就是 Into<Value> 类型的数据
        serde_json::to_value(schema_for!(CalculatorArgs))
            .expect("Failed to serialize CalculatorArgs schema")    
    }

    /// 工具执行
    /// 这里是直接复用了已经写好的函数，如果彻底重构的话，肯定是在这个函数当中写具体的执行逻辑了
    async fn execute(&self, args_json: &str,_context:&ExecutionContext) -> anyhow::Result<String>{
        let args:CalculatorArgs = serde_json::from_str(args_json)?;
        let result = calculator(&args.operator, args.first_number, args.second_number);
        match result{
            Ok(value)=>Ok(value.to_string()),
            // 这一点很关键，需要让 LLM 知道工具调用的时候出错了，然后继续判断如何操作
            // 而不是在这里返回 Err 导致 Rust 程序结束
            Err(err)=>Ok(format!("Error :{err}")),
            /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
        }
    }
}