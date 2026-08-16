use std::{
    cmp::Ordering,
    fs::File,
    io::Write,
    path::{Path, PathBuf},
};

use chapter_tgz::{Compression, TgzWriter};
use eyre::Context;
use walkdir::WalkDir;

pub fn create_tgz(
    tgz_path: &Path,
    input_paths: &[PathBuf],
    chapters: u8,
    compression: Compression,
    verbose: bool,
) -> eyre::Result<()> {
    let mut all_paths = collect_all_paths(input_paths).wrap_err("collect_all_paths")?;

    // sort paths, so that non-files (directories) are first
    all_paths.sort();

    let first_file_index = all_paths
        .iter()
        .position(|f| f.is_file)
        .unwrap_or(all_paths.len());
    let (dir_paths, file_paths) = all_paths.split_at(first_file_index);

    let tgz = TgzWriter::new(Vec::new(), compression);
    let compressed = create_tgz_dirs_files(tgz, dir_paths, file_paths, chapters, verbose)?;

    let mut f = File::create(tgz_path).wrap_err("File::create tgz_path")?;
    f.write_all(&compressed)
        .wrap_err("f.write_all compressed")?;
    Ok(())
}

fn create_tgz_dirs_files<W: Write>(
    mut tgz: TgzWriter<W>,
    dir_paths: &[TaggedPath],
    file_paths: &[TaggedPath],
    chapters: u8,
    verbose: bool,
) -> eyre::Result<W> {
    // first, add directories (chapter 0)
    create_tgz_chapter(&mut tgz, dir_paths, verbose).wrap_err("create_tgz_chapter dir_paths")?;

    if !file_paths.is_empty() {
        const QUANT: usize = 32;
        let chunk_size = (file_paths.len() * QUANT) / chapters as usize;

        for chunk_num in 0..chapters {
            let begin = chunk_num as usize * chunk_size;
            let end = begin + chunk_size;

            let last = chunk_num == chapters - 1;
            let begin_idx = begin / QUANT;
            let end_idx = if last { file_paths.len() } else { end / QUANT };

            if verbose {
                println!("chapter from files chunk: {begin_idx}..{end_idx}");
            }

            let file_paths_chunk = &file_paths[begin_idx..end_idx];

            // then, add files (chapter 1+)
            create_tgz_chapter(&mut tgz, file_paths_chunk, verbose)
                .wrap_err("create_tgz_chapter file_paths")?;
        }
    }
    Ok(tgz.into_inner()?)
}

fn create_tgz_chapter<W: Write>(
    tgz: &mut TgzWriter<W>,
    chunk: &[TaggedPath],
    verbose: bool,
) -> eyre::Result<()> {
    let chapter_num = tgz.chapters();
    let mut chapter = tgz.create_chapter();

    for tagged_path in chunk {
        let path = &tagged_path.path;
        let mut file =
            File::open(path).wrap_err_with(|| format!("File::open {}", path.display()))?;
        let stripped_path = strip_relative(path);

        if verbose {
            println!("chapter {chapter_num}: {}", stripped_path.display());
        }

        if tagged_path.is_file {
            chapter
                .append_file(stripped_path, &mut file)
                .wrap_err_with(|| format!("chapter.append_file {}", stripped_path.display()))?;
        } else {
            chapter
                .append_dir(stripped_path, path)
                .wrap_err_with(|| format!("chapter.append_dir {}", stripped_path.display()))?;
        }
    }
    Ok(())
}

/// Used to sort files by FileType (directories should go first)
#[derive(Eq, PartialEq, Ord)]
struct TaggedPath {
    path: PathBuf,
    is_file: bool,
}
impl PartialOrd for TaggedPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(
            self.is_file
                .cmp(&other.is_file)
                .then_with(|| self.path.cmp(&other.path)),
        )
    }
}

/// Collects all file paths into list of (is_file, path)
fn collect_all_paths(input_paths: &[PathBuf]) -> eyre::Result<Vec<TaggedPath>> {
    let mut all_paths = Vec::new();
    for root_path in input_paths {
        for entry in WalkDir::new(root_path) {
            let entry = entry
                .wrap_err_with(|| format!("WalkDir entry root_path: {}", root_path.display()))?;
            let path = entry.path();

            let file_type = entry.file_type();
            if !file_type.is_dir() && !file_type.is_file() {
                continue;
            }
            all_paths.push(TaggedPath {
                path: path.to_path_buf(),
                is_file: entry.file_type().is_file(),
            });
        }
    }
    Ok(all_paths)
}

fn strip_relative(mut path: &Path) -> &Path {
    while let Ok(stripped) = path.strip_prefix("..") {
        path = stripped;
    }
    path
}
