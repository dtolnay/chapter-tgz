use std::{
    fs::File,
    io::{self, BufRead, BufReader, IoSliceMut, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU32},
};

use chapter_tgz::IndependentRead;

pub struct CloneFileConfig {
    path: PathBuf,
    buf_capacity: AtomicU32,
}

impl CloneFileConfig {
    pub fn new(path: &Path, buf_capacity: u32) -> Arc<Self> {
        Arc::new(Self {
            path: path.to_path_buf(),
            buf_capacity: AtomicU32::new(buf_capacity),
        })
    }
}

/// Used to share [`File`] across many threads with different seek positions.
pub struct CloneFile {
    pub config: Arc<CloneFileConfig>,
    buf_reader: BufReader<File>,
}

impl IndependentRead for CloneFile {
    fn independent_clone(&self) -> io::Result<Self> {
        Self::open(self.config.clone())
    }
}

impl CloneFile {
    /// Opens the file using [`File::open`].
    ///
    /// Resulting CloneFile has a new FD (file descriptor), thus independent seek position.
    pub fn open(config: Arc<CloneFileConfig>) -> io::Result<Self> {
        let target_file = File::open(&config.path)?;
        let cap = config
            .buf_capacity
            .load(std::sync::atomic::Ordering::Relaxed);
        let filebuf = BufReader::with_capacity(cap as usize, target_file);

        Ok(Self {
            config,
            buf_reader: filebuf,
        })
    }
}

impl Read for CloneFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.buf_reader.read(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> std::io::Result<()> {
        self.buf_reader.read_exact(buf)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> std::io::Result<usize> {
        self.buf_reader.read_vectored(bufs)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize> {
        self.buf_reader.read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> std::io::Result<usize> {
        self.buf_reader.read_to_string(buf)
    }
}

impl Seek for CloneFile {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.buf_reader.seek(pos)
    }

    fn stream_position(&mut self) -> std::io::Result<u64> {
        self.buf_reader.stream_position()
    }
}

impl BufRead for CloneFile {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.buf_reader.fill_buf()
    }

    fn consume(&mut self, amt: usize) {
        self.buf_reader.consume(amt)
    }
}
