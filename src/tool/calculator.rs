//! 计算器工具

use crate::tool::Tool;

use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use serde_json::Value;

use crate::agent::ExecutionContext;


/// 计算器结构体
/// 
/// 实现 Tool trait
pub struct CalculatorTool;


/// 计算器工具需要的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the CalculatorTool. Pass the operator and the two operands to perform a calculation.")]
pub struct CalculatorArgs {
    // 通过使用 schemars 当中的过程宏，为这个字段添加 Attribute
    // 这样在生成 JsonSchema 的时候，就可以自动加上我们写到的内容
    #[schemars(
        description = "The arithmetic operator to apply. One of: add (+), subtract (-), multiply (*), divide (/), and power (^).
        power: first_number raised to second_number."
    )]
    #[schemars(extend("enum" = ["add", "+", "subtract", "-", "multiply", "*", "divide", "/", "power", "^"]))] // 使用 extend("enum"=?) 限定当前字段的可选值，这也是 JsonSchema 规范当中规定的内容
    pub operator: String,

    #[schemars(description = "The first operand (left-hand side) of the operation.")]
    pub first_number: f64,

    #[schemars(description = "The second operand (right-hand side) of the operation.")]
    pub second_number: f64,
}


/// 目前来看有点没用，先放着
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CalculatorError {}


/// 计算器函数的实现
pub fn calculator(
    operator: &str,
    first_number: f64,
    second_number: f64,
) -> anyhow::Result<f64,String> {
    match operator {
        "add" |  "+" => Ok(first_number + second_number),
        "subtract" | "-" => Ok(first_number - second_number),
        "multiply" | "*" => Ok(first_number * second_number),
        "divide" | "/" => {
            if second_number == 0.0 {
                Err("Cannot divide by zero".to_string())
            } else {
                Ok(first_number / second_number)
            }
        },
        // 加上 power 的计算
        "power" | "^" => Ok(first_number.powf(second_number)),
        other => Err(format!("Unsupported operator: {other}")),
    }
}


#[async_trait::async_trait]
impl Tool for CalculatorTool {
    fn name(&self) -> &str {
        "calculator"
    }

    fn description(&self) -> &str {
        "Perform basic arithmetic operations: add (+), subtract (-), multiply (*), divide (/); and power (^)"
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schema_for!(CalculatorArgs))
            .expect("Failed to serialize CalculatorArgs schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    // 返回类型必须为 Result<String>，因为在 Tool trait 当中就是这样定义的
    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext
    ) -> anyhow::Result<String> {
        let args: CalculatorArgs = serde_json::from_str(args_json)?;
        let result = calculator(&args.operator, args.first_number, args.second_number);
        match result {
            Ok(value) => Ok(value.to_string()),
            // 和 delete_file 一样
            Err(err) => Err(anyhow::anyhow!("Error: {err}"))
        }
    }
}