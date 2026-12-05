//! Curated MDX model parameter table, keyed by known model names.

use uvr_stem_pipeline::mdx::MdxParams;

/// Known MDX-Net ONNX models and their validated inference settings.
pub fn lookup(sha256_prefix: &str, display_name: &str) -> Option<MdxParams> {
    if let Some(model) = uvr_stem_models::download::list_downloadable()
        .into_iter()
        .find(|model| model.display_name.eq_ignore_ascii_case(display_name))
    {
        return Some(MdxParams {
            dim_f: model.dim_f,
            dim_t: model.dim_t,
            n_fft: model.n_fft,
            compensate: model.compensate,
            primary_stem: model.primary_stem.into(),
        });
    }
    // Well-known downloadable models.
    let by_name: &[(&str, MdxParams)] = &[
        (
            "UVR-MDX-NET-Inst_HQ_3",
            MdxParams {
                dim_f: 2048,
                dim_t: 256, // 2^8
                n_fft: 8192,
                compensate: 1.035,
                primary_stem: "Instrumental".into(),
            },
        ),
        (
            "UVR-MDX-NET-Voc_FT",
            MdxParams {
                // Verified against the actual ONNX graph (ORT input validation):
                // frequency axis is 3072 for this model family.
                dim_f: 3072,
                dim_t: 256, // 2^8
                n_fft: 8192,
                compensate: 1.035,
                primary_stem: "Vocals".into(),
            },
        ),
    ];

    for (name, p) in by_name {
        if display_name.eq_ignore_ascii_case(name) {
            return Some(p.clone());
        }
    }
    // SHA-based lookup would go here once verified imports register their params.
    let _ = sha256_prefix;
    None
}
