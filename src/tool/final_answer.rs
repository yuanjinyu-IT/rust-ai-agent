//! final_answer 工具
//! 使大模型可以通过工具调用的形式给输出指定的结构体作为最终回答
//! 
//! 这个可以看看自己的笔记

use std::marker::PhantomData;

use schemars::{JsonSchema, schema_for};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{agent::ExecutionContext, tool::Tool};



/// 把任意 `T` 作为"最终结构化回答"返回给 LLM 的工具。
///
/// 工具本身不做任何变换：`execute` 把 LLM 传入的 JSON 反序列化成 `T`，
/// 再原样序列化回字符串。它存在的意义是**把 `T` 的 JSON Schema 暴露给模型**，
/// 让模型知道最终回答应该满足什么结构。
///
/// # 示例
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use schemars::JsonSchema;
/// use your_crate::tool::final_answer::FinalAnswerTool;
///
/// #[derive(Serialize, Deserialize, JsonSchema)]
/// struct MyAnswer {
///     summary: String,
/// }
///
/// let tool = FinalAnswerTool::<MyAnswer>::new();
/// // tool.parameters() 现在返回 MyAnswer 的 JSON Schema
/// ```
///
/// # 为什么是 `PhantomData<fn() -> T>`
///
/// `Tool` 要求 `Send + Sync`。若写成 `PhantomData<T>`，`FinalAnswerTool<T>`
/// 的 `Send`/`Sync` 就会依赖 `T`，导致非 `Send` 的 `T` 无法实现 `Tool`。
/// `fn() -> T` 与 `T` 的 auto trait 无关，切断了这一依赖，同时保持对 `T`
/// 的协变（语义上是"产出 T"）。
/// 参考：<https://doc.rust-lang.org/nomicon/phantom-data.html>
///
/// # 为什么约束是 `DeserializeOwned` 而不是 `Deserialize`
///
/// `execute` 的 `args_json: &str` 只有局部生命周期，反序列化结果不能借用它；
/// 而 `T` 作为类型参数无法携带生命周期参数，因此只能要求
/// `for<'de> Deserialize<'de>`（即 `DeserializeOwned`）。
pub struct FinalAnswerTool<T>(PhantomData<fn() -> T>);


impl<T> FinalAnswerTool<T> {
    /// 创建一个处理 `T` 的 `final_answer` 工具。
    ///
    /// 注意构造时**不需要**任何 `T` 的实例——`T` 只作为类型标注。
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Default for FinalAnswerTool<T> {
    fn default() -> Self {
        Self::new()
    }
}



/// 恒等函数，存在的唯一目的是让工具实现与其它工具保持同一形状：
/// 都有 `fn xxx(args) -> Result<Output>` 供 `execute` 调用。
pub fn final_answer<T>(output: T) -> T {
    output
}


// 维护者注：T 的 auto trait 不应泄漏到 FinalAnswerTool。
// - PhantomData<T>             → 外层随 T 变 Send/Sync（❌ 会让 Tool 约束过强）
// - PhantomData<fn() -> T>     → 无依赖，协变（✅ 当前选择）
// - PhantomData<fn(T)>         → 无依赖，逆变（语义不符，工具是"产出 T"）
// - PhantomData<fn(T) -> T>    → 无依赖，不变（更保守，无必要）
// - PhantomData<*const T>      → 裸指针 !Send !Sync（❌ 外层变 !Send !Sync）
#[async_trait::async_trait]
impl<T> Tool for FinalAnswerTool<T> 
where 
    T: Serialize + DeserializeOwned + JsonSchema,
{
    fn name(&self) -> &str {
        "final_answer"
    }

    fn description(&self) -> &str {
        "Return the final structured answer matching the required schema."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schema_for!(T)).expect("Failed to serialize output schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let output: T = serde_json::from_str(args_json)?;
        Ok(serde_json::to_string(&final_answer(output))?)
    }

}