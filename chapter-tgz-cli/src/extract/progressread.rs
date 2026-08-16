use std::io::{self, IoSliceMut, Read, Seek, SeekFrom};

use chapter_tgz::IndependentRead;
use indicatif::ProgressBar;

pub struct ProgressRead<'a, R> {
    inner: R,
    progress: Option<&'a ProgressBar>,
}

impl<'a, R> ProgressRead<'a, R> {
    pub fn new(inner: R, progress: Option<&'a ProgressBar>) -> Self {
        ProgressRead { inner, progress }
    }
}

impl<R: Read> Read for ProgressRead<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        //thread::sleep(Duration::from_millis(30));
        let n = self.inner.read(buf)?;
        if let Some(progress) = self.progress {
            progress.inc(n as u64);
        }
        Ok(n)
    }

    fn read_vectored(&mut self, _bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        unimplemented!("ProgressRead::read_vectored");
    }

    fn read_to_end(&mut self, _buf: &mut Vec<u8>) -> io::Result<usize> {
        unimplemented!("ProgressRead::read_to_end");
    }

    fn read_to_string(&mut self, _buf: &mut String) -> io::Result<usize> {
        unimplemented!("ProgressRead::read_to_string");
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)?;
        if let Some(progress) = self.progress {
            progress.inc(buf.len() as u64);
        }
        Ok(())
    }
}

impl<R: Seek> Seek for ProgressRead<'_, R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }

    fn stream_position(&mut self) -> io::Result<u64> {
        self.inner.stream_position()
    }
}

impl<R: IndependentRead> IndependentRead for ProgressRead<'_, R> {
    fn independent_clone(&self) -> io::Result<Self> {
        Ok(ProgressRead {
            inner: self.inner.independent_clone()?,
            progress: self.progress,
        })
    }
}
