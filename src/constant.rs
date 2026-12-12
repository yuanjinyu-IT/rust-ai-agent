// 关键常量名
pub const OPENAI_BASE_URL: &str = "OPENAI_BASE_URL";
pub const OPENAI_API_KEY: &str = "OPENAI_API_KEY";
pub const HUGGING_FACE_TOKEN_NAME: &str = "HF_TOKEN";
pub const TAVILY_API_KEY_NAME: &str = "TAVILY_API_KEY";
pub const BAILIAN_BASE_URL: &str = "BAILIAN_BASE_URL";
pub const BAILIAN_EMBEDDING_MODEL_API_KEY_NAME: &str = "BAILIAN_EMBEDDING_MODEL_API_KEY";
pub const BAILIAN_ALL_MODEL_API_KEY_NAME: &str = "BAILIAN_ALL_MODEL_API_KEY";


// 模型名字
pub const DEEPSEEK_FLASH: &'static str = "deepseek-flash"; // Agent 的主模型
pub const QWEN_3_7_TEXT_EMBEDDING: &'static str = "qwen3.7-text-embedding"; // 向量化模型（在百炼平台上调用）
pub const QWEN_3_8_FLASH: &'static str = "qwen3.8-flash"; // 视觉理解模型（在百炼平台上调用）
pub const QWEN_3_8_OMNI_FLASH: &'static str="qwen3.8-omni-flash"; // 全模态模型，支持音频、视频、图片（在百炼平台调用）