use std::{
    env,
    path::{Path, PathBuf},
};

use chapter_tgz::Compression;
use clap::Parser;
use eyre::{Context, bail};

mod create;
mod extract;

const DEFAULT_CHAPTERS: u8 = 8;

/// Interface similar to `tar -zcvf` or `tar -zxvf`
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct ChaptherTgzArgs {
    /// number of chapters to create (chapter-tgz)
    ///
    /// defaults to: 8
    #[arg(long)]
    chapters: Option<u8>,

    /// compression level (tar/chapter-tgz), also available by env GZIP=-9
    ///
    /// defaults to: 1 (fast)
    #[arg(long)]
    compression_level: Option<u32>,

    /// maximum number of threads to use for extraction
    #[arg(long, default_value_t = 17)]
    max_threads: u32,

    /// draw progress bar? (chapter-tgz)
    #[arg(long)]
    progress_bar: bool,

    /// create a new archive
    #[arg(short, long, default_value_t = false)]
    create: bool,

    /// extract files from an archive
    #[arg(short = 'x', long, default_value_t = false)]
    extract: bool,

    /// filter the archive through gzip
    #[arg(short = 'z', long, default_value_t = false)]
    gzip: bool,

    /// use archive file
    #[arg(short, long, value_name = "ARCHIVE")]
    filename: PathBuf,

    /// verbosely list files processed
    #[arg(short, long, default_value_t = false)]
    verbose: bool,

    /// files to compress
    file_paths: Vec<PathBuf>,
}

fn main() {
    let args = ChaptherTgzArgs::parse();

    let result = run(&args);
    if let Err(err) = result {
        println!("Err: {err:?}");
    }
}

fn run(args: &ChaptherTgzArgs) -> eyre::Result<()> {
    if !args.gzip {
        bail!("--gzip flag must be set");
    }
    if args.create == args.extract {
        bail!("Either --create or --extract flag must be set");
    }

    if args.create {
        if args.file_paths.is_empty() {
            bail!("refusing to create empty archive");
        }
        if args.progress_bar {
            bail!("specifying --progress-bar not supported with --create");
        }
        let chapters = args.chapters.unwrap_or(DEFAULT_CHAPTERS);
        let compression = if let Some(compression) = args.compression_level {
            Compression::new(compression)
        } else {
            if let Ok(gzip) = env::var("GZIP") {
                let gzip = gzip.parse::<i8>().wrap_err("parse GZIP env var")?;
                let gzip = gzip.abs();
                if args.verbose {
                    println!("taking compression level from GZIP env var: {gzip}");
                }
                Compression::new(gzip as u32)
            } else {
                Compression::fast()
            }
        };
        create::create_tgz(
            &args.filename,
            &args.file_paths,
            chapters,
            compression,
            args.verbose,
        )
        .wrap_err("create_tgz")?;
    } else if args.extract {
        if !args.file_paths.is_empty() {
            bail!("specifying output files not yet supported");
        }
        if args.chapters.is_some() {
            bail!("specifying --chapters not supported with --extract");
        }
        if args.compression_level.is_some() {
            bail!("specifying --compression-level not supported with --extract");
        }
        let dst_path = Path::new("out");
        extract::extract_tgz(
            &args.filename,
            dst_path,
            args.verbose,
            args.progress_bar,
            args.max_threads,
        )
        .wrap_err("extract_tgz")?;
    }
    Ok(())
}
