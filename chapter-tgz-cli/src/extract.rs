use std::{
    fs,
    io::Read,
    path::Path,
    sync::{Mutex, TryLockResult},
    thread,
};

use chapter_tgz::{TgzReader, tar::Archive};
use eyre::{Context, OptionExt, bail};
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use oqueue::{Sequencer, Task};

use crate::extract::{
    clonefile::{CloneFile, CloneFileConfig},
    progressread::ProgressRead,
};

mod clonefile;
mod progressread;

pub fn extract_tgz(
    tgz_path: &Path,
    dst_path: &Path,
    verbose: bool,
    draw_progress_bar: bool,
    max_threads: u32,
) -> eyre::Result<()> {
    fs::create_dir_all(dst_path).wrap_err_with(|| format!("fs::create_dir_all {dst_path:?}"))?;
    let file_config = CloneFileConfig::new(tgz_path, 64 * 1024);

    let clone_file = CloneFile::open(file_config)
        .wrap_err_with(|| format!("CloneFile::open {}", tgz_path.display()))?;

    extract_multithreaded(
        dst_path,
        clone_file,
        verbose,
        draw_progress_bar,
        max_threads,
    )
    .wrap_err("extract_multithreaded")?;
    Ok(())
}

fn extract_multithreaded(
    dst_path: &Path,
    clone_file: CloneFile,
    verbose: bool,
    draw_progress_bar: bool,
    max_threads: u32,
) -> eyre::Result<()> {
    let pb = if draw_progress_bar {
        Some(progress_bar())
    } else {
        None
    };

    let progress_rdr = ProgressRead::new(clone_file, pb.as_ref());
    let tgz = TgzReader::open(progress_rdr).wrap_err("TgzReader::open")?;

    let num_chapters = tgz.chapters();
    if verbose {
        println!("chapters detected: {num_chapters}");
    }
    if num_chapters > max_threads {
        bail!("too many chapters: num_chapters > max_threads ({num_chapters} > {max_threads})");
    }

    let oqueue = Sequencer::stdout();

    let mut worker_states = Vec::with_capacity(num_chapters as usize);
    let mut total_compressed_size = 0;
    for i in 0..num_chapters {
        let chapter: Archive<_> = tgz
            .independent_read_chapter(i)
            .wrap_err_with(|| format!("tgz.independent_read_chapter({i})"))?;

        let compressed_size = tgz.compressed_size_of_chapter(i);
        if verbose {
            println!("chapter {i} contains {compressed_size} bytes");
        }
        worker_states.push(WorkerState::Pending(chapter));
        total_compressed_size += compressed_size;
    }

    if let Some(pb) = &pb {
        pb.reset();
        pb.set_length(total_compressed_size);
        pb.set_draw_target(ProgressDrawTarget::stderr());
    }

    let worker_states = Mutex::new(worker_states);

    extract_worker(dst_path, &oqueue, &worker_states, verbose);
    worker_states.lock().unwrap()[0]
        .take_result()
        .ok_or_eyre("no result from first chapter worker")??;

    thread::scope(|scope| {
        for _ in 1..num_chapters {
            scope.spawn(|| {
                extract_worker(dst_path, &oqueue, &worker_states, verbose);
            });
        }
    });

    if verbose {
        print_success_count(&worker_states);
    }

    Ok(())
}

enum WorkerState<R: Read> {
    Pending(Archive<R>),
    Doing,
    Result(eyre::Result<()>),
    Done,
}

impl<R: Read> WorkerState<R> {
    fn take_result(&mut self) -> Option<eyre::Result<()>> {
        if let WorkerState::Result(_) = self {
            let state = std::mem::replace(self, WorkerState::Done);
            if let WorkerState::Result(result) = state {
                return Some(result);
            }
        }
        None
    }

    fn take_pending(&mut self) -> Option<Archive<R>> {
        if let WorkerState::Pending(_) = self {
            let state = std::mem::replace(self, WorkerState::Doing);
            if let WorkerState::Pending(result) = state {
                return Some(result);
            }
        }
        None
    }
}

fn extract_worker<R: Read>(
    dst_path: &Path,
    oqueue: &Sequencer,
    chapters: &Mutex<Vec<WorkerState<R>>>,
    verbose: bool,
) {
    let otask = oqueue.begin();
    let result = extract_task(dst_path, &otask, chapters, verbose);
    if let Err(err) = &result {
        writeln!(otask, "\nError: {err:?}");
    }
    let mut guard = chapters.lock().unwrap();
    guard[otask.index] = WorkerState::Result(result)
}

fn extract_task<R: Read>(
    dst_path: &Path,
    otask: &Task,
    chapters: &Mutex<Vec<WorkerState<R>>>,
    verbose: bool,
) -> eyre::Result<()> {
    let chapter_num = otask.index;

    let pending = chapters.lock().unwrap()[chapter_num].take_pending();

    let Some(mut chapter) = pending else {
        writeln!(otask, "No work found for chapter {chapter_num}");
        bail!("no work")
    };

    unpack_chapter(dst_path, chapter_num, &mut chapter, verbose, &otask)
        .wrap_err_with(|| format!("unpack_chapter {chapter_num}"))
}

fn unpack_chapter<R: Sized + Read>(
    dst_path: &Path,
    chapter_num: usize,
    chapter: &mut Archive<R>,
    verbose: bool,
    otask: &Task,
) -> eyre::Result<()> {
    for entry in chapter.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;

        if verbose {
            writeln!(otask, "chapter {chapter_num}: {}", path.display());
        }
        entry.unpack_in(dst_path).wrap_err("entry.unpack_in")?;
    }
    Ok(())
}

fn print_success_count<R: Read>(worker_states: &Mutex<Vec<WorkerState<R>>>) {
    let mut success_count = 0;
    let mut num_chapters = 0;
    if let TryLockResult::Ok(worker_states) = worker_states.try_lock() {
        num_chapters = worker_states.len();
        for state in worker_states.as_slice() {
            match state {
                WorkerState::Result(Ok(_)) | WorkerState::Done => {
                    success_count += 1;
                }
                _ => {}
            }
        }
    }
    println!("Successful chapters: {success_count}/{num_chapters}");
}

fn progress_bar() -> ProgressBar {
    let pb = ProgressBar::hidden();
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{wide_bar:.cyan/blue}] {percent}%  ")
            .unwrap()
            .progress_chars(". "),
    );
    pb
}
