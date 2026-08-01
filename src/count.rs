use std::io::{self, Write};

pub(crate) struct Count<W> {
    out: W,
    written: u64,
}

impl<W> Count<W> {
    pub(crate) fn new(out: W) -> Self {
        Count { out, written: 0 }
    }

    pub(crate) fn position(&self) -> u64 {
        self.written
    }

    pub(crate) fn into_inner(self) -> W {
        self.out
    }
}

impl<W: Write> Write for Count<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.out.write(buf)?;
        self.written = self.written.strict_add(u64::try_from(n).unwrap());
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
