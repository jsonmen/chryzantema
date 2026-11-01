use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OpenRouterParams {
    pub api_key: String,
    pub model: String,
    pub site_url: Option<String>,
    pub site_title: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type")]
pub enum ModelMeta {
    HuggingFace {
        repo_path: String,
        filename: String,
        #[serde(flatten)]
        params: LlamaParameters,
    },
    LlamaCpp {
        path: String,
        #[serde(flatten)]
        params: LlamaParameters,
    },
    OpenRouter {
        #[serde(flatten)]
        params: OpenRouterParams,
    },
}
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallKind {
    QwenJson,      // <tool_call>{"name":..., "arguments":...}</tool_call>
    QwenXmlParams, // <tool_call><function=...><parameter=...></function></tool_call>
    Mistral,       // [TOOL_CALLS]name[ARGS]{...}
    DeepSeek,      // <｜tool▁call▁begin｜>...
    GenericJson,   // any {...} with name/arguments
    Python,        // name(k=v, ...)
    None,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default)]
pub struct ToolCallFormat {
    pub kind: ToolCallKind,
    /// Envelope regex. Group 1 = function name, optional group 2 = raw body
    /// (only used by XML-parameter kinds). Always use `(?s)`.
    pub function_regex: Option<String>,
    /// Only for XML-parameter kinds. Group 1 = key, group 2 = raw value.
    pub parameter_regex: Option<String>,
}

impl Default for ToolCallFormat {
    fn default() -> Self {
        Self::preset(ToolCallKind::None)
    }
}

impl ToolCallFormat {
    pub fn preset(kind: ToolCallKind) -> Self {
        match kind {
            ToolCallKind::QwenXmlParams => Self {
                kind,
                function_regex: Some(r"(?s)<function=([\w.\-]+)>\s*(.*?)\s*</function>".into()),
                parameter_regex: Some(r"(?s)<parameter=([\w.\-]+)>\s*(.*?)\s*</parameter>".into()),
            },
            ToolCallKind::QwenJson => Self {
                kind,
                function_regex: Some(r"(?s)<tool_call>\s*(\{.*?\})\s*</tool_call>".into()),
                parameter_regex: None,
            },
            ToolCallKind::Mistral => Self {
                kind,
                function_regex: Some(r"\[TOOL_CALLS\]\s*([^\s\[]+)\s*\[ARGS\]\s*(\{.*?\})".into()),
                parameter_regex: None,
            },
            ToolCallKind::DeepSeek => Self {
                kind,
                function_regex: None, // handled by tokenizer/DSML branch
                parameter_regex: None,
            },
            ToolCallKind::GenericJson => Self {
                kind,
                function_regex: None,
                parameter_regex: None,
            },
            ToolCallKind::Python => Self {
                kind,
                function_regex: Some(r"(?s)([A-Za-z_][\w.]*)\s*\((.*?)\)".into()),
                parameter_regex: None,
            },
            ToolCallKind::None => Self {
                kind,
                function_regex: None,
                parameter_regex: None,
            },
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default)] // This applies defaults to any missing fields during deserialization
pub struct LlamaParameters {
    // --- Core Sampling Parameters ---
    pub temp: f32,
    pub top_p: f32,
    pub top_k: usize,
    pub min_p: f32,
    pub xtc_threshold: f32,
    pub xtc_probability: f32,

    // --- Penalties ---
    pub presence_penalty: f32,
    pub frequency_penalty: f32,
    pub repeat_penalty: f32,
    pub repeat_last_n: usize,
    pub dry_multiplier: f32,
    pub dry_base: f32,
    pub dry_allowed_length: usize,
    pub micro_stat: usize,

    // --- Constraints & Generation Limits ---
    pub max_predict: i32,
    pub stop_strings: Vec<String>,
    pub seed: i32,
    pub ignore_eos: bool,
    pub grammar: String,
    pub chat_template: String,
    pub tool_call: ToolCallFormat,

    // --- Local Hardware & Performance ---
    pub context_size: u32,
    pub flash_attn: i32,
    pub main_gpu_index: i32,
    pub number_of_cpu_threads: usize,
    pub batch_size: u32,
    pub physical_batch_size: u32,
    pub mlock: bool,
    pub n_gpu_layers: i32,
    pub cache_type_k: String,
}

// Implement your default values here
impl Default for LlamaParameters {
    fn default() -> Self {
        Self {
            temp: 0.80,
            top_p: 0.95,
            top_k: 40,
            min_p: 0.05,
            xtc_threshold: 0.10,
            xtc_probability: 0.00,
            presence_penalty: 0.00,
            frequency_penalty: 0.00,
            repeat_penalty: 1.00,
            repeat_last_n: 64,
            dry_multiplier: 0.00,
            dry_base: 1.75,
            dry_allowed_length: 2,
            micro_stat: 0,
            max_predict: -1,
            stop_strings: Vec::new(),
            seed: -1,
            ignore_eos: false,
            grammar: String::new(),
            chat_template: String::from("chatml"),
            tool_call: ToolCallFormat::default(),
            context_size: 2048,
            flash_attn: -1,
            main_gpu_index: 0,
            number_of_cpu_threads: 4,
            batch_size: 2048,
            physical_batch_size: 512,
            mlock: false,
            n_gpu_layers: -1,
            cache_type_k: String::from("f16"),
        }
    }
}
