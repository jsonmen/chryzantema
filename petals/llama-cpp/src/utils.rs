use chryzantema_proto::LlamaParameters;
use core::num::NonZeroU32;
use llama_cpp_2::{
    context::params::LlamaContextParams,
    model::{
        LlamaModel,
        params::{LlamaModelParams, LlamaSplitMode},
    },
    sampling::LlamaSampler,
};
pub fn get_model_params(llama_params: &LlamaParameters) -> LlamaModelParams {
    let mut params = LlamaModelParams::default()
        .with_main_gpu(llama_params.main_gpu_index)
        .with_split_mode(LlamaSplitMode::None)
        .with_use_mlock(llama_params.mlock);

    if llama_params.n_gpu_layers >= 0 {
        params = params.with_n_gpu_layers(llama_params.n_gpu_layers.try_into().unwrap_or(0));
    }
    params
}

pub fn get_ctx_params(llama_params: &LlamaParameters) -> LlamaContextParams {
    let mut params = LlamaContextParams::default();
    if let Some(nz_ctx) = NonZeroU32::new(llama_params.context_size) {
        params = params.with_n_ctx(Some(nz_ctx));
    }
    params = params.with_n_batch(llama_params.batch_size);
    params = params.with_n_ubatch(llama_params.physical_batch_size);

    if llama_params.number_of_cpu_threads > 0 {
        let thread_count = i32::try_from(llama_params.number_of_cpu_threads).unwrap_or(4);
        params = params.with_n_threads(thread_count);
        params = params.with_n_threads_batch(thread_count);
    }

    if llama_params.flash_attn >= 0 {
        params = params.with_flash_attention_policy(llama_params.flash_attn);
    }
    params
}

pub fn get_sampler(params: &LlamaParameters, model: &LlamaModel) -> LlamaSampler {
    LlamaSampler::chain_simple([
        LlamaSampler::penalties(
            model.n_vocab(),
            params.repeat_last_n as i32,
            params.repeat_penalty,
            params.frequency_penalty,
            params.presence_penalty,
        ),
        LlamaSampler::top_k(params.top_k as i32),
        LlamaSampler::top_p(params.top_p, 1),
        LlamaSampler::min_p(params.min_p, 1),
        LlamaSampler::temp(params.temp),
        LlamaSampler::dist(42),
    ])
}
