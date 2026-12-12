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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_downloadable_model_has_parameter_compatibility_metadata() {
        for model in uvr_stem_models::download::list_downloadable() {
            assert!(model.parameter_compatible, "{}", model.display_name);
            let params = lookup("", model.display_name)
                .unwrap_or_else(|| panic!("missing parameters for {}", model.display_name));
            assert_eq!(params.dim_f, model.dim_f, "{}", model.display_name);
            assert_eq!(params.dim_t, model.dim_t, "{}", model.display_name);
            assert_eq!(params.n_fft, model.n_fft, "{}", model.display_name);
            assert_eq!(
                params.compensate, model.compensate,
                "{}",
                model.display_name
            );
            assert_eq!(
                params.primary_stem, model.primary_stem,
                "{}",
                model.display_name
            );
        }
    }
}
