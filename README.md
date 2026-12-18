# 关于调用 DeepSeek 时的 reasoning_content 问题

关于这个问题的描述和解决思路可以看下[examples/resolve_deepseek_reasoning_content.rs](./examples/resolve_deepseek_reasoning_content.rs)当中的文档注释，写的还是比较的清楚的

--- 

## 修改的代码文件

### **src/llm/adapt_deepseek.rs**

- 添加 insert_reasoning_content_with_deepseek 函数（解决请求问题）
- 利用 `#[serde(flatten)]` 扩展 `async_openai` 当中的响应类型（解决响应问题）

### **src/llm/llm_request.rs**

- 新增 build_request_adapt_deepseek 函数

> 将 `async_openai` 当中的 `CreateChatCompletionRequest` 转化为 带有 `reasoning_content` 字段的 `serde_json::Value` 类型


### **src/agent/event.rs**

- 修改 `Message` 和 `ToolCall` 结构体，添加 `reasoning_content: Option<String>` 字段


### **src/agent/runtime**

这个模块当中的代码都进行了修改，添加了前缀相同后缀为 `_adapt_deepseek` 的函数。使之能够按照原来的逻辑正常调用 ds
但是也发现了![新的问题](#新的问题)

### 其余文件适配性调整

- **src/agent/callback/before_llm_callback/context_optimizer/compaction.rs**
- **src/memory/memory_manager.rs** 当中的预处理函数添加了注释（不因为新加入的字段而改动）
- **src/agent/callback/before_llm_callback/context_optimizer/summarization.rs** 当中的预处理函数添加了注释（不因为新加入的字段而改动）

不改动的原因也和![新的问题](#新的问题)有关

--- 

## 参考链接

- [DeepSeek思考模式](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/)
- [serde](https://serde.rs/) 看 #[serde(flatten)] 和 #[serde(skip_serializing_if=...)]
- [async_openai(byot)](https://crates.io/crates/async-openai)


## 问题和思考


### 新的问题

目前对于并发工具调用 `ToolCall` 在 `Session` 当中的存储思路是一个工具调用作为一个 `AgentEvent`。这样做的原因应该是为了让 **滑动窗口/总结** 这样的执行上下文瘦身能够取到一个相较合理的范围。于此同时呢，构建请求副本的时候，可以将并发工具调用正确地作为一个消息发送给模型。（`ToolResult`在存储上类似，但在构建请求的时候，是作为一条单独的消息了）但随着 `reasoning_content` 字段的加入，就导致了一些新的问题吧算是

1. 并发工具调用当中，各个 `ToolCall` 的 `reasoning_content` 字段值一样！重复存储了，导致反复克隆
2. 由 1 引发的，在 **长期记忆** 和 **执行上下文瘦身--总结** 当中的预处理函数无法将思维链也就是 `reasoning_content` 合理加进去（因为全是遍历）


### 思考

- 引入新的辅助结构体来解决上面说的问题（貌似不现实，因为已经是 Vec<ContentItem> 了）
- 修改存储方式，改为并发工具调用一起存储（那样的话，滑窗和总结又没法很好起作用了，因为要找到一个比较合适的起点）
- 可能还有什么方法我还没想到吧（有点想先把视频看完）

--- 

# 拓展思考


## 系统扩展

> 关于Rust AI Agent：
> 
> 目前的一个学习进度呢，是第十期的内容看完了。我的想法是什么呢？我的想法就是跟着杨旭老师目前所学到的内容，学学到的东西呢，只是一种理念，并不是说一定要按照这杨旭老师的这个内容就是代码所呈现出来的内容吧，你不是说一定要按照着它的内容，然后你去做一个这种system，而是说你跟着他学到的都是一些理念上的东西，你比如说session的管理，你比如说向量检索对吧？或者是说网络搜索等等的这些内容，这些东西呢，只是理念上的东西，你可以运用这个理念去做一个system出来，我觉得这是其一，我想要说的
> 
> 其二，我想要说的呢，就是你可以去找几个可以扩充的点，对吧？包括呢，去多学一点东西，你比如说在session管理这一块去，加上数据库，因为目前的实现呢，是内存存储的。再比如说呢，加入一些mcp的功能对不对？看一下一些mcp的功能去决定了你做什么系统之后呢？去看一下mcp的这种功能。或者是说呢，写一些工具出来。
> 
> 继续去扩充的话呢，我觉得就是rust前端了，比如说yew，包括那个什么tauri吧，应该是，去做一个对应的system的SPA，对吧？
> 
> 我的这些想法呢，其实还是说让自己多去写代码嗯，让自己多去建代码，包括呢，去见识一些rust当中的第三方库，对吧？你在这个过程当中肯定能够学到很多第三方库的应用，比如说SQL x，甚至是说一些日志库，甚至是说a syncope nai的库，对吧，反正呢，就是说还是让自己多去看一些代码，多去见一下代码
> 
> 我这里只是提出来这个想法吧，先放着好吧


## 解决问题

解决上面说的ds的适配问题，模型适配层？