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
}
