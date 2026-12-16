//! Output file naming convention: `{audio_file_base}_({stem_name}).wav`.

use std::path::Path;

/// Build the output path for a stem: `<output_dir>/<base>_(<stem>).<ext>`.
pub fn stem_file_base(
    output_dir: &Path,
    input_file: &Path,
    stem: &str,
    ext: &str,
) -> std::path::PathBuf {
    let base = input_file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());
    output_dir.join(format!("{base}_({stem}).{ext}"))
}

pub fn expand_filename_template(
    template: &str,
    name: &str,
    preview: bool,
) -> Result<String, String> {
    let template = template.trim();
    if template.is_empty() {
        return Err("filename template cannot be empty".into());
    }
    let value = template
        .replace("{name}", name)
        .replace("{preview}", if preview { "_preview" } else { "" });
    let value = value.trim().trim_matches('.').to_string();
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains('/')
        || value.contains('\\')
    {
        return Err("filename template produces an invalid filename".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn naming_convention() {
        let p = stem_file_base(
            &PathBuf::from("/tmp/out"),
            &PathBuf::from("/music/song.mp3"),
            "Vocals",
            "wav",
        );
        assert_eq!(p, PathBuf::from("/tmp/out/song_(Vocals).wav"));
    }

    #[test]
    fn template_expansion_is_safe_and_supports_preview_suffix() {
        assert_eq!(
            expand_filename_template("{name}{preview}", "song", true).unwrap(),
            "song_preview"
        );
        assert!(expand_filename_template("../{name}", "song", false).is_err());
    }
}
