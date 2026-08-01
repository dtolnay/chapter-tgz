mod count;
mod decode;
mod encode;

use crate::count::Count;
use crate::encode::encode;
use flate2::Compression;
use flate2::Crc;
use flate2::write::DeflateEncoder;
use std::io::{self, Error, ErrorKind, Write};
use std::mem;

pub struct TgzWriter<W: Write> {
    state: TgzWriterState<W>,
    crc: Crc,
    level: Compression,
    chapters: u32,
    boundaries_written: u32,
    last_boundary: u64,
}

enum TgzWriterState<W: Write> {
    Empty(W),
    Chapter(DeflateEncoder<Count<W>>),
    Finished(W),
    Failed(ErrorKind),
}

pub struct ChapterWriter<'a, W: Write> {
    tgz: &'a mut TgzWriter<W>,
    index: u32,
    deferred_termination_sections: bool,
}

static GZIP_HEADER: [u8; 10] = [
    0x1F, // ID1 (magic number)
    0x8B, // ID2
    8,    // CM (compression method = Deflate)
    0,    // FLG (flags)
    0,    // MTIME 1/4
    0,    // MTIME 2/4
    0,    // MTIME 3/4
    0,    // MTIME 4/4
    0,    // XFL (extra flags = none)
    255,  // OS (filesystem = unknown)
];

static TAR_TERMINATION_SECTIONS: [u8; 1024] = [0; 1024];

impl<W> TgzWriter<W>
where
    W: Write,
{
    pub fn new(out: W, level: Compression) -> Self {
        TgzWriter {
            state: TgzWriterState::Empty(out),
            crc: Crc::new(),
            level,
            chapters: 0,
            boundaries_written: 0,
            last_boundary: 0,
        }
    }

    pub fn create_chapter(&mut self) -> tar::Builder<ChapterWriter<'_, W>> {
        if let TgzWriterState::Finished(_) = self.state {
            panic!("called create_chapter on a TgzWriter that is already finished");
        }

        let index = self.chapters;
        self.chapters = self.chapters.strict_add(1);

        tar::Builder::new(ChapterWriter {
            tgz: self,
            index,
            deferred_termination_sections: false,
        })
    }

    pub fn finish(&mut self) -> io::Result<()> {
        if let TgzWriterState::Finished(_) = self.state {
            panic!("TgzWriter got finished twice");
        }

        self.do_finish()?;
        Ok(())
    }

    pub fn into_inner(mut self) -> io::Result<W> {
        self.do_finish()?;
        let TgzWriterState::Finished(writer) =
            mem::replace(&mut self.state, TgzWriterState::Failed(ErrorKind::Other))
        else {
            unreachable!()
        };
        Ok(writer)
    }

    fn write_boundary(&mut self) -> io::Result<()> {
        match mem::replace(&mut self.state, TgzWriterState::Failed(ErrorKind::Other)) {
            TgzWriterState::Empty(mut writer) => {
                writer.write_all(&GZIP_HEADER)?;
                self.boundaries_written += 1;
                self.state =
                    TgzWriterState::Chapter(DeflateEncoder::new(Count::new(writer), self.level));
                Ok(())
            }
            TgzWriterState::Chapter(out) => {
                let mut writer = out.flush_finish()?;
                let bfinal = false;
                let payload = writer.position().strict_sub(self.last_boundary);
                self.last_boundary = writer.position();
                let boundary = encode(bfinal, payload);
                writer.write_all(boundary.as_slice())?;
                self.boundaries_written += 1;
                self.state = TgzWriterState::Chapter(DeflateEncoder::new(writer, self.level));
                Ok(())
            }
            TgzWriterState::Finished(_) => unreachable!(),
            TgzWriterState::Failed(kind) => Err(Error::new(kind, "TgzWriter error")),
        }
    }

    fn do_finish(&mut self) -> io::Result<()> {
        while self.boundaries_written <= self.chapters {
            self.write_boundary()?;
        }

        match mem::replace(&mut self.state, TgzWriterState::Failed(ErrorKind::Other)) {
            TgzWriterState::Empty(_) => unreachable!(),
            TgzWriterState::Chapter(mut out) => {
                out.write_all(&TAR_TERMINATION_SECTIONS)?;
                self.crc.update(&TAR_TERMINATION_SECTIONS);
                let writer = out.flush_finish()?;
                let bfinal = true;
                let payload = writer.position().strict_sub(self.last_boundary);
                let boundary = encode(bfinal, payload);
                let mut writer = writer.into_inner();
                writer.write_all(boundary.as_slice())?;
                writer.write_all(&self.crc.sum().to_le_bytes())?;
                writer.write_all(&self.crc.amount().to_le_bytes())?;
                self.state = TgzWriterState::Finished(writer);
                Ok(())
            }
            TgzWriterState::Finished(writer) => {
                self.state = TgzWriterState::Finished(writer);
                Ok(())
            }
            TgzWriterState::Failed(kind) => {
                self.state = TgzWriterState::Failed(kind);
                Err(Error::new(kind, "TgzWriter error"))
            }
        }
    }
}

impl<W> Drop for TgzWriter<W>
where
    W: Write,
{
    fn drop(&mut self) {
        let _ = self.do_finish();
    }
}

impl<'a, W> Write for ChapterWriter<'a, W>
where
    W: Write,
{
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        if self.deferred_termination_sections {
            if self.tgz.boundaries_written > self.index {
                match &mut self.tgz.state {
                    TgzWriterState::Chapter(out) => {
                        if let Err(err) = out.write_all(&TAR_TERMINATION_SECTIONS) {
                            self.tgz.state = TgzWriterState::Failed(err.kind());
                            return Err(err);
                        }
                    }
                    TgzWriterState::Empty(_) | TgzWriterState::Finished(_) => unreachable!(),
                    TgzWriterState::Failed(kind) => {
                        return Err(Error::new(*kind, "TgzWriter error"));
                    }
                }
            }
            self.deferred_termination_sections = false;
        }

        if buf == TAR_TERMINATION_SECTIONS {
            self.deferred_termination_sections = true;
            return Ok(buf.len());
        }

        while self.tgz.boundaries_written <= self.index {
            if let Err(err) = self.tgz.write_boundary() {
                self.tgz.state = TgzWriterState::Failed(err.kind());
                return Err(err);
            }
        }

        let n = match &mut self.tgz.state {
            TgzWriterState::Chapter(out) => out.write(buf)?,
            TgzWriterState::Empty(_) | TgzWriterState::Finished(_) => unreachable!(),
            TgzWriterState::Failed(kind) => {
                return Err(Error::new(*kind, "TgzWriter error"));
            }
        };

        self.tgz.crc.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.tgz.state {
            TgzWriterState::Empty(_) => Ok(()),
            TgzWriterState::Chapter(out) => out.flush(),
            TgzWriterState::Finished(_) => unreachable!(),
            TgzWriterState::Failed(kind) => Err(Error::new(*kind, "TgzWriter error")),
        }
    }
}
