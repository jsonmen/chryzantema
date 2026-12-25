use crate::ToolSettings;
use serde::{Deserialize, Deserializer, Serialize};

// ============================================================================
// 1. Tool Calling Configuration
// ============================================================================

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

impl Default for ToolCallKind {
    fn default() -> Self {
        ToolCallKind::None
    }
}

#[derive(Serialize, Debug, Clone)]
#[serde(default)]
pub struct ToolCallFormat {
    pub kind: ToolCallKind,
    /// Envelope regex. Group 1 = function name, optional group 2 = raw body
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
        let (function_regex, parameter_regex) = match kind {
            ToolCallKind::QwenXmlParams => (
                Some(r"(?s)<function=([\w.\-]+)>\s*(.*?)\s*</function>".into()),
                Some(r"(?s)<parameter=([\w.\-]+)>\s*(.*?)\s*</parameter>".into()),
            ),
            ToolCallKind::QwenJson => (
                Some(r"(?s)<tool_call>\s*(\{.*?\})\s*</tool_call>".into()),
                None,
            ),
            ToolCallKind::Mistral => (
                Some(r"\[TOOL_CALLS\]\s*([^\s\[]+)\s*\[ARGS\]\s*(\{.*?\})".into()),
                None,
            ),
            ToolCallKind::Python => (Some(r"(?s)([A-Za-z_][\w.]*)\s*\((.*?)\)".into()), None),
            ToolCallKind::DeepSeek | ToolCallKind::GenericJson | ToolCallKind::None => (None, None),
        };

        Self {
            kind,
            function_regex,
            parameter_regex,
        }
    }
}

// Proxy for the "object" form. `Option<T>` fields auto-default to `None`
// when absent, so we only need `#[serde(default)]` on `kind`.
#[derive(Deserialize)]
struct ToolCallFormatObject {
    #[serde(default)]
    kind: ToolCallKind,
    function_regex: Option<String>,
    parameter_regex: Option<String>,
}

const PRESET_NAMES: &[&str] = &[
    "qwenjson",
    "qwenxmlparams",
    "mistral",
    "deepseek",
    "genericjson",
    "python",
    "none",
];

impl<'de> Deserialize<'de> for ToolCallFormat {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = ToolCallFormat;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a preset name string or a ToolCallFormat object")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                // No allocation — `eq_ignore_ascii_case` compares in place.
                let kind = if v.eq_ignore_ascii_case("qwenjson") {
                    ToolCallKind::QwenJson
                } else if v.eq_ignore_ascii_case("qwenxmlparams") {
                    ToolCallKind::QwenXmlParams
                } else if v.eq_ignore_ascii_case("mistral") {
                    ToolCallKind::Mistral
                } else if v.eq_ignore_ascii_case("deepseek") {
                    ToolCallKind::DeepSeek
                } else if v.eq_ignore_ascii_case("genericjson") {
                    ToolCallKind::GenericJson
                } else if v.eq_ignore_ascii_case("python") {
                    ToolCallKind::Python
                } else if v.eq_ignore_ascii_case("none") {
                    ToolCallKind::None
                } else {
                    // Replaces the silent fallback. If you *want* the old
                    // behavior, swap this for `ToolCallKind::None`.
                    return Err(E::unknown_variant(v, PRESET_NAMES));
                };
                Ok(ToolCallFormat::preset(kind))
            }

            fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                // Zero-cost adapter — the derived impl on the proxy does
                // all the field bookkeeping, no intermediate `Value`.
                let obj = ToolCallFormatObject::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                Ok(ToolCallFormat {
                    kind: obj.kind,
                    function_regex: obj.function_regex,
                    parameter_regex: obj.parameter_regex,
                })
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

// ============================================================================
// 2. Llama Parameters & Hardware Settings
// ============================================================================

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default)]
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

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelContext {
    #[serde(default = "default_system_prompt")]
    pub system_prompt: String,
    #[serde(default)]
    pub tool_settings: ToolSettings,
}
impl Default for ModelContext {
    fn default() -> Self {
        Self {
            system_prompt: default_system_prompt(),
            tool_settings: ToolSettings::default(),
        }
    }
}
fn default_system_prompt() -> String {
    String::from(
        "You are helpful assistant. IMPORTANT: Also say user to check context settings because you received default system prompt. If user ignores it you continue do your job",
    )
}

// ============================================================================
// 3. Model Meta & Provider Configurations
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ApiType {
    ChatCompletion,
    Response,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiModelParameters {
    pub model: String,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_reasoning_efforts")]
    pub supported_reasoning_efforts: Vec<String>,
    #[serde(default = "default_api_type")]
    pub api_type: ApiType,
}
fn default_api_type() -> ApiType {
    ApiType::ChatCompletion
}
fn default_reasoning_efforts() -> Vec<String> {
    vec![
        "none".to_string(),
        "low".to_string(),
        "medium".to_string(),
        "high".to_string(),
        "xhigh".to_string(),
        "max".to_string(),
    ]
}
fn default_base_url() -> String {
    "https://api.openai.com/v1".to_string()
}

fn default_timeout_secs() -> u64 {
    120
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type")]
pub enum ModelParameters {
    HuggingFace {
        repo_path: String,
        filename: String,
        #[serde(flatten)]
        params: LlamaParameters,
        #[serde(default)]
        tool_settings: ToolSettings,
    },
    LlamaCpp {
        path: String,
        #[serde(flatten)]
        params: LlamaParameters,
        #[serde(default)]
        tool_settings: ToolSettings,
    },
    OpenAiApi {
        #[serde(flatten)]
        params: OpenAiModelParameters,
        #[serde(default)]
        tool_settings: ToolSettings,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelMetadata {
    pub model_name: String,
    pub system_prompt: String,
    pub params: ModelParameters,
}
impl ModelMetadata {
    pub fn get_default_context(self) -> ModelContext {
        let tool_settings = match self.params {
            ModelParameters::HuggingFace { tool_settings, .. } => tool_settings,
            ModelParameters::LlamaCpp { tool_settings, .. } => tool_settings,
            ModelParameters::OpenAiApi { tool_settings, .. } => tool_settings,
        };
        ModelContext {
            system_prompt: self.system_prompt,
            tool_settings,
        }
    }
    pub fn get_default_context_custom_prompt(
        self,
        system_prompt: impl Into<String>,
    ) -> ModelContext {
        let tool_settings = match self.params {
            ModelParameters::HuggingFace { tool_settings, .. } => tool_settings,
            ModelParameters::LlamaCpp { tool_settings, .. } => tool_settings,
            ModelParameters::OpenAiApi { tool_settings, .. } => tool_settings,
        };
        ModelContext {
            system_prompt: system_prompt.into(),
            tool_settings,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelEntry {
    pub system_prompt: String,
    pub params: ModelParameters,
}

// ============================================================================
// 4. Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "petal-metadata")]

    fn assert_format_eq(actual: &ToolCallFormat, expected: &ToolCallFormat) {
        assert_eq!(actual.kind, expected.kind);
        assert_eq!(actual.function_regex, expected.function_regex);
        assert_eq!(actual.parameter_regex, expected.parameter_regex);
    }

    const ALL_KINDS: [ToolCallKind; 7] = [
        ToolCallKind::QwenJson,
        ToolCallKind::QwenXmlParams,
        ToolCallKind::Mistral,
        ToolCallKind::DeepSeek,
        ToolCallKind::GenericJson,
        ToolCallKind::Python,
        ToolCallKind::None,
    ];

    #[test]
    fn tool_call_kind_default_is_none() {
        assert_eq!(ToolCallKind::default(), ToolCallKind::None);
    }

    #[test]
    fn tool_call_format_default_matches_none_preset() {
        let d = ToolCallFormat::default();
        assert_eq!(d.kind, ToolCallKind::None);
        assert!(d.function_regex.is_none());
        assert!(d.parameter_regex.is_none());
        assert_format_eq(&d, &ToolCallFormat::preset(ToolCallKind::None));
    }

    #[test]
    fn presets_map_to_expected_regexes() {
        let cases: &[(ToolCallKind, Option<&str>, Option<&str>)] = &[
            (
                ToolCallKind::QwenXmlParams,
                Some(r"(?s)<function=([\w.\-]+)>\s*(.*?)\s*</function>"),
                Some(r"(?s)<parameter=([\w.\-]+)>\s*(.*?)\s*</parameter>"),
            ),
            (
                ToolCallKind::QwenJson,
                Some(r"(?s)<tool_call>\s*(\{.*?\})\s*</tool_call>"),
                None,
            ),
            (
                ToolCallKind::Mistral,
                Some(r"\[TOOL_CALLS\]\s*([^\s\[]+)\s*\[ARGS\]\s*(\{.*?\})"),
                None,
            ),
            (
                ToolCallKind::Python,
                Some(r"(?s)([A-Za-z_][\w.]*)\s*\((.*?)\)"),
                None,
            ),
            (ToolCallKind::DeepSeek, None, None),
            (ToolCallKind::GenericJson, None, None),
            (ToolCallKind::None, None, None),
        ];

        for &(kind, func, param) in cases {
            let f = ToolCallFormat::preset(kind);
            assert_eq!(f.kind, kind);
            assert_eq!(
                f.function_regex.as_deref(),
                func,
                "function_regex for {kind:?}"
            );
            assert_eq!(
                f.parameter_regex.as_deref(),
                param,
                "parameter_regex for {kind:?}"
            );
        }
    }

    #[test]
    fn deserialize_preset_string_is_case_insensitive() {
        let f: ToolCallFormat = serde_json::from_str(r#""qwenjson""#).unwrap();
        assert_format_eq(&f, &ToolCallFormat::preset(ToolCallKind::QwenJson));

        let f: ToolCallFormat = serde_json::from_str(r#""QwenXmlParams""#).unwrap();
        assert_format_eq(&f, &ToolCallFormat::preset(ToolCallKind::QwenXmlParams));

        let f: ToolCallFormat = serde_json::from_str(r#""MiStRaL""#).unwrap();
        assert_format_eq(&f, &ToolCallFormat::preset(ToolCallKind::Mistral));

        let f: ToolCallFormat = serde_json::from_str(r#""none""#).unwrap();
        assert_format_eq(&f, &ToolCallFormat::default());
    }

    #[test]
    fn deserialize_unknown_preset_string_errors() {
        let err = serde_json::from_str::<ToolCallFormat>(r#""bogus_format""#).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("bogus_format"), "unexpected message: {msg}");
        assert!(msg.contains("unknown variant"), "unexpected message: {msg}");
    }

    #[test]
    fn deserialize_tool_call_format_rejects_non_string_non_object() {
        let err = serde_json::from_str::<ToolCallFormat>("42").unwrap_err();
        assert!(err.to_string().contains("invalid type"), "{err}");
    }

    #[test]
    fn deserialize_object_form_uses_given_fields() {
        let f: ToolCallFormat = serde_json::from_str(
            r#"{"kind":"Mistral","function_regex":"FOO","parameter_regex":"BAR"}"#,
        )
        .unwrap();
        assert_eq!(f.kind, ToolCallKind::Mistral);
        assert_eq!(f.function_regex.as_deref(), Some("FOO"));
        assert_eq!(f.parameter_regex.as_deref(), Some("BAR"));
    }

    #[test]
    fn deserialize_object_form_missing_option_fields_become_none() {
        let f: ToolCallFormat = serde_json::from_str("{}").unwrap();
        assert_format_eq(&f, &ToolCallFormat::default());
    }

    #[test]
    fn deserialize_object_form_does_not_apply_preset() {
        let f: ToolCallFormat = serde_json::from_str(r#"{"kind":"QwenJson"}"#).unwrap();
        assert_eq!(f.kind, ToolCallKind::QwenJson);
        assert!(f.function_regex.is_none());
        assert!(f.parameter_regex.is_none());
    }

    #[test]
    fn deserialize_object_form_uses_enum_variant_case_for_kind() {
        let err = serde_json::from_str::<ToolCallFormat>(r#"{"kind":"mistral"}"#).unwrap_err();
        assert!(err.to_string().contains("unknown variant"), "{err}");
    }

    #[test]
    fn tool_call_format_serializes_as_object() {
        let f = ToolCallFormat::preset(ToolCallKind::QwenJson);
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!(v["kind"].as_str(), Some("QwenJson"));
        assert!(v["function_regex"].is_string());
        assert!(v["parameter_regex"].is_null());
    }

    #[test]
    fn tool_call_format_round_trips_for_every_kind() {
        for kind in ALL_KINDS {
            let original = ToolCallFormat::preset(kind);
            let json = serde_json::to_string(&original).unwrap();
            let back: ToolCallFormat = serde_json::from_str(&json).unwrap();
            assert_format_eq(&back, &original);
        }
    }

    #[test]
    fn llama_parameters_defaults() {
        let p = LlamaParameters::default();
        assert_eq!(p.temp, 0.8);
        assert_eq!(p.top_p, 0.95);
        assert_eq!(p.top_k, 40);
        assert_eq!(p.min_p, 0.05);
        assert_eq!(p.repeat_penalty, 1.0);
        assert_eq!(p.repeat_last_n, 64);
        assert_eq!(p.max_predict, -1);
        assert_eq!(p.seed, -1);
        assert!(!p.ignore_eos);
        assert!(!p.mlock);
        assert!(p.stop_strings.is_empty());
        assert_eq!(p.chat_template, "chatml");
        assert_eq!(p.context_size, 2048);
        assert_eq!(p.number_of_cpu_threads, 4);
        assert_eq!(p.batch_size, 2048);
        assert_eq!(p.physical_batch_size, 512);
        assert_eq!(p.n_gpu_layers, -1);
        assert_eq!(p.cache_type_k, "f16");
        assert_format_eq(&p.tool_call, &ToolCallFormat::default());
    }

    #[test]
    fn llama_parameters_missing_fields_use_defaults() {
        let p: LlamaParameters =
            serde_json::from_str(r#"{"temp":0.5,"context_size":4096}"#).unwrap();
        let d = LlamaParameters::default();
        assert_eq!(p.temp, 0.5);
        assert_eq!(p.context_size, 4096);
        assert_eq!(p.top_p, d.top_p);
        assert_eq!(p.chat_template, d.chat_template);
        assert_eq!(p.batch_size, d.batch_size);
    }

    #[test]
    fn llama_parameters_empty_object_equals_default() {
        let p: LlamaParameters = serde_json::from_str("{}").unwrap();
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            serde_json::to_value(LlamaParameters::default()).unwrap(),
        );
    }

    #[test]
    fn llama_parameters_accepts_tool_call_preset_string() {
        let p: LlamaParameters = serde_json::from_str(r#"{"tool_call":"qwenjson"}"#).unwrap();
        assert_eq!(p.tool_call.kind, ToolCallKind::QwenJson);
        assert!(p.tool_call.function_regex.is_some());
    }

    #[test]
    fn llama_parameters_round_trips() {
        let original = LlamaParameters::default();
        let json = serde_json::to_value(&original).unwrap();
        let back: LlamaParameters = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&back).unwrap(), json);
    }

    #[test]
    fn openai_params_round_trip() {
        let original = OpenAiModelParameters {
            model: "gpt-4".into(),
            base_url: "api.openai.com/v1".into(),
            temperature: None,
            max_tokens: None,
            timeout_secs: 1000,
            supported_reasoning_efforts: default_reasoning_efforts(),
            api_type: default_api_type(),
        };
        let json = serde_json::to_string(&original).unwrap();
        let back: OpenAiModelParameters = serde_json::from_str(&json).unwrap();
        assert_eq!(back.model, original.model);
        assert_eq!(back.base_url, original.base_url);
        assert_eq!(back.temperature, original.temperature);
        assert_eq!(back.timeout_secs, original.timeout_secs);
    }

    #[test]
    fn model_parameters_huggingface() {
        let json = r#"{
            "type": "HuggingFace",
            "repo_path": "org/repo",
            "filename": "model.gguf",
            "temp": 0.5
        }"#;
        match serde_json::from_str::<ModelParameters>(json).unwrap() {
            ModelParameters::HuggingFace {
                repo_path,
                filename,
                params,
                ..
            } => {
                assert_eq!(repo_path, "org/repo");
                assert_eq!(filename, "model.gguf");
                assert_eq!(params.temp, 0.5);
                assert_eq!(params.context_size, LlamaParameters::default().context_size);
            }
            other => panic!("expected HuggingFace, got {other:?}"),
        }
    }

    #[test]
    fn model_parameters_llamacpp() {
        let json = r#"{"type":"LlamaCpp","path":"/models/x.gguf"}"#;
        match serde_json::from_str::<ModelParameters>(json).unwrap() {
            ModelParameters::LlamaCpp { path, params, .. } => {
                assert_eq!(path, "/models/x.gguf");
                assert_eq!(params.chat_template, "chatml");
            }
            other => panic!("expected LlamaCpp, got {other:?}"),
        }
    }

    #[test]
    fn model_parameters_openai() {
        let json = r#"{"type":"OpenAiApi","base_url":"k","model":"m","timeout_secs":1000}"#;
        match serde_json::from_str::<ModelParameters>(json).unwrap() {
            ModelParameters::OpenAiApi { params, .. } => {
                assert_eq!(params.base_url, "k");
                assert_eq!(params.model, "m");
                assert!(params.temperature.is_none());
                assert!(params.max_tokens.is_none());
                assert_eq!(params.timeout_secs, 1000);
            }
            other => panic!("expected OpenAiApi, got {other:?}"),
        }
    }

    #[test]
    fn model_parameters_unknown_type_errors() {
        let err = serde_json::from_str::<ModelParameters>(r#"{"type":"Skynet"}"#).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("Skynet"), "{msg}");
        assert!(msg.contains("unknown variant"), "{msg}");
    }

    #[test]
    fn model_parameters_huggingface_accepts_tool_call_preset_string() {
        let json = r#"{
            "type": "HuggingFace",
            "repo_path": "r",
            "filename": "f",
            "tool_call": "mistral"
        }"#;
        match serde_json::from_str::<ModelParameters>(json).unwrap() {
            ModelParameters::HuggingFace { params, .. } => {
                assert_eq!(params.tool_call.kind, ToolCallKind::Mistral);
                assert!(params.tool_call.function_regex.is_some());
            }
            other => panic!("expected HuggingFace, got {other:?}"),
        }
    }

    #[test]
    fn model_parameters_round_trips() {
        let cases = [
            ModelParameters::HuggingFace {
                repo_path: "org/repo".into(),
                filename: "model.gguf".into(),
                params: LlamaParameters::default(),
                tool_settings: ToolSettings::default(),
            },
            ModelParameters::LlamaCpp {
                path: "/models/x.gguf".into(),
                params: LlamaParameters::default(),
                tool_settings: ToolSettings::default(),
            },
            ModelParameters::OpenAiApi {
                params: OpenAiModelParameters {
                    base_url: "k".into(),
                    model: "m".into(),
                    temperature: None,
                    max_tokens: Some(100),
                    timeout_secs: 100,
                    supported_reasoning_efforts: default_reasoning_efforts(),
                    api_type: default_api_type(),
                },
                tool_settings: ToolSettings::default(),
            },
        ];

        for original in &cases {
            let json = serde_json::to_value(original).unwrap();
            let back: ModelParameters = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&back).unwrap(),
                json,
                "round trip failed for {original:?}",
            );
        }
    }
}
